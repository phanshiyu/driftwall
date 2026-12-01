// Pure geometry and lookup helpers: semantic-zoom levels, label sizes, fit transforms, search and
// the model built from `/api/state`. Nothing here touches the DOM.

export const LEVEL_PX = 300;
export const HYSTERESIS = 0.15;
export const MIN_LABEL_PX = 9;
export const MIN_NAME_PX = 11;
export const METERS_PX = 360;
export const STREET_PX = 520;
export const MIN_K = 0.05;
export const MAX_K = 24;

export function median(values) {
  if (!values.length) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/**
 * The deepest level L, with every shallower level open too, whose depth-L containers are, by their
 * median, about LEVEL_PX wide on screen.
 * `limitPx` is the width a container needs to open (a phone wants nearly its whole width).
 * `previous` makes the edge sticky: opening needs 15 % more than the limit, staying open 15 % less.
 */
export function chooseLevel(containers, k, maxLevel, previous = 0, limitPx = LEVEL_PX) {
  let level = 0;
  for (let next = 1; next <= maxLevel; next += 1) {
    const widths = containers.filter((c) => c.depth === next).map((c) => c.w * k);
    if (!widths.length) break;
    const limit = previous >= next ? limitPx * (1 - HYSTERESIS) : limitPx * (1 + HYSTERESIS);
    // why: a level opens only after every shallower one has, so the levels are visited in order.
    if (median(widths) < limit) break;
    level = next;
  }
  return level;
}

/** How much a node card shows, from its width on screen. */
export function nodeDetail(screenWidth) {
  if (screenWidth >= STREET_PX) return "street";
  if (screenWidth >= METERS_PX) return "meters";
  return "plain";
}

/**
 * The world font size of a label that should read as `ideal` px on screen, shrunk to fit a box,
 * and whether it is big enough to be drawn at all.
 */
export function labelFit({ text, width, height = Infinity, k, ideal, maxWorld = Infinity, charWidth = 0.56, min = MIN_LABEL_PX }) {
  const byWidth = (width - 8) / Math.max(1, text.length * charWidth);
  const size = Math.min(ideal / k, byWidth, height * 0.8, maxWorld);
  return { size, visible: size > 0 && size * k >= min };
}

/** `1 file`, `2 files`: the count with its noun, plural unless it is exactly one. */
export const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** The first `n` UTF-16 units of `text`, without half of a surrogate pair at the end. */
const cutAt = (text, n) => (n > 0 && n < text.length && /[\ud800-\udbff]/.test(text[n - 1]) ? text.slice(0, n - 1) : text.slice(0, n));

/** The part of a label before its first colon: `cli: args` is `cli`. */
export const shortName = (label) => (label.includes(":") ? label.slice(0, label.indexOf(":")).trim() : label.trim());

/**
 * The name of a box, which is never hidden: the first of `names` that fits at 11 px or more, else
 * the last one cut with an ellipsis, else the last one placed outside the box (`outside`).
 */
export function fitName({ names, width, height, k, ideal = 14, maxWorld = Infinity, charWidth = 0.56 }) {
  const list = [...new Set(names.filter(Boolean))];
  for (const text of list) {
    const fit = labelFit({ text, width, height, k, ideal, maxWorld, charWidth, min: MIN_NAME_PX });
    if (fit.visible) return { text, size: fit.size, outside: false };
  }
  const last = list[list.length - 1];
  const size = Math.min(Math.max(ideal / k, MIN_NAME_PX / k), maxWorld, height * 0.8);
  if (size * k >= MIN_NAME_PX) {
    const chars = Math.floor((width - 8) / (size * charWidth));
    if (chars >= 4) return { text: `${cutAt(last, chars - 1)}\u2026`, size, outside: false };
  }
  return { text: last, size: MIN_NAME_PX / k, outside: true };
}

// why: the ids Mermaid rejects, as `NodeId::mermaid_rejects` lists them (a test keeps the two equal).
export const MERMAID_WORDS = ["class", "style", "graph", "click", "call", "href", "interpolate"];
export const MERMAID_HYPHEN_WORDS = ["class", "style", "graph", "interpolate", "end", "subgraph", "flowchart"];
const rejected = (id) => MERMAID_WORDS.includes(id) || ["end", "subgraph", "flowchart"].includes(id) || MERMAID_HYPHEN_WORDS.some((w) => id.startsWith(`${w}-`));

/** An id from a label: kebab-case, starting with a letter, not a word Mermaid reads as syntax, and not one of `taken`. */
export function deriveId(label, taken) {
  let id = shortName(label)
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (!id) id = "item";
  if (!/^[a-z]/.test(id) || rejected(id)) id = `n-${id}`;
  let unique = id;
  for (let n = 2; taken.has(unique); n += 1) unique = `${id}-${n}`;
  return unique;
}

/** The view that centres `rect` in a box of `box` px, as large as fits (at most `maxK`). */
export function fitRect(rect, box, pad = 32, maxK = 1.4) {
  const k = Math.max(MIN_K, Math.min(maxK, (box.w - 2 * pad) / rect.w, (box.h - 2 * pad) / rect.h));
  return { k, x: (box.w - rect.w * k) / 2 - rect.x * k, y: (box.h - rect.h * k) / 2 - rect.y * k };
}

export const FLY_SHARE = 0.6;
export const COMFORT_PX = 280;
export const COMFORT_OVER = 1.6;

/**
 * The view for flying to `rect` (world px) inside `area`, the part of the canvas nothing covers.
 * The item takes `FLY_SHARE` of the area in its tighter dimension, so its neighbours stay in sight;
 * one wider than the area is fitted by width, with `pad` px either side. The scale never passes the
 * one at which a node card `nodeW` world px wide is `COMFORT_OVER` times its comfortable reading
 * width. A fitted item taller than the area starts at the top of it.
 */
export function flyFrame({ rect, area, nodeW, pad = 24, share = FLY_SHARE }) {
  const cap = nodeW > 0 ? (COMFORT_OVER * COMFORT_PX) / nodeW : Infinity;
  const wide = rect.w > area.w;
  const fitted = wide ? (area.w - 2 * pad) / rect.w : Math.min((share * area.w) / rect.w, (share * area.h) / rect.h);
  const k = Math.max(MIN_K, Math.min(cap, fitted));
  const x = area.x + area.w / 2 - (rect.x + rect.w / 2) * k;
  const centred = area.y + area.h / 2 - (rect.y + rect.h / 2) * k;
  const tall = rect.h * k > area.h - 2 * pad;
  return { k, x, y: wide && tall ? area.y + pad - rect.y * k : centred };
}

/** The smallest scale at which `chooseLevel` reaches `need`, so that a deep item is drawn at all. */
export function openScale(containers, need, maxLevel, openPx) {
  let k = MIN_K;
  for (let depth = 1; depth <= need; depth += 1) {
    const mid = median(containers.filter((c) => c.depth === depth).map((c) => c.w));
    if (mid > 0) k = Math.max(k, (openPx * (1 + HYSTERESIS)) / mid);
  }
  while (k < MAX_K && chooseLevel(containers, k, maxLevel, 0, openPx) < need) k *= 1.03;
  return k;
}

/**
 * Fits the whole drawing into `box` minus the bars over it (`inset`), with a margin of `pad`. On a
 * desktop the toolbar floats over the top `clearTop` px; the drawing moves down into the slack
 * below it, if there is any, rather than shrinking.
 */
export function fitTransform(content, box, pad = 16, inset = {}, clearTop = 0) {
  const top = inset.top ?? 0;
  const bottom = inset.bottom ?? 0;
  const view = fitRect({ x: 0, y: 0, w: content.w, h: content.h }, { w: box.w, h: Math.max(40, box.h - top - bottom) }, pad, 1);
  view.y += top;
  const slack = box.h - bottom - (view.y + content.h * view.k);
  if (view.y < clearTop) view.y += Math.max(0, Math.min(clearTop - view.y, slack));
  return view;
}

/**
 * Fits the whole drawing into `area` (`{ x, y, w, h }`, the part of the canvas nothing covers),
 * centred, with `pad` px around it and never larger than 100 %.
 */
export function fitView(content, area, pad = 24) {
  const k = Math.max(MIN_K, Math.min(1, (area.w - 2 * pad) / content.w, (area.h - 2 * pad) / content.h));
  return { k, x: area.x + (area.w - content.w * k) / 2, y: area.y + (area.h - content.h * k) / 2 };
}

/**
 * The zoom range: from half the fit scale to where the smallest node fills 70 % of a viewport
 * `boxW` px wide (at most 800 %), and always far enough in for the deepest level to open (`openPx`).
 */
export function zoomLimits({ fitK, boxW, nodes, containers, maxLevel, openPx }) {
  const narrow = Math.min(...nodes.map((n) => n.w));
  let max = Number.isFinite(narrow) ? (0.7 * boxW) / narrow : fitK * 8;
  for (let depth = 1; depth <= maxLevel; depth += 1) {
    const widths = containers.filter((c) => c.depth === depth).map((c) => c.w);
    if (widths.length) max = Math.max(max, (openPx * 1.2) / median(widths));
  }
  const min = fitK * 0.5;
  return { min, max: Math.max(min * 2, Math.min(8, max)) };
}

/** The factor of one wheel event that zooms: `exp(-deltaY * 0.0025)`, at most 25 % either way per event. */
export function wheelFactor(deltaY, lines = false) {
  return Math.min(1.25, Math.max(0.8, Math.exp(-deltaY * (lines ? 16 : 1) * 0.0025)));
}

/**
 * The view while two fingers move from (a0, b0) to (a1, b1): the world point under the first
 * midpoint ends up under the second, and the scale follows the distance between the fingers.
 */
export function pinchView(start, a0, b0, a1, b1, limits = { min: MIN_K, max: MAX_K }) {
  const d0 = Math.hypot(b0.x - a0.x, b0.y - a0.y) || 1;
  const d1 = Math.hypot(b1.x - a1.x, b1.y - a1.y);
  const k = Math.min(limits.max, Math.max(limits.min, (start.k * d1) / d0));
  const wx = ((a0.x + b0.x) / 2 - start.x) / start.k;
  const wy = ((a0.y + b0.y) / 2 - start.y) / start.k;
  return { k, x: (a1.x + b1.x) / 2 - wx * k, y: (a1.y + b1.y) / 2 - wy * k };
}

export const SHEET_PEEK = 150;

/**
 * The heights a bottom sheet rests at in a window `viewport` px tall with a `bar` under it and a
 * `top` row over it: at most 85 %, and the full sheet never passes under the top row.
 */
export function sheetSnaps(viewport, bar, top = 0) {
  const room = Math.max(SHEET_PEEK, viewport - bar - top);
  const full = Math.min(room, Math.max(SHEET_PEEK + 80, Math.round(viewport * 0.85 - bar)));
  return { peek: SHEET_PEEK, half: Math.round(SHEET_PEEK + (full - SHEET_PEEK) * 0.5), full };
}

/**
 * Where a sheet released at `height` (px) moving `velocity` px/ms (up is positive) comes to rest:
 * the nearest snap to where it was heading, or null when it was thrown or pulled below the peek.
 */
export function settleSheet(height, velocity, snaps) {
  const aim = height + velocity * 140;
  if (aim < snaps.peek * 0.6) return null;
  let best = "peek";
  for (const name of ["peek", "half", "full"]) if (Math.abs(snaps[name] - aim) < Math.abs(snaps[best] - aim)) best = name;
  return best;
}

/** Zooms by `factor` keeping the screen point (px, py) still. */
export function zoomAbout(view, factor, px, py, limits = { min: MIN_K, max: MAX_K }) {
  const k = Math.min(limits.max, Math.max(limits.min, view.k * factor));
  return { k, x: px - ((px - view.x) / view.k) * k, y: py - ((py - view.y) / view.k) * k };
}

/** The part of the world a view shows, as a rect. */
export function visibleWorld(view, box) {
  return { x: -view.x / view.k, y: -view.y / view.k, w: box.w / view.k, h: box.h / view.k };
}

/** Elements matching `query`, best first: exact id, id prefix, id substring, label substring. */
export function searchItems(items, query, limit = 8) {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const scored = [];
  for (const item of items) {
    const id = item.id.toLowerCase();
    const label = (item.label ?? "").toLowerCase();
    let score = -1;
    if (id === q) score = 0;
    else if (id.startsWith(q)) score = 1;
    else if (id.includes(q)) score = 2;
    else if (label.includes(q)) score = 3;
    if (score >= 0) scored.push({ item, score });
  }
  scored.sort((a, b) => a.score - b.score || a.item.id.localeCompare(b.item.id));
  return scored.slice(0, limit).map((entry) => entry.item);
}

/** Lookups over a state: containers, nodes, outline entries, brief nodes and the search list. */
export function buildModel(state) {
  const atlas = state.atlas;
  const containers = new Map(atlas.containers.map((c) => [c.id, c]));
  const nodes = new Map(atlas.nodes.map((n) => [n.id, n]));
  const outline = state.outline;
  const decl = new Map();
  for (const n of outline.nodes) decl.set(n.id, { ...n, type: "node" });
  for (const b of outline.boundaries) decl.set(b.id, { ...b, type: "container" });
  const brief = new Map(state.brief.nodes.map((n) => [n.id, n]));
  const search = [
    ...outline.nodes.map((n) => ({ id: n.id, label: n.label, type: "node" })),
    ...outline.boundaries.map((b) => ({ id: b.id, label: b.label, type: "container" })),
  ];
  return { atlas, containers, nodes, decl, brief, search, outline, maxLevel: atlas.levels.length - 1 };
}

export function parentOf(model, id) {
  return (model.nodes.get(id) ?? model.containers.get(id))?.parent ?? null;
}

/** Whether `id` is `ancestor` or inside it. */
export function within(model, id, ancestor) {
  for (let at = id; at; at = parentOf(model, at)) if (at === ancestor) return true;
  return false;
}

/** The drawn item that stands for `id` at `level`: itself, or the tile or frame around it. */
export function representative(model, id, level) {
  let at = id;
  while (at) {
    const node = model.nodes.get(at);
    if (node) {
      if (node.depth <= level + 1) return at;
    } else {
      const container = model.containers.get(at);
      if (!container) return null;
      if (container.depth <= level + 1) return at;
    }
    at = parentOf(model, at);
  }
  return null;
}

/** The rect of a node or container in world px. */
export function rectOf(model, id) {
  const item = model.nodes.get(id) ?? model.containers.get(id);
  return item ? { x: item.x, y: item.y, w: item.w, h: item.h } : null;
}

/** The level at which `id` is first drawn as a frame (container) or card (node). */
export function levelFor(model, id) {
  const node = model.nodes.get(id);
  if (node) return Math.max(0, node.depth - 1);
  return Math.max(0, (model.containers.get(id)?.depth ?? 1) - 1);
}

/** The element a finding is about, as a selection, or null. */
export function locateViolation(model, state, violation) {
  const edge = /(\S+) -[-.]*>(?:\|[^|]*\|)? (\S+)/.exec(violation.key ?? "");
  if (edge && model.decl.has(edge[1]) && model.decl.has(edge[2])) return { kind: "edge", from: edge[1], to: edge[2] };
  const file = violation.at?.file;
  if (file === state.contract_path || file?.endsWith(`/${state.contract_path}`)) {
    const hit = [...model.decl.values()].find((d) => d.line === violation.at.line);
    if (hit) return { kind: hit.type, id: hit.id };
  }
  let best = null;
  let length = -1;
  for (const [id, node] of model.brief) {
    for (const dir of node.dirs ?? []) {
      if (file && (file === dir || file.startsWith(dir.endsWith("/") ? dir : `${dir}/`)) && dir.length > length) {
        best = id;
        length = dir.length;
      }
    }
  }
  if (best) return { kind: "node", id: best };
  const named = /`([A-Za-z][\w-]*)`/.exec(violation.message ?? "");
  return named && model.decl.has(named[1]) ? { kind: model.decl.get(named[1]).type, id: named[1] } : null;
}
