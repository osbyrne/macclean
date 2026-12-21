import { expect, test } from "bun:test";
import { flatpakInstallCommand, latest, resolveRelease } from "./release";

const tag_name = "v1.2.3";
const asset = (name: string) => ({
  name,
  browser_download_url: `https://github.com/osbyrne/macclean/releases/download/${tag_name}/${name}`,
});

test("resolves macOS (arm64 & x86_64), Windows, Flatpak installers and checksums from the same release", () => {
  const dmg = asset("MacClean-1.2.3.dmg");
  const dmgSha = asset("MacClean-1.2.3.dmg.sha256");
  const dmgX64 = asset("MacClean-1.2.3-x86_64.dmg");
  const dmgX64Sha = asset("MacClean-1.2.3-x86_64.dmg.sha256");
  const msi = asset("MacClean-1.2.3-x86_64.msi");
  const msiSha = asset("MacClean-1.2.3-x86_64.msi.sha256");
  const flatpak = asset("MacClean-1.2.3-x86_64.flatpak");
  const flatpakSha = asset("MacClean-1.2.3-x86_64.flatpak.sha256");

  expect(
    resolveRelease({
      tag_name,
      assets: [
        dmgSha,
        dmgX64,
        dmgX64Sha,
        asset("other.dmg"),
        dmg,
        msi,
        msiSha,
        flatpak,
        flatpakSha,
      ],
    }),
  ).toEqual({
    version: tag_name,
    download: dmg.browser_download_url,
    downloads: {
      macos: {
        url: dmg.browser_download_url,
        filename: dmg.name,
        sha256: dmgSha.browser_download_url,
      },
      macosX64: {
        url: dmgX64.browser_download_url,
        filename: dmgX64.name,
        sha256: dmgX64Sha.browser_download_url,
      },
      windows: {
        url: msi.browser_download_url,
        filename: msi.name,
        sha256: msiSha.browser_download_url,
      },
      flatpak: {
        url: flatpak.browser_download_url,
        filename: flatpak.name,
        sha256: flatpakSha.browser_download_url,
      },
    },
  });
});

test("supports single renamed installers per platform", () => {
  const dmg = asset("MacClean.dmg");
  const msi = asset("MacClean.msi");
  const flatpak = asset("MacClean.flatpak");
  const resolved = resolveRelease({ tag_name, assets: [dmg, msi, flatpak] });

  expect(resolved.download).toBe(dmg.browser_download_url);
  expect(resolved.downloads.macos.url).toBe(dmg.browser_download_url);
  expect(resolved.downloads.macosX64.url).toBe(latest);
  expect(resolved.downloads.windows.url).toBe(msi.browser_download_url);
  expect(resolved.downloads.flatpak.url).toBe(flatpak.browser_download_url);
});

test("missing or mismatched installers fall back independently to GitHub's latest release", () => {
  const macOnly = resolveRelease({
    tag_name,
    assets: [asset("MacClean-1.2.3.dmg")],
  });
  expect(macOnly.downloads.macos.url).toBe(asset("MacClean-1.2.3.dmg").browser_download_url);
  expect(macOnly.downloads.windows).toEqual({
    url: latest,
    filename: null,
    sha256: null,
  });
  expect(macOnly.downloads.flatpak).toEqual({
    url: latest,
    filename: null,
    sha256: null,
  });

  expect(resolveRelease({ tag_name, assets: [] }).download).toBe(latest);
  expect(resolveRelease({ tag_name: "v2.0.0", assets: [asset("MacClean.dmg")] }).download).toBe(
    latest,
  );
});

test("formats the Flatpak install command from the resolved filename", () => {
  expect(flatpakInstallCommand("MacClean-0.3.0-x86_64.flatpak")).toBe(
    "flatpak install --user MacClean-0.3.0-x86_64.flatpak",
  );
  expect(flatpakInstallCommand(null)).toBe("flatpak install --user MacClean-x86_64.flatpak");
});

test("rejects tags containing HTML", () => {
  expect(() => resolveRelease({ tag_name: "v1<b>", assets: [] })).toThrow();
});
