// The inspector: the selected node, boundary or edge, with the fields that edit it.

import { allSelected, applyEdit, bus, declaredEdge, select, store } from "./api.js";
import { screenRect } from "./canvas.js";
import { composeBudget, composeList, directiveOp, directiveValue, METERS, parseBudget, parseList } from "./directive.js";
import { h } from "./items.js";
import { edgeMembers } from "./edges.js";
import { locateViolation, plural } from "./geom.js";

const KINDS = [
  ["implemented", "Solid"],
  ["planned", "Planned"],
  ["test", "Test"],
  ["type", "Type"],
];

const send = (ops) => applyEdit(ops);

function row(label, control, hint) {
  return h("label", { className: "field" }, h("span", { className: "field-name", textContent: label }), control, hint ? h("span", { className: "muted small", textContent: hint }) : "");
}

/** A text input that sends its value when it changes. */
function textInput(value, onCommit, props = {}) {
  const input = h("input", { type: "text", value, spellcheck: false, ...props });
  input.addEventListener("change", () => onCommit(input.value.trim(), input));
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") input.blur();
    if (e.key === "Escape") {
      input.value = value;
      input.blur();
    }
    e.stopPropagation();
  });
  return input;
}

function section(title, ...children) {
  return h("section", { className: "pane-section" }, h("h3", { textContent: title }), ...children);
}

function link(text, sel, extra = "") {
  const button = h("button", { type: "button", className: "link", textContent: text, title: extra });
  button.addEventListener("click", () => select(sel, { fly: true }));
  return button;
}

function boundaryChoices(self) {
  const model = store.model;
  const options = [h("option", { value: "", textContent: "(top level)" })];
  const banned = new Set();
  const walk = (id) => {
    banned.add(id);
    for (const c of model.atlas.containers) if (c.parent === id) walk(c.id);
  };
  if (model.containers.has(self)) walk(self);
  for (const c of model.atlas.containers) if (!banned.has(c.id)) options.push(h("option", { value: c.id, textContent: c.lines.join(" ") + ` (${c.id})` }));
  return options;
}

function identity(id, decl, type) {
  const label = textInput(decl.label ?? "", (value) => send([{ op: "set_label", id, ...(value ? { label: value } : {}) }]), { placeholder: id });
  const name = textInput(id, (value, input) => {
    if (value && value !== id) send([{ op: "rename_id", from: id, to: value }]).then((r) => r.ok && select({ kind: type, id: value }));
    else input.value = id;
  });
  const parent = h("select", {}, ...boundaryChoices(id));
  parent.value = decl.parent ?? "";
  parent.addEventListener("change", () => send([{ op: "move_node", id, ...(parent.value ? { parent: parent.value } : {}) }]));
  return [row("Label", label), row("Id", name), type === "node" ? row("Boundary", parent) : ""];
}

function budgetSection(id) {
  const { outline } = store.state;
  const current = parseBudget(directiveValue(outline, "budget", id) ?? "");
  const brief = store.model.brief.get(id)?.budget ?? {};
  const fields = METERS.map((name) => {
    const actual = brief[name.replace("-", "_")]?.actual;
    const input = h("input", { type: "number", min: 0, value: current[name] ?? "", placeholder: "none", "aria-label": `${name} limit` });
    input.addEventListener("change", () => {
      const next = { ...current };
      if (input.value === "") delete next[name];
      else next[name] = Math.max(0, Math.floor(Number(input.value)));
      send([directiveOp("budget", id, composeBudget(next))]);
    });
    input.addEventListener("keydown", (e) => e.stopPropagation());
    const share = current[name] > 0 && actual !== undefined ? actual / current[name] : 0;
    const bar = h("span", { className: "meter" }, h("span", { className: `fill ${share > 1 ? "red" : share >= 0.85 ? "amber" : ""}`, style: `width:${Math.min(1, share) * 100}%` }));
    return h("div", { className: "budget-row" }, h("span", { className: "field-name", textContent: name }), input, bar,
      h("span", { className: "muted small num", textContent: actual === undefined ? "" : `${actual}${current[name] !== undefined ? ` / ${current[name]}` : ""}` }));
  });
  return section("Budget", ...fields);
}

function listField(id, kind, label, hint) {
  const value = directiveValue(store.state.outline, kind, id);
  return row(label, textInput(value ?? "", (text) => send([directiveOp(kind, id, composeList(parseList(text)))])), hint);
}

