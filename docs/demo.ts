import {
  detectEnvironment,
  formatPlatformMeta,
  isPlatformId,
  primaryActionLabel,
  readBrowserSignals,
  resolveBrowserEnvironment,
  type DetectedEnvironment,
  type PlatformId,
} from "./platform";
import {
  fetchRelease,
  latest,
  pickDownload,
  type PlatformDownloads,
} from "./release";
import * as Effect from "effect/Effect";
import { createSelection } from "./selection";

// Allocated bytes from RepoScanner on the five sample projects.
const projects: [string, number][] = [
  ["atlas", 411078656],
  ["meadow", 387637248],
  ["prism", 368197632],
  ["orbit", 86351872],
  ["relay", 20029440],
];
const size = (n: number) =>
  n >= 1e9 ? (n / 1e9).toFixed(2) + " GB" : Math.round(n / 1e6) + " MB";
const all = document.querySelector<HTMLInputElement>("#all")!;
const repos = document.querySelector("#repos")!;
const output = document.querySelector("output")!;
const action = document.querySelector<HTMLButtonElement>(".bottom button")!;
type FileEntry = { id: string; bytes: number; box: HTMLInputElement };
const groups: { box: HTMLInputElement; files: FileEntry[] }[] = [];

const project = document.querySelector<HTMLTemplateElement>("#project")!;
for (const [name, modules] of projects) {
  const block = project.content.cloneNode(true) as DocumentFragment;
  const target = 24576000;
  block.querySelector("button span")!.textContent = name;
  block.querySelector(".row strong")!.textContent = size(modules + target);
  const box = block.querySelector<HTMLInputElement>(".row input")!;
  box.setAttribute("aria-label", "Select " + name);
  const files = [modules, target].map((bytes, index) => {
    const label = block.querySelectorAll("label")[index]!;
    label.querySelector("strong")!.textContent = size(bytes);
    return {
      id: name + "/" + index,
      bytes,
      box: label.querySelector("input")!,
    };
  });
  const toggle = block.querySelector("button")!;
  const list = block.querySelector<HTMLElement>("[data-files]")!;
  list.hidden = name !== "atlas";
  toggle.setAttribute("aria-expanded", String(!list.hidden));
  repos.append(block);
  toggle.onclick = () => {
    list.hidden = !list.hidden;
    toggle.setAttribute("aria-expanded", String(!list.hidden));
  };
  groups.push({ box, files });
}

const files = groups.flatMap((group) => group.files);
const sum = (items: FileEntry[]) =>
  size(items.reduce((total, item) => total + item.bytes, 0));
document.querySelector("#total")!.textContent = sum(files);

const selection = createSelection(files.map((file) => file.id));
const controls = [
  { box: all, files },
  ...groups,
  ...files.map((file) => ({ box: file.box, files: [file] })),
];

function render(change: typeof selection.read) {
  const { selected, cleared } = Effect.runSync(change);
  for (const { box, files } of controls) {
    const count = files.filter((file) => selected.has(file.id)).length;
    box.checked = count === files.length;
    box.indeterminate = count > 0 && !box.checked;
    box.disabled = cleared;
  }
  output.textContent =
    sum(files.filter((file) => selected.has(file.id))) +
    (cleared ? " cleared" : " selected");
  action.disabled = selected.size === 0;
  action.textContent = cleared ? "Reset" : "Clean selected";
}

for (const { box, files } of controls) {
  box.onchange = () =>
    render(
      selection.select(
        files.map((file) => file.id),
        box.checked,
      ),
    );
}
action.onclick = () => render(selection.toggleCleanup);
render(selection.read);

const downloadLink = document.querySelector<HTMLAnchorElement>("#download")!;
const downloadLabel = document.querySelector<HTMLElement>("#downloadLabel")!;
const versionEl = document.querySelector<HTMLElement>("#version")!;
const platformMetaEl = document.querySelector<HTMLElement>("#platformMeta")!;
const platformsSummaryEl =
  document.querySelector<HTMLElement>("#platformsSummary")!;

const downloadIcons = new Map<string, SVGElement>();
for (const svg of downloadLink.querySelectorAll<SVGElement>("[data-icon]")) {
  downloadIcons.set(svg.dataset.icon!, svg);
}

const platformLinks = new Map<PlatformId, HTMLAnchorElement>();
for (const link of document.querySelectorAll<HTMLAnchorElement>(
  "[data-platform]",
)) {
  const id = link.dataset.platform;
  if (id && isPlatformId(id)) platformLinks.set(id, link);
}

function readStampedDownloads(): Record<PlatformId, PlatformDownloads> {
  const fallback: PlatformDownloads = {
    default: latest,
    arm64: latest,
    x64: latest,
  };
  const result: Record<PlatformId, PlatformDownloads> = {
    macos: fallback,
    windows: fallback,
    flatpak: fallback,
    nix: fallback,
  };
  for (const [id, link] of platformLinks) {
    const def = link.getAttribute("href") || latest;
    result[id] = {
      default: def,
      arm64: link.dataset.urlArm64 || def,
      x64: link.dataset.urlX64 || def,
    };
  }
  return result;
}

let activeEnv: DetectedEnvironment = detectEnvironment(readBrowserSignals());
let activeDownloads: Record<PlatformId, PlatformDownloads> =
  readStampedDownloads();

function renderDownloads() {
  const { platform, arch } = activeEnv;
  const activeIcon = platform ?? "default";
  for (const [name, svg] of downloadIcons) {
    svg.toggleAttribute("hidden", name !== activeIcon);
  }

  downloadLabel.textContent = primaryActionLabel(platform);
  downloadLink.href = platform
    ? pickDownload(activeDownloads[platform], arch)
    : latest;
  platformMetaEl.textContent = formatPlatformMeta(activeEnv);
  platformsSummaryEl.textContent = platform
    ? "Other platforms"
    : "All platforms";

  for (const [id, link] of platformLinks) {
    link.hidden = id === platform;
    const sameOs =
      id === platform ||
      ((id === "flatpak" || id === "nix") &&
        (platform === "flatpak" || platform === "nix"));
    link.href = pickDownload(activeDownloads[id], sameOs ? arch : "unknown");
  }
}

renderDownloads();

void resolveBrowserEnvironment().then((refined) => {
  if (
    refined.platform !== activeEnv.platform ||
    refined.arch !== activeEnv.arch
  ) {
    activeEnv = refined;
    renderDownloads();
  }
});

async function refreshRelease() {
  const release = await fetchRelease().catch(() => undefined);
  if (!release) return;
  activeDownloads = release.downloads;
  versionEl.textContent = release.version;
  renderDownloads();
}

void refreshRelease();
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) void refreshRelease();
});
