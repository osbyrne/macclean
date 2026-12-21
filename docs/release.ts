export const repository = "https://github.com/osbyrne/macclean";
export const latest = repository + "/releases/latest";
export const nixRunCommand = "nix run github:osbyrne/macclean";

export type DownloadTarget = "macos" | "macosX64" | "windows" | "flatpak";

export type ReleaseAsset = {
  readonly name: string;
  readonly browser_download_url: string;
};

export type ResolvedAsset = {
  readonly url: string;
  readonly filename: string | null;
  readonly sha256: string | null;
};

export type ResolvedRelease = {
  readonly version: string;
  readonly download: string;
  readonly downloads: Record<DownloadTarget, ResolvedAsset>;
};

export const fallbackRelease: ResolvedRelease = {
  version: "Latest release",
  download: latest,
  downloads: {
    macos: { url: latest, filename: null, sha256: null },
    macosX64: { url: latest, filename: null, sha256: null },
    windows: { url: latest, filename: null, sha256: null },
    flatpak: { url: latest, filename: null, sha256: null },
  },
};

function resolveAsset(
  assets: readonly ReleaseAsset[],
  prefix: string,
  extension: ".dmg" | ".msi" | ".flatpak",
  preferredNames: readonly string[],
  allowSingleFallback = true,
): ResolvedAsset {
  const candidates = assets.filter((asset) => asset.name.endsWith(extension));
  const file =
    preferredNames
      .map((name) => candidates.find((asset) => asset.name === name))
      .find((asset): asset is ReleaseAsset => asset !== undefined) ??
    (allowSingleFallback && candidates.length === 1 ? candidates[0] : undefined);

  const url = file?.browser_download_url;
  const escapedExt = extension.replace(".", "\\.");
  const validName = new RegExp(`^[\\w.%+-]+${escapedExt}$`);

  if (!file || !url?.startsWith(prefix) || !validName.test(url.slice(prefix.length))) {
    return { url: latest, filename: null, sha256: null };
  }

  const checksumAsset = assets.find((asset) => asset.name === `${file.name}.sha256`);
  const checksumUrl = checksumAsset?.browser_download_url;
  const sha256 =
    checksumUrl?.startsWith(prefix) && /^[\w.%+-]+\.sha256$/.test(checksumUrl.slice(prefix.length))
      ? checksumUrl
      : null;

  return {
    url,
    filename: file.name,
    sha256,
  };
}

export function flatpakInstallCommand(filename: string | null): string {
  return `flatpak install --user ${filename ?? "MacClean-x86_64.flatpak"}`;
}

export function resolveRelease(release: {
  tag_name: string;
  assets: readonly ReleaseAsset[];
}): ResolvedRelease {
  const version = release.tag_name;
  if (!/^v?[0-9][\w.+-]*$/.test(version)) {
    throw new Error("Invalid release tag");
  }
  const clean = version.replace(/^v/, "");
  const prefix = repository + "/releases/download/" + encodeURIComponent(version) + "/";

  const macos = resolveAsset(release.assets, prefix, ".dmg", [
    `MacClean-${clean}-aarch64.dmg`,
    `MacClean-${clean}-arm64.dmg`,
    `MacClean-${clean}.dmg`,
  ]);
  const macosX64 = resolveAsset(
    release.assets,
    prefix,
    ".dmg",
    [`MacClean-${clean}-x86_64.dmg`, `MacClean-${clean}-intel.dmg`],
    false,
  );
  const windows = resolveAsset(release.assets, prefix, ".msi", [
    `MacClean-${clean}-x86_64.msi`,
    `MacClean-${clean}.msi`,
  ]);
  const flatpak = resolveAsset(release.assets, prefix, ".flatpak", [
    `MacClean-${clean}-x86_64.flatpak`,
    `MacClean-${clean}.flatpak`,
  ]);

  return {
    version,
    download: macos.url,
    downloads: { macos, macosX64, windows, flatpak },
  };
}

export async function fetchRelease(token?: string): Promise<ResolvedRelease> {
  const response = await fetch("https://api.github.com/repos/osbyrne/macclean/releases/latest", {
    headers: token ? { Authorization: `Bearer ${token}` } : {},
    cache: "no-store",
    signal: AbortSignal.timeout(8000),
  });
  if (!response.ok) {
    throw new Error(`GitHub release lookup failed: ${response.status}`);
  }
  return resolveRelease(await response.json());
}
