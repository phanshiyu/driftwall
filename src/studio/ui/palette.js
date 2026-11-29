// The command palette: fuzzy search over nodes, boundaries, arrows and actions.

import { bus, store, select } from "./api.js";
import { icon } from "./icons.js";
import { h } from "./items.js";

/** Scores `query` as a subsequence of `text`: `{ score, at }` (higher is better) or null. */
export function fuzzy(text, query) {
  const t = text.toLowerCase();
  const q = query.toLowerCase();
  if (!q) return { score: 0, at: [] };
  const whole = t.indexOf(q);
  if (whole >= 0) {
    const boundary = whole === 0 || /[^a-z0-9]/.test(t[whole - 1]);
    const score = (whole === 0 ? 1000 : boundary ? 800 : 600) - whole - (t.length - q.length) * 0.5;
    return { score, at: [...q].map((_, i) => whole + i) };
  }
  const at = [];
  let from = 0;
  let score = 100;
  for (const ch of q) {
    const found = t.indexOf(ch, from);
    if (found < 0) return null;
    score -= found - from;
    if (found === 0 || /[^a-z0-9]/.test(t[found - 1])) score += 15;
    if (at.length && found === at[at.length - 1] + 1) score += 10;
    at.push(found);
    from = found + 1;
  }
  return { score, at };
}

const KIND_ORDER = { action: 0, container: 1, node: 2, edge: 3 };

/**
 * Items best first. Every whitespace-separated token of the query must match the title or the
 * description; `>` and arrows count as spaces so `a > b` finds the arrow `a → b`.
 */
export function rankItems(items, query, limit = 40) {
  const tokens = query.replace(/-+>|→|>/g, " ").trim().split(/\s+/).filter(Boolean);
  if (!tokens.length) {
    return [...items].sort((a, b) => KIND_ORDER[a.kind] - KIND_ORDER[b.kind] || a.title.localeCompare(b.title)).slice(0, limit).map((item) => ({ item, at: [] }));
  }
  const ranked = [];
  for (const item of items) {
    let total = 0;
    let at = [];
    let ok = true;
    for (const token of tokens) {
      const inTitle = fuzzy(item.title.replace(/→/g, " "), token);
      const inSub = inTitle ? null : fuzzy(item.sub ?? "", token);
      if (!inTitle && !inSub) {
        ok = false;
        break;
      }
      total += inTitle ? inTitle.score : inSub.score * 0.3;
      if (inTitle && tokens.length === 1) at = inTitle.at;
    }
    if (ok) ranked.push({ item, at, score: total - KIND_ORDER[item.kind] * 0.1 });
  }
  ranked.sort((a, b) => b.score - a.score || a.item.title.localeCompare(b.item.title));
  return ranked.slice(0, limit);
}

/** The searchable things of a state: nodes, boundaries, declared arrows. */
export function contractItems(outline) {
  const short = (label, id) => (label && label !== id ? label.replace(new RegExp(`^${id}:\\s*`), "") : "");
  return [
    ...outline.boundaries.map((b) => ({ kind: "container", id: b.id, title: b.id, sub: short(b.label, b.id) || "boundary" })),
    ...outline.nodes.map((n) => ({ kind: "node", id: n.id, title: n.id, sub: short(n.label, n.id) || "node" })),
    ...outline.edges.map((e) => ({ kind: "edge", from: e.from, to: e.to, title: `${e.from} → ${e.to}`, sub: e.kind })),
  ];
}

let host;
let input;
let list;
let all = [];
let shown = [];
let at = 0;
let actions = () => [];
let opener = null;

const KIND_ICON = { action: "chevron", container: "boundary", node: "node", edge: "arrow" };

function run(entry) {
  const item = entry.item;
  close();
  if (item.kind === "action") item.run();
  else if (item.kind === "edge") select({ kind: "edge", from: item.from, to: item.to }, { fly: true });
  else select({ kind: item.kind, id: item.id }, { fly: true });
}

