import {
  detectBrowserOs,
  isMacOsPlatform,
  parsePlatformParam,
  type DetectedOs,
  type PlatformId,
} from "./platform";
import {
  fallbackRelease,
  fetchRelease,
  flatpakInstallCommand,
  nixRunCommand,
  type DownloadTarget,
  type ResolvedRelease,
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
const size = (n: number) => (n >= 1e9 ? (n / 1e9).toFixed(2) + " GB" : Math.round(n / 1e6) + " MB");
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
const sum = (items: FileEntry[]) => size(items.reduce((total, item) => total + item.bytes, 0));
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
    sum(files.filter((file) => selected.has(file.id))) + (cleared ? " cleared" : " selected");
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

// Platform auto-detection and multi-platform download UI.
const heroCopy: Record<PlatformId, { readonly label: string; readonly detail: string }> = {
  macos: { label: "Download for macOS", detail: "macOS 14+ (.dmg)" },
  windows: { label: "Download for Windows", detail: "Windows x64 (.msi)" },
  flatpak: { label: "Download for Linux", detail: "Linux x64 (.flatpak)" },
  nix: { label: "Run with Nix", detail: "Nix Flake (Linux & macOS)" },
};

function readStampedRelease(): ResolvedRelease {
  const raw = document.querySelector("#release-data")?.textContent;
  if (!raw) return fallbackRelease;
  try {
    const parsed = JSON.parse(raw) as Partial<ResolvedRelease>;
    if (
      typeof parsed.version === "string" &&
      parsed.downloads?.macos &&
      parsed.downloads?.windows &&
      parsed.downloads?.flatpak
    ) {
      return {
        version: parsed.version,
        download: parsed.download ?? parsed.downloads.macos.url,
        downloads: {
          macos: parsed.downloads.macos,
          macosX64: parsed.downloads.macosX64 ?? fallbackRelease.downloads.macosX64,
          windows: parsed.downloads.windows,
          flatpak: parsed.downloads.flatpak,
        },
      };
    }
  } catch {
    // Fall back to default placeholders if embedded JSON is malformed.
  }
  return fallbackRelease;
}

let currentRelease: ResolvedRelease = readStampedRelease();
const detectedOs: DetectedOs | null = detectBrowserOs();
let activePlatform: PlatformId =
  parsePlatformParam(window.location.search) ?? detectedOs ?? "macos";

const heroDownload = document.querySelector<HTMLAnchorElement>("#hero-download")!;
const heroLabel = document.querySelector<HTMLElement>("#hero-label")!;
const heroDetail = document.querySelector<HTMLElement>("#hero-detail")!;
const heroNix = document.querySelector<HTMLElement>("#hero-nix")!;
const heroNixAppStore = document.querySelector<HTMLElement>("#hero-nix-app-store")!;
const heroIcons = document.querySelectorAll<SVGSVGElement>("[data-hero-icon]");
const showNixAppStore = isMacOsPlatform(detectedOs, window.location.search);

function applyDetectedOs() {
  for (const card of document.querySelectorAll<HTMLElement>("[data-card]")) {
    const isDetected = detectedOs !== null && card.dataset.card === detectedOs;
    if (isDetected) {
      card.dataset.detected = "true";
    } else {
      delete card.dataset.detected;
    }
    const badge = card.querySelector<HTMLElement>("[data-detected-badge]");
    if (badge) badge.hidden = !isDetected;
  }
}

function renderPlatform(platform: PlatformId) {
  activePlatform = platform;
  const copy = heroCopy[platform];
  const isNix = platform === "nix";

  heroDownload.hidden = isNix;
  heroNix.hidden = !isNix;
  heroNixAppStore.hidden = !showNixAppStore;
  heroDetail.textContent = copy.detail;

  if (!isNix) {
    const target: DownloadTarget = platform;
    heroDownload.dataset.download = target;
    heroDownload.href = currentRelease.downloads[target].url;
    heroLabel.textContent = copy.label;
    for (const icon of heroIcons) {
      icon.toggleAttribute("hidden", icon.dataset.heroIcon !== target);
    }
  }
}

function applyRelease(release: ResolvedRelease) {
  currentRelease = release;

  for (const el of document.querySelectorAll<HTMLElement>("[data-version]")) {
    el.textContent = release.version;
  }

  for (const link of document.querySelectorAll<HTMLAnchorElement>("[data-download]")) {
    const target = link.dataset.download as DownloadTarget | undefined;
    if (target && target in release.downloads) {
      link.href = release.downloads[target].url;
    }
  }

  for (const link of document.querySelectorAll<HTMLAnchorElement>("[data-checksum]")) {
    const target = link.dataset.checksum as DownloadTarget | undefined;
    const sha256 = target ? release.downloads[target]?.sha256 : null;
    if (sha256) {
      link.href = sha256;
      link.hidden = false;
    } else {
      link.hidden = true;
    }
  }

  const flatpakCmd = flatpakInstallCommand(release.downloads.flatpak.filename);
  for (const el of document.querySelectorAll<HTMLElement>("[data-flatpak-cmd]")) {
    el.textContent = flatpakCmd;
  }
  for (const el of document.querySelectorAll<HTMLElement>("[data-nix-cmd]")) {
    el.textContent = nixRunCommand;
  }

  renderPlatform(activePlatform);
}

const copyTimers = new WeakMap<HTMLButtonElement, number>();

async function copyText(text: string): Promise<boolean> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fall through to legacy selection copy below.
    }
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.append(area);
  area.select();
  const ok = document.execCommand("copy");
  area.remove();
  return ok;
}

for (const button of document.querySelectorAll<HTMLButtonElement>("[data-copy-target]")) {
  button.onclick = async () => {
    const kind = button.dataset.copyTarget;
    const text =
      kind === "flatpak"
        ? flatpakInstallCommand(currentRelease.downloads.flatpak.filename)
        : nixRunCommand;
    if (!(await copyText(text))) return;

    const existing = copyTimers.get(button);
    if (existing !== undefined) window.clearTimeout(existing);
    button.textContent = "Copied";
    button.dataset.copied = "true";
    copyTimers.set(
      button,
      window.setTimeout(() => {
        button.textContent = "Copy";
        delete button.dataset.copied;
      }, 1800),
    );
  };
}

applyDetectedOs();
applyRelease(currentRelease);

async function refreshRelease() {
  const release = await fetchRelease().catch(() => undefined);
  if (!release) return;
  applyRelease(release);
}

void refreshRelease();
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) void refreshRelease();
});
