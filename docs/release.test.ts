import { expect, test } from "bun:test";
import { latest, pickDownload, resolveRelease } from "./release";

const tag_name = "v1.2.3";
const asset = (name: string, tag = tag_name) => ({
  name,
  browser_download_url: `https://github.com/osbyrne/macclean/releases/download/${tag}/${name}`,
});

test("uses the matching DMG and tag from the same GitHub release", () => {
  const dmg = asset("MacClean-1.2.3.dmg");
  const resolved = resolveRelease({
    tag_name,
    assets: [asset(dmg.name + ".sha256"), asset("other.dmg"), dmg],
  });
  expect(resolved.version).toBe(tag_name);
  expect(resolved.downloads.macos).toEqual({
    default: dmg.browser_download_url,
    arm64: dmg.browser_download_url,
    x64: dmg.browser_download_url,
  });
  expect(resolved.downloads.windows.default).toBe(latest);
  expect(resolved.downloads.flatpak.default).toBe(latest);
  expect(resolved.downloads.nix.default).toBe(latest);
});

test("supports a renamed installer", () => {
  const dmg = asset("MacClean.dmg");
  const resolved = resolveRelease({ tag_name, assets: [dmg] });
  expect(resolved.downloads.macos.default).toBe(dmg.browser_download_url);
});

test("resolves macOS, Windows, Flatpak, and architecture-specific assets", () => {
  const macArm = asset("MacClean-1.2.3-aarch64.dmg");
  const macX64 = asset("MacClean-1.2.3-x86_64.dmg");
  const winMsi = asset("MacClean-1.2.3-x64.msi");
  const winExe = asset("MacClean-1.2.3-x64-setup.exe");
  const winArm = asset("MacClean-1.2.3-arm64.msi");
  const flatpakX64 = asset("MacClean-1.2.3-x86_64.flatpak");
  const flatpakArm = asset("MacClean-1.2.3-aarch64.flatpak");

  const resolved = resolveRelease({
    tag_name,
    assets: [
      macArm,
      macX64,
      winExe,
      winMsi,
      winArm,
      flatpakX64,
      flatpakArm,
      asset("MacClean-1.2.3-x64.msi.sha256"),
    ],
  });

  expect(pickDownload(resolved.downloads.macos, "arm64")).toBe(
    macArm.browser_download_url,
  );
  expect(pickDownload(resolved.downloads.macos, "x64")).toBe(
    macX64.browser_download_url,
  );
  expect(pickDownload(resolved.downloads.macos, "unknown")).toBe(latest);

  expect(pickDownload(resolved.downloads.windows, "x64")).toBe(
    winMsi.browser_download_url,
  );
  expect(pickDownload(resolved.downloads.windows, "arm64")).toBe(
    winArm.browser_download_url,
  );

  expect(pickDownload(resolved.downloads.flatpak, "x64")).toBe(
    flatpakX64.browser_download_url,
  );
  expect(pickDownload(resolved.downloads.flatpak, "arm64")).toBe(
    flatpakArm.browser_download_url,
  );

  expect(resolved.downloads.nix.default).toBe(latest);
});

test("falls back to single arch asset for default when only one exists", () => {
  const winX64 = asset("MacClean-1.2.3-x64.exe");
  const flatpak = asset("com.osbyrne.MacClean.flatpak");
  const resolved = resolveRelease({
    tag_name,
    assets: [winX64, flatpak],
  });

  expect(resolved.downloads.windows.default).toBe(winX64.browser_download_url);
  expect(resolved.downloads.windows.x64).toBe(winX64.browser_download_url);
  expect(resolved.downloads.windows.arm64).toBe(latest);
  expect(resolved.downloads.flatpak).toEqual({
    default: flatpak.browser_download_url,
    arm64: flatpak.browser_download_url,
    x64: flatpak.browser_download_url,
  });
});

test("resolves the v0.3.0 multiplatform release layout", () => {
  const tag = "v0.3.0";
  const dmg = asset("MacClean-0.3.0.dmg", tag);
  const msi = asset("MacClean-0.3.0-x86_64.msi", tag);
  const flatpak = asset("MacClean-0.3.0-x86_64.flatpak", tag);
  const resolved = resolveRelease({
    tag_name: tag,
    assets: [
      dmg,
      asset(dmg.name + ".sha256", tag),
      msi,
      asset(msi.name + ".sha256", tag),
      flatpak,
      asset(flatpak.name + ".sha256", tag),
    ],
  });

  expect(resolved.downloads.macos).toEqual({
    default: dmg.browser_download_url,
    arm64: dmg.browser_download_url,
    x64: dmg.browser_download_url,
  });
  expect(resolved.downloads.windows).toEqual({
    default: msi.browser_download_url,
    arm64: latest,
    x64: msi.browser_download_url,
  });
  expect(resolved.downloads.flatpak).toEqual({
    default: flatpak.browser_download_url,
    arm64: latest,
    x64: flatpak.browser_download_url,
  });
  expect(resolved.downloads.nix.default).toBe(latest);
});

test("missing or mismatched installers lead to GitHub's latest release", () => {
  expect(resolveRelease({ tag_name, assets: [] }).downloads.macos.default).toBe(
    latest,
  );
  expect(
    resolveRelease({ tag_name: "v2.0.0", assets: [asset("MacClean.dmg")] })
      .downloads.macos.default,
  ).toBe(latest);
});

test("rejects tags containing HTML", () => {
  expect(() => resolveRelease({ tag_name: "v1<b>", assets: [] })).toThrow();
});
