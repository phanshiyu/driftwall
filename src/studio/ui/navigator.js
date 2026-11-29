// The navigator: the outline tree, the lint issues by kind and, in review mode, the changes.

import { bus, select, selKey, store } from "./api.js";
import { h } from "./items.js";
import { locateViolation } from "./geom.js";
import { containerKey, describeChange, nodeKey } from "./review.js";

let tab = "outline";

function worstByElement() {
  const { state, model } = store;
  const worst = new Map();
  for (const v of state.lint.violations) {
    const at = locateViolation(model, state, v);
    if (!at || at.kind === "edge") continue;
    const rank = v.severity === "error" ? 2 : 1;
    worst.set(at.id, Math.max(worst.get(at.id) ?? 0, rank));
  }
  return worst;
}

function dot(rank) {
  return h("span", { className: `dot ${rank === 2 ? "bad" : rank === 1 ? "warn" : "ok"}`, title: rank === 2 ? "has errors" : rank === 1 ? "has warnings" : "clean" });
}

function leaf(id, label, sel, depth, rank, mark) {
  const current = store.sel && selKey(store.sel) === selKey(sel);
  const button = h("button", { type: "button", className: `tree-row${current ? " current" : ""}${mark ? ` ${mark}` : ""}`, style: `padding-left:${8 + depth * 14}px` },
    sel.kind === "node" ? dot(rank) : h("span", { className: "caret", textContent: "▾" }),
    h("span", { className: "tree-id", textContent: id }),
    h("span", { className: "tree-label muted", textContent: label && label !== id ? label.replace(new RegExp(`^${id}:\\s*`), "") : "" }));
  button.addEventListener("click", () => select(sel, { fly: true }));
  return button;
}

function outline() {
  const { outline: o } = store.state;
  const worst = worstByElement();
  const diff = store.diff;
  const rows = [];
  const mark = (key) => (diff?.added.has(key) ? "added" : diff?.changed.has(key) ? "changed" : "");
  const walk = (parent, depth) => {
    for (const b of o.boundaries.filter((x) => x.parent === parent)) {
      rows.push(leaf(b.id, b.label, { kind: "container", id: b.id }, depth, 0, mark(containerKey(b.id))));
      walk(b.id, depth + 1);
    }
    for (const n of o.nodes.filter((x) => x.parent === parent)) rows.push(leaf(n.id, n.label, { kind: "node", id: n.id }, depth, worst.get(n.id) ?? 0, mark(nodeKey(n.id))));
  };
  walk(null, 0);
  return h("div", { className: "tree" }, ...rows);
}

function issues() {
  const { state, model } = store;
  const groups = new Map();
  for (const v of state.lint.violations) {
    if (!groups.has(v.kind)) groups.set(v.kind, []);
    groups.get(v.kind).push(v);
  }
  if (!groups.size) return h("p", { className: "empty", textContent: "No findings. The code matches the contract." });
  const out = [];
  for (const [kind, list] of [...groups].sort((a, b) => a[0].localeCompare(b[0]))) {
    out.push(h("h4", { className: "group" }, h("span", { className: `dot ${list.some((v) => v.severity === "error") ? "bad" : "warn"}` }), `${kind} `, h("span", { className: "muted", textContent: String(list.length) })));
    for (const v of list) {
      const at = locateViolation(model, state, v);
      const row = h("button", { type: "button", className: "issue", disabled: !at }, h("span", { textContent: v.message }), h("code", { textContent: v.at ? `${v.at.file}:${v.at.line}` : "" }));
      row.addEventListener("click", () => at && select(at, { fly: true }));
      out.push(row);
    }
  }
  return h("div", { className: "issues" }, ...out);
}

function changes() {
  const review = store.state.review;
  const diff = store.diff;
  if (!review) return h("p", { className: "empty", textContent: "No review in progress." });
  const rows = [];
  for (const key of diff.added) rows.push(["added", key]);
  for (const key of diff.changed) rows.push(["changed", key]);
  const out = rows.map(([kind, key]) => {
    const [type, id] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
    const button = h("button", { type: "button", className: `issue change ${kind}` }, h("strong", { textContent: kind }), h("span", { textContent: ` ${type} ${id.replace(">", " → ")}` }));
    button.addEventListener("click", () => select(type === "edge" ? { kind: "edge", from: id.split(">")[0], to: id.split(">")[1] } : { kind: type, id }, { fly: true }));
    return button;
  });
  for (const gone of diff.removed) out.push(h("div", { className: "issue change removed" }, h("strong", { textContent: "removed" }), h("span", { textContent: ` ${gone.type} ${gone.text}` })));
  const extra = review.changes.map(describeChange);
  return h("div", { className: "issues" }, ...out, extra.length ? h("h4", { className: "group", textContent: "As the diff reports it" }) : "", ...extra.map((t) => h("div", { className: "issue plain" }, h("code", { textContent: t }))));
}

export function renderNavigator() {
  const reviewing = Boolean(store.state.review);
  document.getElementById("tab-changes").hidden = !reviewing;
  if (!reviewing && tab === "changes") tab = "outline";
  const issuesCount = store.state.lint.violations.length;
  document.getElementById("tab-issues").textContent = issuesCount ? `Issues ${issuesCount}` : "Issues";
  for (const t of ["outline", "issues", "changes"]) {
    const button = document.getElementById(`tab-${t}`);
    button.setAttribute("aria-selected", String(t === tab));
  }
  const body = document.getElementById("nav-body");
  body.replaceChildren(tab === "outline" ? outline() : tab === "issues" ? issues() : changes());
}

export function initNavigator() {
  for (const t of ["outline", "issues", "changes"]) {
    document.getElementById(`tab-${t}`).addEventListener("click", () => {
      tab = t;
      renderNavigator();
    });
  }
  bus.on("state", renderNavigator);
  bus.on("selection", renderNavigator);
}

export function showTab(name) {
  tab = name;
  renderNavigator();
}
