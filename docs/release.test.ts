import { expect, test } from "bun:test";
import { latest, resolveRelease } from "./release";

const tag_name = "v1.2.3";
const asset = (name: string) => ({
  name,
  browser_download_url: `https://github.com/osbyrne/macclean/releases/download/${tag_name}/${name}`,
});

test("uses the matching DMG and tag from the same GitHub release", () => {
  const dmg = asset("MacClean-1.2.3.dmg");
  expect(
    resolveRelease({
      tag_name,
      assets: [asset(dmg.name + ".sha256"), asset("other.dmg"), dmg],
    }),
  ).toEqual({ version: tag_name, download: dmg.browser_download_url });
});

test("supports a renamed installer", () => {
  const dmg = asset("MacClean.dmg");
  expect(resolveRelease({ tag_name, assets: [dmg] }).download).toBe(
    dmg.browser_download_url,
  );
});

test("missing or mismatched installers lead to GitHub's latest release", () => {
  expect(resolveRelease({ tag_name, assets: [] }).download).toBe(latest);
  expect(
    resolveRelease({ tag_name: "v2.0.0", assets: [asset("MacClean.dmg")] })
      .download,
  ).toBe(latest);
});

test("rejects tags containing HTML", () => {
  expect(() => resolveRelease({ tag_name: "v1<b>", assets: [] })).toThrow();
});