function findings(sel) {
  const { state, model } = store;
  const mine = state.lint.violations.filter((v) => {
    const at = locateViolation(model, state, v);
    return at && at.kind === sel.kind && (sel.kind === "edge" ? at.from === sel.from && at.to === sel.to : at.id === sel.id);
  });
  if (!mine.length) return "";
  return section(`Findings (${mine.length})`, ...mine.slice(0, 20).map((v) => h("div", { className: `finding ${v.severity}` }, h("strong", { textContent: v.kind }), h("div", { textContent: v.message }), h("code", { textContent: v.at ? `${v.at.file}:${v.at.line}` : "" }))));
}

function nodeView(id) {
  const { state, model } = store;
  const decl = model.decl.get(id);
  const node = model.nodes.get(id);
  const brief = model.brief.get(id);
  const out = state.outline.edges.filter((e) => e.from === id);
  const into = state.outline.edges.filter((e) => e.to === id);
  const edges = (list, side) => list.map((e) => link(`${side === "to" ? e.to : e.from}`, { kind: "edge", from: e.from, to: e.to }, e.kind));
  return [
    h("div", { className: "pane-title" }, h("span", { className: "pill", textContent: "node" }), h("strong", { textContent: id })),
    h("p", { className: "muted small", textContent: `${plural(node.files, "file")} · ${plural(node.findings, "finding")}${brief?.layer ? ` · layer ${brief.layer.boundary}` : ""}` }),
    ...identity(id, decl, "node"),
    budgetSection(id),
    section("Contract", listField(id, "map", "Map globs", "comma separated"), listField(id, "packages", "Packages", "allowed third-party packages"), listField(id, "exports", "Exports", "public symbols")),
    section(`Uses (${out.length})`, h("div", { className: "chips" }, ...edges(out, "to"))),
    section(`Used by (${into.length})`, h("div", { className: "chips" }, ...edges(into, "from"))),
    findings({ kind: "node", id }),
  ];
}

function containerView(id) {
  const { model, state } = store;
  const decl = model.decl.get(id);
  const kids = [...model.nodes.values(), ...model.containers.values()].filter((c) => c.parent === id);
  const rules = state.outline.directives.filter((d) => !d.subject && (d.text.split(/[\s:>,]+/).includes(id)));
  const summary = model.containers.get(id).summary;
  return [
    h("div", { className: "pane-title" }, h("span", { className: "pill", textContent: "boundary" }), h("strong", { textContent: id })),
    h("p", { className: "muted small", textContent: `${plural(summary.nodes, "node")} · ${plural(summary.findings, "finding")}` }),
    ...identity(id, decl, "container"),
    section(`Children (${kids.length})`, h("div", { className: "chips" }, ...kids.map((c) => link(c.id, { kind: model.nodes.has(c.id) ? "node" : "container", id: c.id })))),
    section("Rules", ...(rules.length ? rules.map((r) => h("code", { className: "rule", textContent: r.text })) : [h("span", { className: "muted small", textContent: "none name this boundary" })])),
    findings({ kind: "container", id }),
  ];
}

function edgeView(sel) {
  const { state, model } = store;
  const level = store.level ?? 0;
  const declared = declaredEdge(sel.from, sel.to);
  const drawn = model.atlas.levels[level]?.edges.find((e) => e.from === sel.from && e.to === sel.to);
  const members = drawn ? edgeMembers(model, level, drawn) : declared ? [declared] : [];
  const brief = state.brief.edges.find((e) => e.from === sel.from && e.to === sel.to) ?? state.brief.boundary_edges?.find((e) => e.from === sel.from && e.to === sel.to);
  const status = drawn?.status ?? brief?.status ?? "declared";
  const segments = h("div", { className: "segmented", role: "group", "aria-label": "Edge kind" });
  for (const [kind, label] of KINDS) {
    const button = h("button", { type: "button", textContent: label, className: declared?.kind === kind ? "on" : "", disabled: !declared });
    button.setAttribute("aria-pressed", String(declared?.kind === kind));
    button.addEventListener("click", () => send([{ op: "set_edge_kind", from: sel.from, to: sel.to, kind }]));
    segments.append(button);
  }
  const sites = brief?.sites ?? [];
  const remove = h("button", { type: "button", className: "danger", textContent: "Delete edge", disabled: !declared });
  remove.addEventListener("click", () => bus.emit("delete-selection"));
  return [
    h("div", { className: "pane-title" }, h("span", { className: "pill", textContent: "edge" }), h("strong", { textContent: `${sel.from} → ${sel.to}` })),
    h("p", { className: "muted small" }, h("span", { className: `status s-${status}`, textContent: status }), ` · ${declared?.kind ?? drawn?.kind ?? "mixed"}`),
    declared ? row("Kind", segments) : h("p", { className: "muted small", textContent: `This arrow merges ${members.length} declared edge${members.length === 1 ? "" : "s"}; zoom in or pick one below to edit it.` }),
    members.length && !declared ? section("Edges", h("div", { className: "chips" }, ...members.map((m) => link(`${m.from} → ${m.to}`, { kind: "edge", from: m.from, to: m.to }, m.kind)))) : "",
    section(`Sites (${sites.length})`, ...(sites.length ? sites.slice(0, 40).map((s) => h("code", { className: "site", textContent: `${s.file}:${s.line}${s.test_only ? " (test)" : ""}` })) : [h("span", { className: "muted small", textContent: "no import site realises this edge" })]), sites.length > 40 ? h("span", { className: "muted small", textContent: `+${sites.length - 40} more` }) : ""),
    brief?.symbols?.length ? section("Symbols", h("div", { className: "chips" }, ...brief.symbols.slice(0, 30).map((s) => h("code", { className: "chip", textContent: s })))) : "",
    h("div", { className: "pane-actions" }, remove),
    findings(sel),
  ];
}

