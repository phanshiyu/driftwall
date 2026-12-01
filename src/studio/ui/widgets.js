// Toasts, dialogs, the context menu, the edit actions they drive, and the minimap.

import { allSelected, applyEdit, bus, declaredEdge, select, store, toast, undo } from "./api.js";
import { h, svg } from "./items.js";
import { plural, visibleWorld } from "./geom.js";

/* ---- toasts ---- */

function initToasts() {
  const host = document.getElementById("toasts");
  bus.on("toast", ({ text, kind, undoable }) => {
    const item = h("div", { className: `toast ${kind}`, role: kind === "error" ? "alert" : "status" }, h("span", { textContent: text }));
    if (undoable) {
      const back = h("button", { type: "button", className: "toast-undo", textContent: "Undo" });
      back.addEventListener("click", () => {
        item.remove();
        undo();
      });
      item.append(back);
    }
    host.append(item);
    while (host.children.length > 3) host.firstChild.remove();
    setTimeout(() => item.remove(), kind === "info" ? 4500 : 7000);
  });
}

/* ---- dialogs ---- */

/** Asks for values in a modal form; resolves to `{ name: value }` or null when cancelled. */
function form(title, fields, ok = "OK", intro = [], danger = false) {
  const dialog = document.getElementById("dialog");
  const inputs = fields.map((f) => {
    const control = f.options
      ? h("select", { name: f.name }, ...f.options.map(([value, label]) => h("option", { value, textContent: label })))
      : h("input", { name: f.name, type: "text", value: f.value ?? "", placeholder: f.placeholder ?? "", spellcheck: false, autocomplete: "off" });
    if (f.options && f.value) control.value = f.value;
    return h("label", { className: "field" }, h("span", { className: "field-name", textContent: f.label }), control);
  });
  const cancel = h("button", { type: "button", textContent: "Cancel", value: "cancel" });
  const submit = h("button", { type: "submit", className: danger ? "danger" : "primary", textContent: ok, value: "ok" });
  const body = h("form", {}, h("h2", { textContent: title }), ...intro, ...inputs, h("div", { className: "dialog-actions" }, cancel, submit));
  dialog.className = "";
  dialog.replaceChildren(body);
  dialog.showModal();
  inputs[0]?.querySelector("input,select")?.focus();
  // why: each form settles its own promise, so a late close event of an earlier dialog cannot answer it.
  return new Promise((resolve) => {
    cancel.addEventListener("click", () => dialog.close());
    body.addEventListener("submit", (e) => {
      e.preventDefault();
      resolve(Object.fromEntries(fields.map((f, i) => [f.name, inputs[i].querySelector("input,select").value.trim()])));
      dialog.close();
    });
    const closed = () => {
      // why: the close event of an earlier dialog can arrive while this one is already open.
      if (dialog.open) return;
      dialog.removeEventListener("close", closed);
      resolve(null);
    };
    dialog.addEventListener("close", closed);
  });
}

/* ---- edit actions ---- */

const ID = /^[A-Za-z][A-Za-z0-9_-]*$/;

