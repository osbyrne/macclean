export type PlatformId = "macos" | "nix";
export type DetectedOs = "macos";

export type PlatformSignal = {
  readonly userAgentDataPlatform?: string;
  readonly platform?: string;
  readonly userAgent?: string;
  readonly maxTouchPoints?: number;
};

export function detectOs(signal: PlatformSignal): DetectedOs | null {
  const hint = signal.userAgentDataPlatform?.trim().toLowerCase() ?? "";
  if (hint === "macos") return "macos";
  if (hint) return null;

  const ua = signal.userAgent ?? "";
  const platform = signal.platform ?? "";

  if (/android|iphone|ipad|ipod/i.test(ua)) return null;
  if (/mac/i.test(platform) && (signal.maxTouchPoints ?? 0) > 1) return null;

  if (/mac/i.test(platform) || /macintosh|mac os x/i.test(ua)) return "macos";

  return null;
}

export function detectBrowserOs(): DetectedOs | null {
  if (typeof navigator === "undefined") return null;
  const nav = navigator as Navigator & {
    userAgentData?: { platform?: string };
  };
  return detectOs({
    userAgentDataPlatform: nav.userAgentData?.platform,
    platform: nav.platform,
    userAgent: nav.userAgent,
    maxTouchPoints: nav.maxTouchPoints,
  });
}

export function parsePlatformParam(search: string): PlatformId | null {
  const value = new URLSearchParams(search).get("os")?.trim().toLowerCase();
  if (!value) return null;
  if (value === "mac" || value === "macos" || value === "darwin") return "macos";
  if (value === "nix") return "nix";
  return null;
}

export function isMacOsPlatform(detectedOs: DetectedOs | null, search: string): boolean {
  return (parsePlatformParam(search) ?? detectedOs) === "macos";
}
