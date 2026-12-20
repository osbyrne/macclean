import { expect, test } from "bun:test";
import {
  detectEnvironment,
  formatPlatformMeta,
  primaryActionLabel,
} from "./platform";

test("detects Apple Silicon macOS via Client Hints", () => {
  const env = detectEnvironment({
    userAgent:
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36",
    platform: "MacIntel",
    maxTouchPoints: 0,
    uaDataPlatform: "macOS",
    uaDataMobile: false,
    uaDataArch: "arm",
    uaDataBitness: "64",
  });
  expect(env).toEqual({ platform: "macos", arch: "arm64" });
  expect(primaryActionLabel(env.platform)).toBe("Download for macOS");
  expect(formatPlatformMeta(env)).toBe("macOS (Apple Silicon)");
});

test("does not misclassify macOS Safari on Apple Silicon as Intel", () => {
  const env = detectEnvironment({
    userAgent:
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
    platform: "MacIntel",
    maxTouchPoints: 0,
  });
  expect(env).toEqual({ platform: "macos", arch: "unknown" });
  expect(formatPlatformMeta(env)).toBe("macOS");
});

test("distinguishes iPadOS desktop mode from macOS", () => {
  const env = detectEnvironment({
    userAgent:
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
    platform: "MacIntel",
    maxTouchPoints: 5,
  });
  expect(env).toEqual({ platform: null, arch: "unknown" });
  expect(primaryActionLabel(env.platform)).toBe("Download MacClean");
});

test("detects Windows x64 and ARM64", () => {
  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0",
      platform: "Win32",
    }),
  ).toEqual({ platform: "windows", arch: "x64" });

  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36",
      platform: "Win32",
      uaDataPlatform: "Windows",
      uaDataMobile: false,
      uaDataArch: "arm",
      uaDataBitness: "64",
    }),
  ).toEqual({ platform: "windows", arch: "arm64" });
});

test("detects Linux desktop as Flatpak and NixOS as Nix", () => {
  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0",
      platform: "Linux x86_64",
    }),
  ).toEqual({ platform: "flatpak", arch: "x64" });

  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (X11; NixOS; Linux aarch64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36",
      platform: "Linux aarch64",
      uaDataPlatform: "Linux",
      uaDataMobile: false,
    }),
  ).toEqual({ platform: "nix", arch: "arm64" });
});

test("does not misclassify Android, iPhone, or ChromeOS as desktop OSes", () => {
  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 Chrome/131.0.0.0 Mobile Safari/537.36",
      platform: "Linux armv81",
      uaDataPlatform: "Android",
      uaDataMobile: true,
    }).platform,
  ).toBeNull();

  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148 Safari/604.1",
      platform: "iPhone",
      maxTouchPoints: 5,
    }).platform,
  ).toBeNull();

  expect(
    detectEnvironment({
      userAgent:
        "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36",
      platform: "Linux x86_64",
      uaDataPlatform: "Chrome OS",
    }).platform,
  ).toBeNull();
});