export async function deleteSelection(chosen = allSelected()) {
  if (!chosen.length) return;
  const { state, model } = store;
  const nodes = chosen.filter((c) => c.kind === "node").map((c) => c.id);
  const bounds = chosen.filter((c) => c.kind === "container").map((c) => c.id);
  const gone = new Set([...nodes, ...bounds]);
  const edges = chosen.filter((c) => c.kind === "edge" && declaredEdge(c.from, c.to) && !gone.has(c.from) && !gone.has(c.to));
  if (!edges.length && !gone.size) return toast("this arrow merges several edges; zoom in and select one", "warn");
  const depth = (id) => model.containers.get(id)?.depth ?? 0;
  bounds.sort((a, b) => depth(b) - depth(a));
  for (const id of bounds) {
    const occupied = [...model.nodes.values(), ...model.containers.values()].some((c) => c.parent === id && !gone.has(c.id));
    if (occupied) return toast(`boundary ${id} still holds elements; select them too, or move them out`, "warn");
  }
  if (gone.size) {
    const touching = state.outline.edges.filter((e) => gone.has(e.from) || gone.has(e.to));
    const lines = state.outline.directives.filter((d) => gone.has(d.subject));
    const list = (items) => h("ul", { className: "dialog-list" }, ...items.slice(0, 10).map((t) => h("li", {}, h("code", { textContent: t }))), items.length > 10 ? h("li", { className: "muted", textContent: `+${items.length - 10} more` }) : "");
    const what = [nodes.length ? plural(nodes.length, "node") : "", bounds.length ? plural(bounds.length, "boundary", "boundaries") : "", edges.length ? plural(edges.length, "arrow") : ""].filter(Boolean).join(", ");
    const intro = [
      h("p", { textContent: `This removes ${what} and everything that goes with them: ${plural(touching.length, "edge")} and ${plural(lines.length, "directive")}.` }),
      touching.length ? list(touching.map((e) => `${e.from} \u2192 ${e.to}  (${e.kind})`)) : "",
      lines.length ? list(lines.map((d) => d.text)) : "",
    ];
    const title = chosen.length === 1 ? `Delete ${nodes.length ? "node" : "boundary"} ${[...gone][0]}?` : `Delete ${chosen.length} elements?`;
    if (!(await form(title, [], "Delete", intro, true))) return;
  }
  const ops = [...edges.map((e) => ({ op: "delete_edge", from: e.from, to: e.to })), ...nodes.map((id) => ({ op: "delete_node", id })), ...bounds.map((id) => ({ op: "delete_boundary", id }))];
  const r = await applyEdit(ops);
  if (r.ok) select(null);
}

async function addHere(kind, parent) {
  const values = await form(kind === "node" ? "Add a node" : "Add a boundary", [
    { name: "id", label: "Id", placeholder: kind === "node" ? "billing" : "services" },
    { name: "label", label: "Label (optional)", placeholder: "billing: invoices and payments" },
  ], "Add");
  if (!values) return;
  if (!ID.test(values.id)) return toast("an id starts with a letter and uses letters, digits, - and _", "error");
  const op = { op: kind === "node" ? "add_node" : "add_boundary", id: values.id, ...(values.label ? { label: values.label } : {}), ...(parent ? { parent } : {}) };
  const r = await applyEdit([op]);
  if (r.ok) select({ kind: kind === "node" ? "node" : "container", id: values.id }, { fly: true });
}

async function renameId(id, type) {
  const values = await form(`Rename ${id}`, [{ name: "to", label: "New id", value: id }], "Rename");
  if (!values || !values.to || values.to === id) return;
  const r = await applyEdit([{ op: "rename_id", from: id, to: values.to }]);
  if (r.ok) select({ kind: type, id: values.to });
}

async function connectFrom(id) {
  const ids = store.state.outline;
  const options = [...ids.nodes.map((n) => n.id), ...ids.boundaries.map((b) => b.id)].filter((x) => x !== id).map((x) => [x, x]);
  const values = await form(`Connect ${id} to…`, [
    { name: "to", label: "To", options },
    { name: "kind", label: "Kind", options: [["implemented", "Implemented"], ["planned", "Planned"], ["test", "Test"], ["type", "Type"]] },
  ], "Connect");
  if (!values) return;
  const r = await applyEdit([{ op: "add_edge", from: id, to: values.to, kind: values.kind }]);
  if (r.ok) select({ kind: "edge", from: id, to: values.to });
}

/* ---- context menu ---- */

/** Delete from a menu: what the menu was opened on, unless that is part of the selection, which then goes whole. */
const deleteTarget = (target) => () => deleteSelection(allSelected().some((c) => c.kind === target.kind && c.id === target.id) ? undefined : [target]);

function items(target) {
  if (target.kind === "node") {
    return [
      ["Rename", () => bus.emit("rename", target.id)],
      ["Rename id…", () => renameId(target.id, "node")],
      ["Connect…", () => connectFrom(target.id)],
      ["Delete…", deleteTarget(target)],
    ];
  }
  if (target.kind === "container") {
    return [
      ["Rename", () => bus.emit("rename", target.id)],
      ["Rename id…", () => renameId(target.id, "container")],
      ["Add node here…", () => addHere("node", target.id)],
      ["Add boundary here…", () => addHere("boundary", target.id)],
      ["Connect…", () => connectFrom(target.id)],
      ["Delete…", deleteTarget(target)],
    ];
  }
  return [["Add node at the top level…", () => addHere("node", null)], ["Add boundary at the top level…", () => addHere("boundary", null)]];
}

