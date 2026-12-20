// Allocated bytes from RepoScanner on the five sample projects.
const projects = [
  ["atlas", 411078656],
  ["meadow", 387637248],
  ["prism", 368197632],
  ["orbit", 86351872],
  ["relay", 20029440],
];
const size = (n) =>
  n >= 1e9 ? (n / 1e9).toFixed(2) + " GB" : Math.round(n / 1e6) + " MB";
const all = document.querySelector("#all");
const repos = document.querySelector("#repos");
const output = document.querySelector("output");
const action = document.querySelector(".bottom button");
const groups = [];

function sync(box, children) {
  box.checked = children.every((item) => item.checked);
  box.indeterminate = !box.checked && children.some((item) => item.checked);
}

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
  const [box, ...files] = block.querySelectorAll("input");
  const toggle = block.querySelector("button");
  const list = block.lastElementChild;
  list.hidden = name !== "atlas";
  toggle.onclick = () => {
    list.hidden = !list.hidden;
    toggle.setAttribute("aria-expanded", String(!list.hidden));
  };
  box.onchange = () => files.forEach((file) => (file.checked = box.checked));
  groups.push({ box, files });
}

const files = groups.flatMap((group) => group.files);
const sum = (items) =>
  size(items.reduce((total, item) => total + Number(item.value), 0));
document.querySelector("#total").textContent = sum(files);
function update() {
  for (const group of groups) sync(group.box, group.files);
  sync(all, files);
  const selected = files.filter((file) => file.checked);
  output.textContent = sum(selected) + " selected";
  action.disabled = !selected.length;
}
all.onchange = () => files.forEach((file) => (file.checked = all.checked));
document.querySelector(".window").addEventListener("change", update);
action.onclick = () => {
  const reset = all.disabled;
  if (!reset) {
    output.textContent =
      sum(files.filter((file) => file.checked)) + " cleared in demo";
    repos
      .querySelectorAll("input:checked")
      .forEach((box) => box.closest("label, .row").classList.add("cleared"));
  } else {
    repos
      .querySelectorAll(".cleared")
      .forEach((row) => row.classList.remove("cleared"));
  }
  document
    .querySelectorAll(".window input")
    .forEach((box) => (box.disabled = !reset));
  if (reset) update();
  action.textContent = reset ? "Simulate cleanup" : "Reset demo";
};
update();