function overview() {
  const { state } = store;
  return [
    h("div", { className: "pane-title" }, h("strong", { textContent: "Nothing selected" })),
    h("p", { className: "muted small", textContent: "Click a node, boundary or arrow. Drag from the handle on a node to connect it. Right-click for more." }),
    section("Contract", h("code", { textContent: state.contract_path }), h("p", { className: "muted small", textContent: `${plural(state.outline.nodes.length, "node")} · ${plural(state.outline.boundaries.length, "boundary", "boundaries")} · ${plural(state.outline.edges.length, "edge")}` })),
  ];
}

function multiView(chosen) {
  const count = (kind) => chosen.filter((c) => c.kind === kind).length;
  const remove = h("button", { type: "button", className: "danger", textContent: `Delete ${chosen.length}` });
  remove.addEventListener("click", () => bus.emit("delete-selection"));
  return [
    h("div", { className: "pane-title" }, h("strong", { textContent: `${chosen.length} selected` })),
    h("p", { className: "muted small", textContent: `${plural(count("node"), "node")} \u00b7 ${plural(count("container"), "boundary", "boundaries")} \u00b7 ${plural(count("edge"), "arrow")}` }),
    h("div", { className: "chips" }, ...chosen.slice(0, 40).map((c) => link(c.kind === "edge" ? `${c.from} \u2192 ${c.to}` : c.id, c))),
    h("div", { className: "pane-actions" }, remove),
  ];
}

/** Puts the floating panel beside the selection, or at the right edge when nothing is drawn. */
export function placeInspector() {
  const el = document.getElementById("inspector");
  // why: the done screen replaces the page; the observer of the map can still fire once.
  if (!el) return;
  if (store.mobile || el.hidden || store.pinned) {
    el.style.left = el.style.top = el.style.maxHeight = "";
    return;
  }
  const area = document.getElementById("body").getBoundingClientRect();
  const r = screenRect(store.sel);
  const width = 316;
  let left = area.width - width - 12;
  let top = 64;
  if (r) {
    left = r.right + 14 - area.left;
    top = r.top - area.top;
    if (left + width > area.width - 8) left = r.left - width - 14 - area.left;
    if (left < 8) left = area.width - width - 12;
  }
  top = Math.max(60, Math.min(top, area.height - 160));
  el.style.left = `${left}px`;
  el.style.top = `${top}px`;
  el.style.maxHeight = `${area.height - top - 12}px`;
}

export function renderInspector() {
  const body = document.getElementById("inspector-body");
  const chosen = allSelected();
  const { sel } = store;
  const parts = chosen.length > 1 ? multiView(chosen) : !sel ? overview() : sel.kind === "node" ? nodeView(sel.id) : sel.kind === "container" ? containerView(sel.id) : edgeView(sel);
  body.replaceChildren(...parts.filter(Boolean));
  const el = document.getElementById("inspector");
  if (!store.mobile) el.hidden = !sel && !store.pinned;
  el.classList.toggle("pinned", store.pinned);
  document.getElementById("pin").setAttribute("aria-pressed", String(store.pinned));
  placeInspector();
}

export function initInspector() {
  bus.on("state", renderInspector);
  bus.on("selection", renderInspector);
  bus.on("level", renderInspector);
  bus.on("view", () => store.state && placeInspector());
  bus.on("pin", renderInspector);
  document.getElementById("pin").addEventListener("click", () => {
    store.pinned = !store.pinned;
    renderInspector();
  });
}
