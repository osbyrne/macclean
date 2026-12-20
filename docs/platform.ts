export const PLATFORM_IDS = ["macos", "windows", "flatpak", "nix"] as const;
export type PlatformId = (typeof PLATFORM_IDS)[number];
export type Arch = "arm64" | "x64" | "unknown";

export type PlatformSignals = {
  readonly userAgent: string;
  readonly platform?: string;
  readonly maxTouchPoints?: number;
  readonly uaDataPlatform?: string;
  readonly uaDataMobile?: boolean;
  readonly uaDataArch?: string;
  readonly uaDataBitness?: string;
};

export type DetectedEnvironment = {
  readonly platform: PlatformId | null;
  readonly arch: Arch;
};

type NavigatorUAData = {
  readonly platform?: string;
  readonly mobile?: boolean;
  getHighEntropyValues?: (
    hints: readonly string[],
  ) => Promise<{
    readonly platform?: string;
    readonly mobile?: boolean;
    readonly architecture?: string;
    readonly bitness?: string;
  }>;
};

const MOBILE_UA_RE =
  /\b(android|iphone|ipad|ipod|windows phone|iemobile|mobile)\b/i;
const CROS_RE = /\bcros\b/i;
const NIXOS_RE = /\bnixos\b/i;
const ARM64_RE = /\b(arm64|aarch64)\b/i;
const X64_RE = /\b(win64|wow64|x86_64|x86-64|amd64|x64)\b/i;

export function isPlatformId(value: string): value is PlatformId {
  return (PLATFORM_IDS as readonly string[]).includes(value);
}

function detectPlatform(signals: PlatformSignals): PlatformId | null {
  const ua = signals.userAgent;
  const plat = signals.platform ?? "";
  const hint = signals.uaDataPlatform?.trim() ?? "";

  if (signals.uaDataMobile === true) return null;
  if (MOBILE_UA_RE.test(ua)) return null;
  if (CROS_RE.test(ua) || /^chrome\s*os$/i.test(hint)) return null;

  if (hint) {
    if (/^macos$/i.test(hint)) return "macos";
    if (/^windows$/i.test(hint)) return "windows";
    if (/^linux$/i.test(hint)) return NIXOS_RE.test(ua) ? "nix" : "flatpak";
    if (/^(android|ios)$/i.test(hint)) return null;
  }

  const looksLikeMac = /mac/i.test(plat) || /macintosh|mac os x/i.test(ua);
  if (looksLikeMac) {
    // iPadOS Safari reports Macintosh / MacIntel in desktop mode, but has multi-touch.
    if ((signals.maxTouchPoints ?? 0) > 1) return null;
    return "macos";
  }

  if (/win/i.test(plat) || /windows nt|win32|win64|wow64/i.test(ua)) {
    return "windows";
  }

  if (/linux|x11/i.test(plat) || /\blinux\b/i.test(ua)) {
    return NIXOS_RE.test(ua) ? "nix" : "flatpak";
  }

  return null;
}

function detectArch(
  signals: PlatformSignals,
  platform: PlatformId | null,
): Arch {
  const uaArch = signals.uaDataArch?.trim() ?? "";
  const bitness = signals.uaDataBitness?.trim() ?? "";

  if (uaArch) {
    if (/arm/i.test(uaArch)) return bitness === "32" ? "unknown" : "arm64";
    if (/x86/i.test(uaArch)) return bitness === "32" ? "unknown" : "x64";
  }

  const ua = signals.userAgent;
  const plat = signals.platform ?? "";
  if (ARM64_RE.test(ua) || ARM64_RE.test(plat)) return "arm64";

  // Browsers freeze macOS UA strings to "Intel Mac OS X" even on Apple Silicon,
  // so only trust Client Hints for macOS CPU architecture.
  if (platform !== "macos" && (X64_RE.test(ua) || X64_RE.test(plat))) {
    return "x64";
  }

  return "unknown";
}

export function detectEnvironment(
  signals: PlatformSignals,
): DetectedEnvironment {
  const platform = detectPlatform(signals);
  return {
    platform,
    arch: detectArch(signals, platform),
  };
}

export function primaryActionLabel(platform: PlatformId | null): string {
  switch (platform) {
    case "macos":
      return "Download for macOS";
    case "windows":
      return "Download for Windows";
    case "flatpak":
      return "Download Flatpak";
    case "nix":
      return "Install with Nix";
    default:
      return "Download MacClean";
  }
}

export function formatPlatformMeta(env: DetectedEnvironment): string {
  switch (env.platform) {
    case "macos":
      if (env.arch === "arm64") return "macOS (Apple Silicon)";
      if (env.arch === "x64") return "macOS (Intel)";
      return "macOS";
    case "windows":
      if (env.arch === "arm64") return "Windows (ARM64)";
      if (env.arch === "x64") return "Windows (x64)";
      return "Windows";
    case "flatpak":
      if (env.arch === "arm64") return "Linux · Flatpak (ARM64)";
      if (env.arch === "x64") return "Linux · Flatpak (x86_64)";
      return "Linux · Flatpak";
    case "nix":
      return "Nix";
    default:
      return "macOS, Windows & Linux";
  }
}

function getUAData(): NavigatorUAData | undefined {
  return (navigator as Navigator & { userAgentData?: NavigatorUAData })
    .userAgentData;
}

export function readBrowserSignals(): PlatformSignals {
  const uaData = getUAData();
  return {
    userAgent: navigator.userAgent,
    platform: navigator.platform,
    maxTouchPoints: navigator.maxTouchPoints,
    uaDataPlatform: uaData?.platform,
    uaDataMobile: uaData?.mobile,
  };
}

export async function resolveBrowserEnvironment(): Promise<DetectedEnvironment> {
  const base = readBrowserSignals();
  const uaData = getUAData();
  if (!uaData?.getHighEntropyValues) return detectEnvironment(base);
  try {
    const hints = await uaData.getHighEntropyValues([
      "platform",
      "mobile",
      "architecture",
      "bitness",
    ]);
    return detectEnvironment({
      ...base,
      uaDataPlatform: hints.platform ?? base.uaDataPlatform,
      uaDataMobile: hints.mobile ?? base.uaDataMobile,
      uaDataArch: hints.architecture,
      uaDataBitness: hints.bitness,
    });
  } catch {
    return detectEnvironment(base);
  }
}
