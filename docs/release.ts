import type { Arch, PlatformId } from "./platform";

const repository = "https://github.com/osbyrne/macclean";
export const latest = repository + "/releases/latest";

export type ReleaseAsset = {
  readonly name: string;
  readonly browser_download_url: string;
};

export type PlatformDownloads = {
  readonly default: string;
  readonly arm64: string;
  readonly x64: string;
};

export type ResolvedRelease = {
  readonly version: string;
  readonly downloads: Record<PlatformId, PlatformDownloads>;
};

const IGNORED_SUFFIX_RE =
  /\.(sha256|sha512|sha1|md5|sig|asc|pem|sbom|blockmap|txt|json)$/i;
const ARM64_RE =
  /(?:^|[^a-z0-9])(arm64|aarch64|apple[-_]?silicon)(?:[^a-z0-9]|$)/i;
const X64_RE =
  /(?:^|[^a-z0-9])(x86_64|x86-64|amd64|x64|win64|intel)(?:[^a-z0-9]|$)/i;
const UNIVERSAL_RE = /(?:^|[^a-z0-9])universal(?:[^a-z0-9]|$)/i;

const MAC_ARCHIVE_RE =
  /(?:mac|macos|darwin|apple).*\.(?:tar\.gz|tgz|zip)$/i;
const WIN_ARCHIVE_RE = /(?:win|windows|msvc).*\.zip$/i;

function assetArch(name: string): Arch | "universal" {
  if (UNIVERSAL_RE.test(name)) return "universal";
  const isArm = ARM64_RE.test(name);
  const isX64 = X64_RE.test(name);
  if (isArm && isX64) return "universal";
  if (isArm) return "arm64";
  if (isX64) return "x64";
  return "unknown";
}

function pickFromTier(
  items: readonly ReleaseAsset[],
  bareVersion: string,
  targetArch: Arch,
): ReleaseAsset | undefined {
  if (items.length === 0) return undefined;

  const byArch = {
    arm64: items.filter((a) => assetArch(a.name) === "arm64"),
    x64: items.filter((a) => assetArch(a.name) === "x64"),
    universal: items.filter((a) => assetArch(a.name) === "universal"),
    neutral: items.filter((a) => assetArch(a.name) === "unknown"),
  };

  const preferNamed = (list: readonly ReleaseAsset[]) => {
    const versionLower = bareVersion.toLowerCase();
    return (
      list.find((a) => {
        const lower = a.name.toLowerCase();
        return (
          lower.startsWith(`macclean-${versionLower}.`) ||
          lower.startsWith(`macclean_${versionLower}.`)
        );
      }) ??
      list.find((a) => {
        const lower = a.name.toLowerCase();
        return (
          lower.includes("macclean") && lower.includes(versionLower)
        );
      }) ??
      (list.length === 1 ? list[0] : undefined)
    );
  };

  if (targetArch === "arm64" || targetArch === "x64") {
    return (
      preferNamed(byArch[targetArch]) ??
      preferNamed(byArch.universal) ??
      preferNamed(byArch.neutral)
    );
  }

  // Default (architecture unknown): prefer universal or version-matched neutral,
  // or a lone installer if only one exists in this tier.
  return (
    preferNamed(byArch.universal) ??
    preferNamed(byArch.neutral) ??
    (items.length === 1 ? items[0] : undefined)
  );
}

function resolveTiers(
  assets: readonly ReleaseAsset[],
  tiers: readonly ((name: string) => boolean)[],
  bareVersion: string,
): PlatformDownloads {
  const resolveFor = (arch: Arch): string => {
    for (const match of tiers) {
      const tierAssets = assets.filter((asset) => match(asset.name));
      const picked = pickFromTier(tierAssets, bareVersion, arch);
      if (picked) return picked.browser_download_url;
    }
    return latest;
  };

  return {
    default: resolveFor("unknown"),
    arm64: resolveFor("arm64"),
    x64: resolveFor("x64"),
  };
}

export function pickDownload(
  downloads: PlatformDownloads,
  arch: Arch,
): string {
  return arch === "unknown" ? downloads.default : downloads[arch];
}

export function resolveRelease(release: {
  tag_name: string;
  assets: readonly ReleaseAsset[];
}): ResolvedRelease {
  const version = release.tag_name;
  if (!/^v?[0-9][\w.+-]*$/.test(version)) {
    throw new Error("Invalid release tag");
  }

  const bareVersion = version.replace(/^v/, "");
  const prefix =
    repository + "/releases/download/" + encodeURIComponent(version) + "/";

  const validAssets = release.assets.filter((asset) => {
    const url = asset.browser_download_url;
    return (
      url.startsWith(prefix) &&
      /^[\w.%+-]+$/.test(url.slice(prefix.length)) &&
      !IGNORED_SUFFIX_RE.test(asset.name)
    );
  });

  const macos = resolveTiers(
    validAssets,
    [
      (name) => /\.dmg$/i.test(name),
      (name) => /\.pkg$/i.test(name),
      (name) => MAC_ARCHIVE_RE.test(name),
    ],
    bareVersion,
  );

  const windows = resolveTiers(
    validAssets,
    [
      (name) => /\.msi$/i.test(name),
      (name) => /\.exe$/i.test(name),
      (name) => WIN_ARCHIVE_RE.test(name),
    ],
    bareVersion,
  );

  const flatpak = resolveTiers(
    validAssets,
    [
      (name) => /\.flatpak$/i.test(name),
      (name) => /\.flatpakref$/i.test(name),
    ],
    bareVersion,
  );

  const nix: PlatformDownloads = {
    default: latest,
    arm64: latest,
    x64: latest,
  };

  return {
    version,
    downloads: { macos, windows, flatpak, nix },
  };
}

export async function fetchRelease(token?: string): Promise<ResolvedRelease> {
  const response = await fetch(
    "https://api.github.com/repos/osbyrne/macclean/releases/latest",
    {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
      cache: "no-store",
      signal: AbortSignal.timeout(8000),
    },
  );
  if (!response.ok) {
    throw new Error(`GitHub release lookup failed: ${response.status}`);
  }
  return resolveRelease(await response.json());
}
