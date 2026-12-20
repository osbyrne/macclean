import { isPlatformId, PLATFORM_IDS, type PlatformId } from "./platform";
import { fetchRelease } from "./release";

const release = await fetchRelease(process.env.GH_TOKEN);
const file = Bun.file("dist/index.html");
const html = await file.text();

let versionStamped = false;
const stampedPlatforms = new Set<PlatformId>();

const stamped = new HTMLRewriter()
  .on("#version", {
    element(el) {
      el.setInnerContent(release.version);
      versionStamped = true;
    },
  })
  .on("[data-platform]", {
    element(el) {
      const id = el.getAttribute("data-platform");
      if (!id || !isPlatformId(id)) return;
      const urls = release.downloads[id];
      el.setAttribute("href", urls.default);
      el.setAttribute("data-url-arm64", urls.arm64);
      el.setAttribute("data-url-x64", urls.x64);
      stampedPlatforms.add(id);
    },
  })
  .transform(html);

if (!versionStamped || stampedPlatforms.size !== PLATFORM_IDS.length) {
  throw new Error("Missing release placeholders in built HTML");
}

await Bun.write(file, stamped);
console.log(release.version, release.downloads);
