// Review mode: the diff between the original contract and the proposal, and the banner.

import { adopt, call, store, select, toast } from "./api.js";

export const nodeKey = (id) => `node:${id}`;
export const containerKey = (id) => `container:${id}`;
export const edgeKey = (from, to) => `edge:${from}>${to}`;

function entries(outline) {
  const map = new Map();
  for (const n of outline.nodes) map.set(nodeKey(n.id), { type: "node", id: n.id, sig: `${n.label}|${n.parent}`, text: n.id });
  for (const b of outline.boundaries) map.set(containerKey(b.id), { type: "container", id: b.id, sig: `${b.label}|${b.parent}`, text: b.id });
  for (const e of outline.edges) {
    map.set(edgeKey(e.from, e.to), { type: "edge", id: `${e.from}>${e.to}`, sig: `${e.kind}|${e.label}`, text: `${e.from} to ${e.to} (${e.kind})` });
  }
  return map;
}

/**
 * Sorts every element of two outlines: `added` and `changed` are sets of keys of the proposal,
 * `removed` lists what the original had and the proposal does not. A directive that is new or gone
 * marks its subject as changed.
 */
export function classify(original, current) {
  const before = entries(original);
  const after = entries(current);
  const added = new Set();
  const changed = new Set();
  const removed = [];
  for (const [key, entry] of after) {
    if (!before.has(key)) added.add(key);
    else if (before.get(key).sig !== entry.sig) changed.add(key);
  }
  for (const [key, entry] of before) if (!after.has(key)) removed.push({ key, type: entry.type, text: entry.text });
  const texts = (outline) => new Set(outline.directives.map((d) => d.text));
  const oldTexts = texts(original);
  const newTexts = texts(current);
  const touch = (directive) => {
    const subject = directive.subject;
    for (const key of [nodeKey(subject), containerKey(subject)]) if (after.has(key) && !added.has(key)) changed.add(key);
  };
  for (const d of current.directives) if (d.subject && !oldTexts.has(d.text)) touch(d);
  for (const d of original.directives) if (d.subject && !newTexts.has(d.text)) touch(d);
  return { added, changed, removed };
}

/** A one-line description of a `changes` entry of the review state. */
export function describeChange(change) {
  const { change: kind, from, to, value } = change;
  const what = kind.replace(/_/g, " ");
  if (from && to) return `${what}: ${from} to ${to}`;
  if (value !== undefined) return `${what}: ${typeof value === "string" ? value : JSON.stringify(value)}`;
  const rest = Object.entries(change)
    .filter(([name]) => name !== "change")
    .map(([, v]) => (typeof v === "string" ? v : JSON.stringify(v)));
  return `${what}: ${rest.join(" ")}`;
}

/** The counts of a review as a line: `+2 nodes · +3 arrows · \u22121 arrow · 1 budget change`. */
export function summarizeReview(original, current) {
  const diff = classify(original, current);
  const of = (set, prefix) => [...set].filter((k) => k.startsWith(prefix)).length;
  const gone = (type) => diff.removed.filter((r) => r.type === type).length;
  const budgets = (outline) => new Map(outline.directives.filter((d) => d.kind === "budget").map((d) => [d.subject, d.text]));
  const before = budgets(original);
  const after = budgets(current);
  const budget = [...new Set([...before.keys(), ...after.keys()])].filter((k) => before.get(k) !== after.get(k)).length;
  const n = (count, one, many = `${one}s`) => `${count} ${count === 1 ? one : many}`;
  const parts = [];
  const add = (count, text) => count && parts.push(text);
  add(of(diff.added, "node:"), `+${n(of(diff.added, "node:"), "node")}`);
  add(of(diff.added, "container:"), `+${n(of(diff.added, "container:"), "boundary", "boundaries")}`);
  add(of(diff.added, "edge:"), `+${n(of(diff.added, "edge:"), "arrow")}`);
  add(gone("node"), `\u2212${n(gone("node"), "node")}`);
  add(gone("container"), `\u2212${n(gone("container"), "boundary", "boundaries")}`);
  add(gone("edge"), `\u2212${n(gone("edge"), "arrow")}`);
  add(of(diff.changed, "edge:"), n(of(diff.changed, "edge:"), "arrow change"));
  const others = of(diff.changed, "node:") + of(diff.changed, "container:");
  add(others, n(others, "element change"));
  add(budget, n(budget, "budget change"));
  return { diff, text: parts.length ? parts.join(" \u00b7 ") : "No changes" };
}

