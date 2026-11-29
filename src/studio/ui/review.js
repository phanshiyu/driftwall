// Review mode: the diff between the original contract and the proposal, and the banner.

import { bus, call, store, select, toast } from "./api.js";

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

async function decide(kind) {
  const note = $("review-note").value;
  const body = kind === "accept" ? { base: store.state.version, note } : { note };
  const result = await call(`review/${kind}`, body);
  if (result.ok) return showDone(kind);
  if (result.status === 409 && result.data.state) {
    store.state = result.data.state;
    bus.emit("state");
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
    banner.classList.toggle("open");
    head.setAttribute("aria-expanded", String(banner.classList.contains("open")));
    // why: the action bar grows with the note field, and the map and the sheets end above it.
    window.dispatchEvent(new Event("resize"));
  });
  const meta = el("div", { className: "rv-meta" }, el("span", { textContent: counts }), el("span", { className: "rv-lint", textContent: `The result ${lintAfter(store.state)}` }));
  if (review.conflict) meta.append(el("span", { className: "bad", textContent: "The contract file changed on disk: Accept is disabled." }));
  const box = $("review-note") ?? el("input", { id: "review-note", type: "text", placeholder: "Note for the agent (optional)", "aria-label": "Note for the agent", autocomplete: "off" });
  const see = el("button", { type: "button", className: "rv-see", textContent: "View the change list" });
  see.addEventListener("click", () => bus.emit("open-changes"));
  const more = el("div", { className: "rv-more" }, see);
  banner.replaceChildren(el("div", { className: "rv-card" }, head, meta, more), el("div", { className: "rv-actions" }, box, reject, accept));
}

/** Selects and flies to the review's focus once. */
export function focusReview() {
  const focus = store.state.review?.focus;
  if (!focus || store.focused) return;
  store.focused = true;
  select(focus.node ? { kind: store.model.nodes.has(focus.node) ? "node" : "container", id: focus.node } : { kind: "edge", from: focus.from, to: focus.to }, { fly: true });
}
