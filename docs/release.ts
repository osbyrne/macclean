const repository = "https://github.com/osbyrne/macclean";
export const latest = repository + "/releases/latest";

export function resolveRelease(release: {
  tag_name: string;
  assets: { name: string; browser_download_url: string }[];
}) {
  const version = release.tag_name;
  if (!/^v?[0-9][\w.+-]*$/.test(version))
    throw new Error("Invalid release tag");
  const installers = release.assets.filter((asset) =>
    asset.name.endsWith(".dmg"),
  );
  const file =
    installers.find(
      (asset) => asset.name === `MacClean-${version.replace(/^v/, "")}.dmg`,
    ) ?? (installers.length === 1 ? installers[0] : undefined);
  const url = file?.browser_download_url;
  const prefix =
    repository + "/releases/download/" + encodeURIComponent(version) + "/";
  return {
    version,
    download:
      url?.startsWith(prefix) &&
      /^[\w.%+-]+\.dmg$/.test(url.slice(prefix.length))
        ? url
        : latest,
  };
}

export async function fetchRelease(token?: string) {
  const response = await fetch(
    "https://api.github.com/repos/osbyrne/macclean/releases/latest",
    {
      headers: token ? { Authorization: `Bearer ${token}` } : {},
      cache: "no-store",
      signal: AbortSignal.timeout(8000),
    },
  );
  if (!response.ok)
    throw new Error(`GitHub release lookup failed: ${response.status}`);
  return resolveRelease(await response.json());
}