/** What the proposal leaves for the linter, as a phrase. */
export function lintAfter(state) {
  const { errors = 0, warnings = 0 } = state.lint?.summary ?? {};
  if (!errors && !warnings) return "lints clean";
  const n = (count, one) => `${count} ${one}${count === 1 ? "" : "s"}`;
  return `leaves ${[errors && n(errors, "problem"), warnings && n(warnings, "warning")].filter(Boolean).join(" and ")}`;
}

/**
 * What the proposal does to the findings of the contract on disk, matched by key: `clears` are
 * findings only the baseline has, `adds` only the proposal's. `null` without a baseline.
 */
export function lintImpact(review) {
  if (!Array.isArray(review?.baseline) || !Array.isArray(review.proposed)) return null;
  const now = new Set(review.proposed.map((f) => f.key));
  const was = new Set(review.baseline.map((f) => f.key));
  return { clears: review.baseline.filter((f) => !now.has(f.key)), adds: review.proposed.filter((f) => !was.has(f.key)) };
}

const sites = (list, severity) => list.filter((f) => f.severity === severity).reduce((total, f) => total + (f.count ?? 1), 0);

/** The impact as `{ clears, adds, extra }` phrases, counted in sites like the health pill. */
export function impactLine(impact) {
  const [ec, ea] = [sites(impact.clears, "error"), sites(impact.adds, "error")];
  const [wc, wa] = [sites(impact.clears, "warning"), sites(impact.adds, "warning")];
  const n = (count, one) => `${count} ${one}${count === 1 ? "" : "s"}`;
  const onlyWarnings = !ec && !ea && (wc || wa);
  const [clears, adds] = onlyWarnings ? [wc, wa] : [ec, ea];
  const noun = onlyWarnings ? "warning" : "problem";
  return {
    clears: `clears ${n(clears, noun)}`,
    adds: `adds ${adds}`,
    addsAny: adds > 0,
    extra: !onlyWarnings && (wc || wa) ? `warnings \u2212${wc} +${wa}` : "",
  };
}

const $ = (id) => document.getElementById(id);

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

function showDone(kind) {
  store.finished = true;
  document.body.replaceChildren(
    el("main", { className: "done" }, el("h1", { textContent: kind === "accept" ? "Accepted" : "Rejected" }),
      el("p", { textContent: kind === "accept" ? "Accepted \u2014 you can close this tab." : "Rejected \u2014 you can close this tab." })),
  );
}

/** The change list: what the proposal adds, changes and removes, then what it does to the lint. */
export function renderChanges() {
  const review = store.state.review;
  const diff = store.diff;
  if (!review || !diff) return el("p", { className: "empty", textContent: "No review in progress." });
  const rows = [];
  for (const key of diff.added) rows.push(["added", key]);
  for (const key of diff.changed) rows.push(["changed", key]);
  const out = rows.map(([kind, key]) => {
    const [type, id] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
    const button = el("button", { type: "button", className: `change ${kind}` }, el("span", { className: "change-kind", textContent: kind }), el("span", { className: "change-what", textContent: `${type === "container" ? "boundary" : type} ${id.replace(">", " \u2192 ")}` }));
    button.addEventListener("click", () => select(type === "edge" ? { kind: "edge", from: id.split(">")[0], to: id.split(">")[1] } : { kind: type, id }, { fly: true }));
    return button;
  });
  for (const gone of diff.removed) out.push(el("div", { className: "change removed" }, el("span", { className: "change-kind", textContent: "removed" }), el("span", { className: "change-what", textContent: `${gone.type === "container" ? "boundary" : gone.type} ${gone.text}` })));
  const impact = lintImpact(review);
  const lint = [];
  if (impact?.clears.length || impact?.adds.length) {
    lint.push(el("h4", { className: "group-head", textContent: "Lint impact" }));
    for (const [kind, list] of [["clears", impact.clears], ["adds", impact.adds]]) {
      for (const f of list) lint.push(el("div", { className: `change lint-${kind}` }, el("span", { className: "change-kind", textContent: kind }), el("span", { className: "change-what", textContent: f.message })));
    }
  }
  const extra = review.changes.map(describeChange);
  return el("div", { className: "changes" }, ...out, ...lint, extra.length ? el("h4", { className: "group-head", textContent: "As the diff reports it" }) : "", ...extra.map((t) => el("code", { className: "change-raw", textContent: t })));
}