function mark() {
  [...list.children].forEach((row, i) => {
    row.setAttribute("aria-selected", String(i === at));
    if (i === at) row.scrollIntoView({ block: "nearest" });
  });
  if (list.children[at]) input.setAttribute("aria-activedescendant", list.children[at].id);
}

function paint() {
  shown = rankItems(all, input.value);
  at = 0;
  const rows = shown.map((entry, i) => {
    const { item } = entry;
    const title = h("span", { className: "pal-title" });
    const marks = new Set(entry.at);
    for (let c = 0; c < item.title.length; c += 1) title.append(marks.has(c) ? h("mark", { textContent: item.title[c] }) : document.createTextNode(item.title[c]));
    const row = h("button", { type: "button", role: "option", className: "pal-row", id: `pal-${i}`, tabIndex: -1 },
      h("span", { className: `pal-ico k-${item.kind}` }, icon(KIND_ICON[item.kind], 16)),
      title,
      h("span", { className: "pal-sub", textContent: item.sub ?? "" }),
      item.shortcut ? h("kbd", { textContent: item.shortcut }) : "");
    row.addEventListener("pointerdown", (e) => e.preventDefault());
    row.addEventListener("click", () => run(entry));
    row.addEventListener("pointermove", () => {
      if (at !== i) {
        at = i;
        mark();
      }
    });
    return row;
  });
  list.replaceChildren(...(rows.length ? rows : [h("p", { className: "pal-empty", textContent: "Nothing matches." })]));
  mark();
}

/** Opens the palette; on a phone it fills the screen and doubles as the Search tab. */
export function openPalette(initial = "") {
  if (!host.hidden) return;
  opener = document.activeElement;
  all = [...actions(), ...contractItems(store.state.outline)];
  host.hidden = false;
  document.body.classList.add("palette-open");
  input.value = initial;
  paint();
  input.focus();
  bus.emit("palette", true);
}

export function closePalette() {
  close();
}

function close() {
  if (host.hidden) return;
  host.hidden = true;
  document.body.classList.remove("palette-open");
  if (opener instanceof HTMLElement && !store.mobile) opener.focus?.();
  bus.emit("palette", false);
}

export const paletteOpen = () => Boolean(host) && !host.hidden;

/** `getActions` returns the action items `{ kind: "action", title, sub, shortcut, run }` on each open. */
export function initPalette(getActions) {
  actions = getActions;
  input = h("input", { type: "search", id: "pal-input", placeholder: "Search nodes, arrows and actions", autocomplete: "off", spellcheck: false, role: "combobox", "aria-expanded": "true", "aria-controls": "pal-list", "aria-label": "Search nodes, arrows and actions", enterKeyHint: "go" });
  list = h("div", { id: "pal-list", role: "listbox", "aria-label": "Results" });
  const cancel = h("button", { type: "button", className: "pal-cancel", textContent: "Cancel" });
  cancel.addEventListener("click", close);
  const panel = h("div", { className: "pal-panel", role: "dialog", "aria-modal": "true", "aria-label": "Command palette" },
    h("div", { className: "pal-head" }, icon("search", 18), input, cancel), list,
    h("div", { className: "pal-foot" }, h("span", {}, h("kbd", { textContent: "↑↓" }), " move"), h("span", {}, h("kbd", { textContent: "↵" }), " go"), h("span", {}, h("kbd", { textContent: "esc" }), " close")));
  host = h("div", { id: "palette", hidden: true }, panel);
  document.body.append(host);
  host.addEventListener("pointerdown", (e) => e.target === host && close());
  input.addEventListener("input", paint);
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const n = shown.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      at = (at + (e.key === "ArrowDown" ? 1 : -1) + n) % Math.max(1, n);
      mark();
    } else if (e.key === "Enter" && shown[at]) {
      e.preventDefault();
      run(shown[at]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === "Tab") e.preventDefault();
  });
  bus.on("state", () => {
    if (!host.hidden) {
      all = [...actions(), ...contractItems(store.state.outline)];
      paint();
    }
  });
}
