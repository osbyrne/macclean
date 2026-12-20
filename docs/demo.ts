import { fetchRelease } from "./release";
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

for (const [name, modules] of projects) {
  const block = document.createElement("div");
  const target = 24576000;
  block.innerHTML = `
    <div class="row">
      <input type="checkbox" checked aria-label="Select ${name}">
      <button aria-expanded="${name === "atlas"}"><i></i>${name}</button>
      <strong>${size(modules + target)}</strong>
    </div>
    <div class="files">
      <label><input type="checkbox" checked value="${modules}">node_modules<strong>${size(modules)}</strong></label>
      <label><input type="checkbox" checked value="${target}">target<strong>${size(target)}</strong></label>
    </div>`;
  repos.append(block);
  const box = block.querySelector<HTMLInputElement>(".row input")!;
  const files = Array.from(
    block.querySelectorAll<HTMLInputElement>(".files input"),
    (input, index) => ({
      id: name + "/" + index,
      bytes: Number(input.value),
      box: input,
    }),
  );
  const toggle = block.querySelector("button")!;
  const list = block.querySelector<HTMLElement>(".files")!;
  list.hidden = name !== "atlas";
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
    if (box !== all)
      box
        .closest("label, .row")!
        .classList.toggle("cleared", cleared && box.checked);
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

async function refreshRelease() {
  const release = await fetchRelease().catch(() => undefined);
  if (!release) return;
  document.querySelector<HTMLAnchorElement>(".download")!.href = release.download;
  document.querySelector("#version")!.textContent = release.version;
}

void refreshRelease();
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) void refreshRelease();
});