/** Sends the user's decision; a refused accept (409) adopts the state it answers with. */
let deciding = false;

export async function decide(kind) {
  // why: a second tap while the first is in flight would send a second decision.
  if (deciding) return;
  deciding = true;
  try {
    await send(kind);
  } finally {
    deciding = false;
  }
}

async function send(kind) {
  const note = $("review-note").value;
  const body = kind === "accept" ? { base: store.state.version, note } : { note };
  const result = await call(`review/${kind}`, body);
  if (result.ok) return showDone(kind);
  if (result.status === 409 && result.data.state) {
    adopt(result.data.state);
    toast("the proposal changed; review it again", "warn");
  } else toast(result.data.error ?? "the decision failed", "error");
}

/** Fills the review strip from `state.review`, or hides it. */
export function renderBanner() {
  const review = store.state.review;
  const banner = $("review");
  banner.hidden = !review;
  document.body.classList.toggle("reviewing", Boolean(review));
  if (!review) return;
  const open = banner.classList.contains("open");
  const { text: counts } = summarizeReview(review.original_outline, store.state.outline);
  const accept = el("button", { id: "accept", className: "primary", type: "button", textContent: "Accept" });
  const reject = el("button", { id: "reject", className: "secondary", type: "button", textContent: "Reject" });
  accept.disabled = review.conflict;
  accept.title = review.conflict ? "The contract file changed on disk since this review began. Reject and ask for a new proposal." : "";
  accept.addEventListener("click", () => decide("accept"));
  reject.addEventListener("click", () => decide("reject"));
  const head = el("button", { type: "button", className: "rv-head", "aria-expanded": String(open) },
    el("span", { className: "rv-label", textContent: "Proposal" }),
    el("strong", { className: "rv-message", textContent: review.message ?? "An agent proposes a contract change." }),
    el("span", { className: "rv-chevron", "aria-hidden": "true" }));
  head.addEventListener("click", () => {
    const nowOpen = banner.classList.toggle("open");
    head.setAttribute("aria-expanded", String(nowOpen));
    banner.querySelector(".rv-more").replaceChildren(...(nowOpen ? [renderChanges()] : []));
    // why: the action bar grows with the note field, and the map and the sheets end above it.
    window.dispatchEvent(new Event("resize"));
  });
  const impact = lintImpact(review);
  const line = impact ? impactLine(impact) : null;
  const meta = el("div", { className: "rv-meta" }, el("span", { textContent: counts }));
  if (line) {
    meta.append(el("span", { className: "rv-impact" }, el("span", { className: "rv-clears", textContent: line.clears }), " \u00b7 ", el("span", { className: line.addsAny ? "rv-adds bad" : "rv-adds", textContent: line.adds }), line.extra ? el("span", { className: "rv-extra", textContent: ` \u00b7 ${line.extra}` }) : ""));
  }
  meta.append(el("span", { className: "rv-lint", textContent: `The result ${lintAfter(store.state)}` }));
  if (review.conflict) meta.append(el("span", { className: "bad", textContent: "The contract file changed on disk: Accept is disabled." }));
  const box = $("review-note") ?? el("input", { id: "review-note", type: "text", placeholder: "Note for the agent (optional)", "aria-label": "Note for the agent", autocomplete: "off" });
  const more = el("div", { className: "rv-more" }, open ? renderChanges() : "");
  more.addEventListener("click", (e) => {
    // why: flying to a change on the phone is pointless while the list still covers the map.
    if (!e.target.closest("button.change") || !banner.classList.contains("open")) return;
    banner.classList.remove("open");
    head.setAttribute("aria-expanded", "false");
    more.replaceChildren();
    window.dispatchEvent(new Event("resize"));
  });
  banner.replaceChildren(el("div", { className: "rv-card" }, head, meta, more), el("div", { className: "rv-actions" }, box, reject, accept));
}

/** Selects and flies to the review's focus once. */
export function focusReview() {
  const focus = store.state.review?.focus;
  if (!focus || store.focused) return;
  store.focused = true;
  select(focus.node ? { kind: store.model.nodes.has(focus.node) ? "node" : "container", id: focus.node } : { kind: "edge", from: focus.from, to: focus.to }, { fly: true });
}
