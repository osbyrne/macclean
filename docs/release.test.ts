import { expect, test } from "bun:test";
import { latest, resolveRelease } from "./release";

const tag_name = "v1.2.3";
const asset = (name: string) => ({
  name,
  browser_download_url: `https://github.com/osbyrne/macclean/releases/download/${tag_name}/${name}`,
});

test("resolves macOS (arm64 & x86_64) installers and checksums from the same release", () => {
  const dmg = asset("MacClean-1.2.3.dmg");
  const dmgSha = asset("MacClean-1.2.3.dmg.sha256");
  const dmgX64 = asset("MacClean-1.2.3-x86_64.dmg");
  const dmgX64Sha = asset("MacClean-1.2.3-x86_64.dmg.sha256");

  expect(
    resolveRelease({
      tag_name,
      assets: [dmgSha, dmgX64, dmgX64Sha, asset("other.dmg"), dmg],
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
    },
  });
});

test("supports a single renamed installer", () => {
  const dmg = asset("MacClean.dmg");
  const resolved = resolveRelease({ tag_name, assets: [dmg] });

  expect(resolved.download).toBe(dmg.browser_download_url);
  expect(resolved.downloads.macos.url).toBe(dmg.browser_download_url);
  expect(resolved.downloads.macosX64.url).toBe(latest);
});

test("missing or mismatched installers fall back independently to GitHub's latest release", () => {
  const macOnly = resolveRelease({
    tag_name,
    assets: [asset("MacClean-1.2.3.dmg")],
  });
  expect(macOnly.downloads.macos.url).toBe(asset("MacClean-1.2.3.dmg").browser_download_url);
  expect(macOnly.downloads.macosX64).toEqual({
    url: latest,
    filename: null,
    sha256: null,
  });

  expect(resolveRelease({ tag_name, assets: [] }).download).toBe(latest);
  expect(resolveRelease({ tag_name: "v2.0.0", assets: [asset("MacClean.dmg")] }).download).toBe(
    latest,
  );
});

test("rejects tags containing HTML", () => {
  expect(() => resolveRelease({ tag_name: "v1<b>", assets: [] })).toThrow();
});
