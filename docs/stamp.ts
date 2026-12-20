import { fetchRelease, latest } from "./release";

const { version, download } = await fetchRelease(process.env.GH_TOKEN);
const file = Bun.file("dist/index.html");
const html = await file.text();
const link = `href="${latest}"`;
const label = '<span id="version">Latest release</span>';
if (!html.includes(link) || !html.includes(label)) {
  throw new Error("Missing release placeholders in built HTML");
}
await Bun.write(
  file,
  html
    .replace(link, `href="${download}"`)
    .replace(label, `<span id="version">${version}</span>`),
);
console.log(version, download);
