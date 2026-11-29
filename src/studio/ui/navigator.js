// The navigator: the outline tree, the issues with their fixes and, in review mode, the changes.

import { applyEdit, bus, select, selKey, store, toast } from "./api.js";
import { groupIssues } from "./fixes.js";
import { icon } from "./icons.js";
import { h } from "./items.js";
import { locateViolation, plural } from "./geom.js";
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

const dot = (rank) => h("span", { className: `dot ${rank === 2 ? "bad" : rank === 1 ? "warn" : "ok"}`, title: rank === 2 ? "has problems" : rank === 1 ? "has warnings" : "clean" });

function leaf(id, label, sel, depth, rank, mark) {
  const current = store.sel && selKey(store.sel) === selKey(sel);
  const rest = label && label !== id ? label.replace(new RegExp(`^${id}:\\s*`), "") : "";
  const button = h("button", { type: "button", className: `tree-row${current ? " current" : ""}${mark ? ` ${mark}` : ""}${sel.kind === "container" ? " group" : ""}`, style: `--depth:${depth}` },
    sel.kind === "node" ? dot(rank) : icon("boundary", 14),
    h("span", { className: "tree-id", textContent: id }),
    h("span", { className: "tree-label", textContent: rest }));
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

/** Applies a fix as an ordinary edit; the toast it leaves carries Undo. */
export async function applyFix(fix) {
  if (!fix.ops.length) return toast("Kept as debt: it stays flagged");
  await applyEdit(fix.ops, { say: fix.say });
}

function evidenceText(issue) {
  const [first] = issue.evidence;
  if (!first) return "";
  return `${first.file}:${first.line}${issue.evidence.length > 1 ? ` · ${plural(issue.evidence.length, "site")}` : ""}`;
}

/** One issue: what is wrong, where, and the one-click fixes. */
export function issueCard(issue) {
  const at = locateViolation(store.model, store.state, issue.violation);
  const head = h("button", { type: "button", className: "issue-main", disabled: !at },
    h("span", { className: `dot ${issue.severity === "error" ? "bad" : "warn"}` }),
    h("span", { className: "issue-title", textContent: issue.title }),
    issue.subject ? h("code", { className: "issue-subject", textContent: issue.subject }) : "");
  head.addEventListener("click", () => at && select(at, { fly: true }));
  const fixes = issue.fixes.length
    ? h("div", { className: "fixes" }, ...issue.fixes.map((f) => {
        const b = h("button", { type: "button", className: `fix${f.danger ? " danger" : ""}`, textContent: f.label, title: f.note ?? "" });
        b.addEventListener("click", () => applyFix(f));
        return b;
      }))
    : "";
  return h("article", { className: `issue-card ${issue.severity}` }, head,
    h("p", { className: "issue-why", textContent: issue.explain }),
    evidenceText(issue) ? h("code", { className: "issue-where", textContent: evidenceText(issue) }) : "",
    fixes);
}

function issues() {
  const { state } = store;
  if (!state.lint.violations.length) {
    return h("div", { className: "empty-state" }, h("span", { className: "empty-ico" }, icon("check", 22)), h("strong", { textContent: "No problems" }), h("p", { textContent: "The code matches the contract." }));
  }
  const list = groupIssues(state.lint.violations, state.outline);
  const out = [];
  for (const [severity, title] of [["error", "Problems"], ["warning", "Warnings"]]) {
    const part = list.filter((i) => i.severity === severity);
    if (!part.length) continue;
    out.push(h("h4", { className: "group-head" }, h("span", { textContent: title }), h("span", { className: "count", textContent: String(part.length) })));
    out.push(...part.map(issueCard));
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
    const button = h("button", { type: "button", className: `change ${kind}` }, h("span", { className: "change-kind", textContent: kind }), h("span", { className: "change-what", textContent: `${type === "container" ? "boundary" : type} ${id.replace(">", " → ")}` }));
    button.addEventListener("click", () => select(type === "edge" ? { kind: "edge", from: id.split(">")[0], to: id.split(">")[1] } : { kind: type, id }, { fly: true }));
    return button;
  });
  for (const gone of diff.removed) out.push(h("div", { className: "change removed" }, h("span", { className: "change-kind", textContent: "removed" }), h("span", { className: "change-what", textContent: `${gone.type === "container" ? "boundary" : gone.type} ${gone.text}` })));
  const extra = review.changes.map(describeChange);
  return h("div", { className: "changes" }, ...out, extra.length ? h("h4", { className: "group-head", textContent: "As the diff reports it" }) : "", ...extra.map((t) => h("code", { className: "change-raw", textContent: t })));
}

export function renderNavigator() {
  const reviewing = Boolean(store.state.review);
  document.getElementById("tab-changes").hidden = !reviewing;
  if (!reviewing && tab === "changes") tab = "outline";
  const count = store.state.lint.violations.length;
  const label = document.getElementById("tab-issues");
  label.replaceChildren("Issues", count ? h("span", { className: `tab-count ${store.state.lint.summary?.errors ? "bad" : "warn"}`, textContent: String(count) }) : "");
  for (const t of ["outline", "issues", "changes"]) document.getElementById(`tab-${t}`).setAttribute("aria-selected", String(t === tab));
  const body = document.getElementById("nav-body");
  const top = body.scrollTop;
  body.replaceChildren(tab === "outline" ? outline() : tab === "issues" ? issues() : changes());
  body.scrollTop = top;
  bus.emit("tab", tab);
}

export function initNavigator() {
  for (const t of ["outline", "issues", "changes"]) {
    document.getElementById(`tab-${t}`).addEventListener("click", () => showTab(t));
  }
  bus.on("state", renderNavigator);
  bus.on("selection", renderNavigator);
}

export function showTab(name) {
  tab = name;
  renderNavigator();
}

export const currentTab = () => tab;