function initMenu() {
  const menu = document.getElementById("menu");
  const close = () => {
    menu.hidden = true;
  };
  bus.on("menu", ({ x, y, target }) => {
    const buttons = items(target).map(([label, run]) => {
      const b = h("button", { type: "button", role: "menuitem", textContent: label });
      b.addEventListener("click", () => {
        close();
        run();
      });
      return b;
    });
    menu.replaceChildren(...buttons);
    menu.hidden = false;
    menu.style.left = `${Math.min(x, window.innerWidth - menu.offsetWidth - 8)}px`;
    menu.style.top = `${Math.min(y, window.innerHeight - menu.offsetHeight - 8)}px`;
    buttons[0].focus();
  });
  menu.addEventListener("keydown", (e) => {
    const all = [...menu.querySelectorAll("button")];
    const at = all.indexOf(document.activeElement);
    if (e.key === "Escape") close();
    if (e.key === "ArrowDown") all[(at + 1) % all.length].focus();
    if (e.key === "ArrowUp") all[(at - 1 + all.length) % all.length].focus();
    e.stopPropagation();
  });
  window.addEventListener("pointerdown", (e) => !menu.contains(e.target) && close(), true);
  window.addEventListener("blur", close);
  bus.on("menu-close", close);
}

/* ---- minimap ---- */

function initMinimap() {
  const host = document.getElementById("minimap");
  const picture = svg("svg", { "aria-label": "Minimap", role: "img" });
  const port = svg("rect", { class: "mm-view" });
  host.append(picture);
  let atlas = null;
  const draw = () => {
    atlas = store.model.atlas;
    const scale = Math.min(168 / atlas.width, 112 / atlas.height);
    const width = atlas.width * scale;
    const height = atlas.height * scale;
    picture.setAttribute("viewBox", `0 0 ${atlas.width} ${atlas.height}`);
    picture.setAttribute("width", width);
    picture.setAttribute("height", height);
    const rects = [
      ...atlas.containers.filter((c) => c.depth === 1).map((c) => svg("rect", { class: "mm-tile", x: c.x, y: c.y, width: c.w, height: c.h, rx: 12 })),
      ...atlas.nodes.filter((n) => !n.parent).map((n) => svg("rect", { class: "mm-node", x: n.x, y: n.y, width: n.w, height: n.h, rx: 8 })),
    ];
    picture.replaceChildren(...rects, port);
  };
  bus.on("state", draw);
  bus.on("view", ({ view, box }) => {
    // why: a narrow canvas (an open inspector, a small window) has no room for a picture of itself.
    host.hidden = box.w < 900;
    if (!atlas) return;
    const r = visibleWorld(view, box);
    for (const [name, value] of Object.entries({ x: r.x, y: r.y, width: r.w, height: r.h })) port.setAttribute(name, value);
    port.setAttribute("stroke-width", Math.max(atlas.width, atlas.height) / 90);
  });
  const move = (e) => {
    const box = picture.getBoundingClientRect();
    bus.emit("pan-to", { x: ((e.clientX - box.left) / box.width) * atlas.width, y: ((e.clientY - box.top) / box.height) * atlas.height });
  };
  picture.addEventListener("pointerdown", (e) => {
    picture.setPointerCapture(e.pointerId);
    move(e);
    picture.addEventListener("pointermove", move);
    picture.addEventListener("pointerup", () => picture.removeEventListener("pointermove", move), { once: true });
  });
}

export function initWidgets() {
  const dialog = document.getElementById("dialog");
  // why: a tap on the backdrop is a click on the dialog element itself, outside its content box.
  dialog.addEventListener("click", (e) => {
    const r = dialog.getBoundingClientRect();
    if (e.target === dialog && (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)) dialog.close();
  });
  initToasts();
  initMenu();
  initMinimap();
  bus.on("delete-selection", deleteSelection);
}
