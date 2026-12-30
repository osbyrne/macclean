import { expect, test } from "bun:test";
import { detectOs, isMacOsPlatform, parsePlatformParam } from "./platform";

test("prefers structured User-Agent Client Hints when present", () => {
  expect(detectOs({ userAgentDataPlatform: "macOS" })).toBe("macos");
  expect(detectOs({ userAgentDataPlatform: "Windows" })).toBeNull();
  expect(detectOs({ userAgentDataPlatform: "Linux" })).toBeNull();
  expect(detectOs({ userAgentDataPlatform: "Android" })).toBeNull();
  expect(detectOs({ userAgentDataPlatform: "iOS" })).toBeNull();
});

test("falls back cleanly to platform and userAgent strings", () => {
  expect(
    detectOs({
      platform: "MacIntel",
      userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15",
      maxTouchPoints: 0,
    }),
  ).toBe("macos");

  expect(
    detectOs({
      platform: "Win32",
      userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
    }),
  ).toBeNull();

  expect(
    detectOs({
      platform: "Linux x86_64",
      userAgent: "Mozilla/5.0 (X11; Linux x86_64) Gecko/20100101 Firefox/135.0",
    }),
  ).toBeNull();
});

test("does not treat mobile devices or iPadOS as macOS desktop", () => {
  expect(
    detectOs({
      platform: "MacIntel",
      userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15",
      maxTouchPoints: 5,
    }),
  ).toBeNull();

  expect(
    detectOs({
      platform: "iPhone",
      userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)",
    }),
  ).toBeNull();
});

test("parses optional os query parameter aliases", () => {
  expect(parsePlatformParam("?os=macos")).toBe("macos");
  expect(parsePlatformParam("?os=mac")).toBe("macos");
  expect(parsePlatformParam("?os=darwin")).toBe("macos");
  expect(parsePlatformParam("?os=nix")).toBe("nix");
  expect(parsePlatformParam("?os=windows")).toBeNull();
  expect(parsePlatformParam("?os=linux")).toBeNull();
  expect(parsePlatformParam("?os=unknown")).toBeNull();
  expect(parsePlatformParam("")).toBeNull();
});

test("enables Nix App Store CTA only on macOS or explicit macos override", () => {
  expect(isMacOsPlatform("macos", "")).toBe(true);
  expect(isMacOsPlatform(null, "")).toBe(false);
  expect(isMacOsPlatform(null, "?os=macos")).toBe(true);
  expect(isMacOsPlatform("macos", "?os=nix")).toBe(false);
});
