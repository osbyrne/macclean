import {
  fetchRelease,
  flatpakInstallCommand,
  type DownloadTarget,
} from "./release";

const release = await fetchRelease(process.env.GH_TOKEN);
const file = Bun.file("dist/index.html");
const html = await file.text();

let stampedReleaseData = false;
let stampedDownloads = 0;
let stampedVersions = 0;

const serialized = JSON.stringify(release).replace(/</g, "\\u003c");
const flatpakCmd = flatpakInstallCommand(release.downloads.flatpak.filename);

const stamped = new HTMLRewriter()
  .on("#release-data", {
    element(el) {
      stampedReleaseData = true;
      el.setInnerContent(serialized, { html: true });
    },
  })
  .on("[data-download]", {
    element(el) {
      const target = el.getAttribute("data-download") as DownloadTarget | null;
      if (!target || !(target in release.downloads)) return;
      stampedDownloads += 1;
      el.setAttribute("href", release.downloads[target].url);
    },
  })
  .on("[data-checksum]", {
    element(el) {
      const target = el.getAttribute("data-checksum") as DownloadTarget | null;
      if (!target || !(target in release.downloads)) return;
      const sha256 = release.downloads[target].sha256;
      if (sha256) {
        el.setAttribute("href", sha256);
        el.removeAttribute("hidden");
      } else {
        el.setAttribute("hidden", "");
      }
    },
  })
  .on("[data-version]", {
    element(el) {
      stampedVersions += 1;
      el.setInnerContent(release.version, { html: false });
    },
  })
  .on("[data-flatpak-cmd]", {
    element(el) {
      el.setInnerContent(flatpakCmd, { html: false });
    },
  })
  .transform(html);

if (!stampedReleaseData || stampedDownloads < 4 || stampedVersions < 2) {
  throw new Error(
    `Missing release placeholders in built HTML (data=${stampedReleaseData}, downloads=${stampedDownloads}, versions=${stampedVersions})`,
  );
}

await Bun.write(file, stamped);
console.log(
  release.version,
  release.downloads.macos.url,
  release.downloads.windows.url,
  release.downloads.flatpak.url,
);
