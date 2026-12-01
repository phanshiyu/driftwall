// Pure layout of the map: label split and fit, health, arrow geometry and which arrows to draw.
// Sizes here are screen px; `measure(text, size, bold)` returns the width of text in px, so the
// helpers run the same in the browser (canvas measureText) and in tests (a fixed width per char).

const ELLIPSIS = "…";

/** `cli: args and flags` is the title `cli` and the description `args and flags`. */
export function splitLabel(label) {
  const text = (label ?? "").replace(/\s+/g, " ").trim();
  const at = text.indexOf(": ");
  if (at < 0) return { title: text, desc: "" };
  return { title: text.slice(0, at).trim(), desc: text.slice(at + 2).trim() };
}

const isHigh = (unit) => unit >= 0xd800 && unit <= 0xdbff;

/** The largest cluster boundary of `text` at or before `at`. */
function graphemeStart(text, at) {
  if (typeof Intl === "undefined" || !Intl.Segmenter) return at;
  let best = 0;
  for (const { index } of new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(text)) {
    if (index > at) break;
    best = index;
  }
  return best;
}

/** `text` cut to the most characters that fit `width` with a trailing ellipsis; `chars` counts the kept ones. */
export function ellipsize(text, width, measure, size, bold = false) {
  if (measure(text, size, bold) <= width) return { text, cut: false, chars: text.length };
  let lo = 0;
  let hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (measure(text.slice(0, mid).trimEnd() + ELLIPSIS, size, bold) <= width) lo = mid;
    else hi = mid - 1;
  }
  // why: a cut inside a grapheme cluster (an emoji sequence, a base and its mark) would split it.
  if (lo && lo < text.length) lo = graphemeStart(text, lo);
  if (lo && isHigh(text.charCodeAt(lo - 1))) lo -= 1;
  return { text: lo ? text.slice(0, lo).trimEnd() + ELLIPSIS : "", cut: true, chars: lo };
}

/** Greedy word wrap into at most `maxLines` lines; whatever does not fit ends the last line with an ellipsis. */
export function wrapLines(text, width, maxLines, measure, size) {
  const words = text.split(" ").filter(Boolean);
  const lines = [];
  const starts = [];
  let i = 0;
  let cut = false;
  while (i < words.length && lines.length < maxLines) {
    starts.push(i);
    let line = words[i];
    i += 1;
    if (measure(line, size) > width) {
      lines.push(ellipsize(line, width, measure, size).text);
      cut = true;
      continue;
    }
    while (i < words.length && measure(`${line} ${words[i]}`, size) <= width) {
      line += ` ${words[i]}`;
      i += 1;
    }
    lines.push(line);
  }
  if (i < words.length && lines.length) {
    lines[lines.length - 1] = ellipsize(words.slice(starts[starts.length - 1]).join(" "), width, measure, size).text;
    cut = true;
  }
  return { lines, cut };
}

const lineOf = (size) => Math.round(size * 1.3);

/**
 * Title and description inside a box of `w` x `h` px, top-left aligned, never outside it.
 * The title takes the first of `sizes` (largest first) that fits whole, else the smallest the height
 * allows, ellipsized; if fewer than 3 characters survive it is hidden. The description follows in at
 * most `maxLines` lines of whatever height is left above `reserve`. `tooltip` says that something was
 * cut or hidden, so the full label belongs in a tooltip.
 */
export function layoutHeader({ title, desc = "", w, h, measure, sizes = [13], descSize = 12, maxLines = 2, pad = 12, padY = pad, reserve = 0, reserveRight = 0, descLimit = Infinity }) {
  const out = { title: null, lines: [], descSize, tooltip: false, bottom: 0 };
  const inner = w - 2 * pad - reserveRight;
  const room = h - padY - reserve;
  const fitting = sizes.filter((s) => lineOf(s) <= room);
  if (!title || inner < 8 || !fitting.length) {
    out.tooltip = Boolean(title || desc);
    return out;
  }
  let size = fitting.find((s) => measure(title, s, true) <= inner);
  let text = title;
  if (!size) {
    size = fitting[fitting.length - 1];
    const cut = ellipsize(title, inner, measure, size, true);
    if (cut.chars < 3 && title.length >= 3) {
      out.tooltip = true;
      return out;
    }
    text = cut.text;
    out.tooltip = cut.cut;
  }
  const top = padY;
  out.title = { text, size, x: pad, baseline: top + lineOf(size) / 2 + size * 0.35 };
  out.bottom = top + lineOf(size);
  out.descSize = size >= 13 ? descSize : Math.min(descSize, 11);
  if (!desc) return out;
  const step = lineOf(out.descSize) + 1;
  const free = Math.floor((Math.min(h - reserve, descLimit) - padY - out.bottom - 2) / step);
  const count = Math.min(maxLines, free);
  if (count < 1) {
    out.tooltip = true;
    return out;
  }
  const wrapped = wrapLines(desc, w - 2 * pad, count, measure, out.descSize);
  out.lines = wrapped.lines.map((line, i) => ({ text: line, x: pad, baseline: out.bottom + 2 + i * step + step / 2 + out.descSize * 0.3 }));
  out.bottom += 2 + wrapped.lines.length * step;
  if (wrapped.cut) out.tooltip = true;
  return out;
}

/** One line for an open boundary: the title, then the description in what is left of `w`. */
export function layoutInline({ title, desc = "", w, band, measure, pad = 12 }) {
  const out = { title: null, desc: null, tooltip: false };
  const size = [13, 12, 11].find((s) => s + 3 <= band);
  const inner = w - 2 * pad;
  if (!title || !size || inner < 8) {
    out.tooltip = Boolean(title);
    return out;
  }
  const cut = ellipsize(title, inner, measure, size, true);
  if (cut.chars < 3 && title.length >= 3) {
    out.tooltip = true;
    return out;
  }
  const baseline = band / 2 + size * 0.35;
  out.title = { text: cut.text, size, x: pad, baseline };
  out.tooltip = cut.cut;
  if (!desc) return out;
  const x = pad + measure(cut.text, size, true) + 10;
  const left = w - pad - x;
  const d = ellipsize(desc, left, measure, size);
  if (left < 48 || d.chars < 6) out.tooltip = true;
  else {
    out.desc = { text: d.text, size, x, baseline };
    if (d.cut) out.tooltip = true;
  }
  return out;
}

const ratioOf = (m) => m.actual / Math.max(1, m.limit);

/** `ok`, `warn` (a meter at 85 % or more) or `bad` (a finding or a meter over its limit). */
export function healthOf({ findings = 0, meters = [] }) {
  if (findings > 0 || meters.some((m) => m && ratioOf(m) > 1)) return "bad";
  return meters.some((m) => m && ratioOf(m) >= 0.85) ? "warn" : "ok";
}

/** The worse of two health tones. */
export const worse = (a, b) => (a === "bad" || b === "bad" ? "bad" : a === "warn" || b === "warn" ? "warn" : "ok");

/** The miniature of a tile: its descendant nodes with the tone each is coloured by and the title it shows. */
export function miniatures(nodes, titleOf = (n) => n.id) {
  return nodes.map((n) => ({ id: n.id, x: n.x, y: n.y, w: n.w, h: n.h, tone: healthOf(n), title: titleOf(n) }));
}

export const CELL_BAR = 2;
export const CELL_PAD = 6;

/**
 * The title inside a miniature cell of `w` x `h` screen px: 11 px if it fits whole, else 10 px,
 * ellipsized when at least 3 characters survive; null when the cell is too small to carry it.
 */
export function cellTitle({ title, w, h, measure }) {
  const room = w - CELL_BAR - CELL_PAD - 4;
  for (const size of [11, 10]) {
    if (h < size + 3 || room < 8) continue;
    const cut = ellipsize(title, room, measure, size);
    if (!cut.cut || (size === 10 && cut.chars >= 3)) return cut.chars ? { text: cut.text, size } : null;
  }
  return null;
}

/** The caption of a nested boundary inside a miniature, 10 px, when its top band of `band` px has room. */
export function frameCaption({ title, w, band, measure }) {
  if (band < 14 || w < 24) return null;
  const cut = ellipsize(title, w - 10, measure, 10, true);
  return cut.chars >= 3 || !cut.cut ? { text: cut.text, size: 10 } : null;
}

const LABEL_H = 18;
const LABEL_GAP = 3;
const LABEL_MAX = 150;
const touches = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/**
 * Outside labels for items whose title does not fit inside them, in screen px. `items` are
 * `{ id, rect, title, needs, solid }`: `needs` asks for a label, `solid` items block labels. The
 * biggest items choose first. A label is a pill directly above its item, else below, else beside
 * it, and is only placed where it overlaps no solid item, no placed label and stays inside
 * `bounds`. Returns a map from id to `{ x, y, w, h, text, side }`.
 */
export function placeLabels({ items, bounds, measure, size = 11 }) {
  const placed = new Map();
  const solids = items.filter((i) => i.solid);
  const asks = items.filter((i) => i.needs && i.title && touches(i.rect, bounds));
  asks.sort((a, b) => b.rect.w * b.rect.h - a.rect.w * a.rect.h || a.id.localeCompare(b.id));
  for (const item of asks) {
    const cut = ellipsize(item.title, LABEL_MAX - 14, measure, size, true);
    if (cut.cut && cut.chars < 3) continue;
    const w = Math.ceil(measure(cut.text, size, true)) + 14;
    const r = item.rect;
    const cx = r.x + r.w / 2 - w / 2;
    const across = Math.min(bounds.x + bounds.w - w - 4, Math.max(bounds.x + 4, cx));
    const tries = [
      ["above", across, r.y - LABEL_GAP - LABEL_H],
      ["below", across, r.y + r.h + LABEL_GAP],
      ["right", r.x + r.w + LABEL_GAP, r.y + r.h / 2 - LABEL_H / 2],
      ["left", r.x - LABEL_GAP - w, r.y + r.h / 2 - LABEL_H / 2],
    ];
    for (const [side, x, y] of tries) {
      const box = { x, y, w, h: LABEL_H };
      const inside = x >= bounds.x && y >= bounds.y && x + w <= bounds.x + bounds.w && y + LABEL_H <= bounds.y + bounds.h;
      if (!inside || solids.some((o) => o.id !== item.id && touches(box, o.rect)) || [...placed.values()].some((o) => touches(box, o))) continue;
      placed.set(item.id, { ...box, text: cut.text, side });
      break;
    }
  }
  return placed;
}

/** The meter footer of a card: nothing under 120 px wide, bars under 240 px or 72 px tall, captioned bars above. */
export function footerPlan(w, h, meters) {
  const shown = (meters ?? []).slice(0, 3);
  if (!shown.length || w < 120 || h < 46) return { mode: "none", reserve: 0, meters: [] };
  return w < 240 || h < 72 ? { mode: "bars", reserve: 16, meters: shown } : { mode: "captions", reserve: 32, meters: shown };
}

/** Where the ray from the centre of `rect` towards `point` leaves it. */
export function clipToRect(rect, point) {
  const cx = rect.x + rect.w / 2;
  const cy = rect.y + rect.h / 2;
  const dx = point.x - cx;
  const dy = point.y - cy;
  if (!dx && !dy) return { x: cx, y: cy };
  const t = Math.min(dx ? rect.w / 2 / Math.abs(dx) : Infinity, dy ? rect.h / 2 / Math.abs(dy) : Infinity);
  return { x: cx + dx * t, y: cy + dy * t };
}

/** The side of `rect` (`l`, `r`, `t` or `b`) that the border point `p` is on. */
export function sideOf(rect, p) {
  const d = { l: Math.abs(p.x - rect.x), r: Math.abs(p.x - rect.x - rect.w), t: Math.abs(p.y - rect.y), b: Math.abs(p.y - rect.y - rect.h) };
  return ["l", "r", "t", "b"].reduce((best, side) => (d[side] < d[best] ? side : best), "l");
}

/** `p` moved by `shift` along the side it is on, kept 6 px inside the corners. */
function slide(rect, p, shift) {
  if (!shift) return p;
  const side = sideOf(rect, p);
  if (side === "t" || side === "b") return { x: Math.min(rect.x + rect.w - 6, Math.max(rect.x + 6, p.x + shift)), y: p.y };
  return { x: p.x, y: Math.min(rect.y + rect.h - 6, Math.max(rect.y + 6, p.y + shift)) };
}

/**
 * A cubic from the border of rect `a` to the border of rect `b`, aimed centre to centre and bowed
 * to the right of its direction by `bow` (a share of the length), so that a cycle, `a -> b` and
 * `b -> a`, shows two arrows on either side of the line between them. `shiftA` and `shiftB` slide
 * the ends along their sides. Null when the rects overlap too much to leave room for a line.
 */
export function curveBetween(a, b, bow = 0.1, shiftA = 0, shiftB = 0) {
  const ca = { x: a.x + a.w / 2, y: a.y + a.h / 2 };
  const cb = { x: b.x + b.w / 2, y: b.y + b.h / 2 };
  const p0 = slide(a, clipToRect(a, cb), shiftA);
  const p1 = slide(b, clipToRect(b, ca), shiftB);
  const dx = p1.x - p0.x;
  const dy = p1.y - p0.y;
  const length = Math.hypot(dx, dy);
  const inA = (p) => p.x > a.x && p.x < a.x + a.w && p.y > a.y && p.y < a.y + a.h;
  if (length < 4 || (cb.x - ca.x) * dx + (cb.y - ca.y) * dy <= 0 || inA(p1)) return null;
  const nx = -dy / length;
  const ny = dx / length;
  const lift = length * bow;
  const c1 = { x: p0.x + dx * 0.33 + nx * lift, y: p0.y + dy * 0.33 + ny * lift };
  const c2 = { x: p0.x + dx * 0.67 + nx * lift, y: p0.y + dy * 0.67 + ny * lift };
  const mid = { x: (p0.x + 3 * c1.x + 3 * c2.x + p1.x) / 8, y: (p0.y + 3 * c1.y + 3 * c2.y + p1.y) / 8 };
  const d = `M ${p0.x.toFixed(1)} ${p0.y.toFixed(1)} C ${c1.x.toFixed(1)} ${c1.y.toFixed(1)} ${c2.x.toFixed(1)} ${c2.y.toFixed(1)} ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`;
  return { p0, c1, c2, p1, mid, d };
}

/**
 * Where along its side each arrow leaves or enters a rect, so that arrows of one tile fan out
 * instead of piling onto one point. `pairs` are `{ key, a, b }` with rects; the result maps a key
 * to `{ a, b }` shifts in world px. Arrows on a side are spread in the order of where they go.
 */
export function anchorShifts(pairs) {
  const groups = new Map();
  const add = (id, rect, end, other, key) => {
    const own = { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 };
    const side = sideOf(rect, clipToRect(rect, other));
    const along = side === "t" || side === "b" ? other.x : other.y;
    const at = `${id}|${side}`;
    if (!groups.has(at)) groups.set(at, { extent: side === "t" || side === "b" ? rect.w : rect.h, list: [] });
    groups.get(at).list.push({ key, end, along, own });
  };
  const centre = (r) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 });
  for (const p of pairs) {
    add(p.from, p.a, "a", centre(p.b), p.key);
    add(p.to, p.b, "b", centre(p.a), p.key);
  }
  const out = new Map(pairs.map((p) => [p.key, { a: 0, b: 0 }]));
  for (const { extent, list } of groups.values()) {
    list.sort((x, y) => x.along - y.along);
    const step = Math.min(48, (extent * 0.8) / list.length);
    list.forEach((item, i) => (out.get(item.key)[item.end] = (i - (list.length - 1) / 2) * step));
  }
  return out;
}

/** Line width in px for `count` merged sites: `1 + log2(count)`, at most 6. */
export const edgeWidth = (count) => Math.min(6, 1 + Math.log2(Math.max(1, count)));

/** The look of an arrow from its kind and status: a tone and whether it is a problem. */
export function edgeLook(edge) {
  const kind = edge.kind ?? "";
  const status = edge.status ?? "";
  if (status === "undeclared" || status === "denied") return { tone: "bad", problem: true };
  if (status === "declared" || status === "stale") return { tone: "unreal", problem: false };
  if (kind.includes("planned") || status === "planned") return { tone: "planned", problem: false };
  if (kind.includes("test") || status === "test-only") return { tone: "test", problem: false };
  return { tone: "impl", problem: false };
}

export const edgeKey = (e) => `${e.from}>${e.to}`;

export const MANY = 2;

/**
 * Which arrows a focused boundary shows. `inners` are `{ id, ids }`: the boundary and the drawn ids
 * inside it; `keep` are ids focused on their own, whose arrows stay as they are. Arrows inside a
 * boundary are hidden, and so are the members of `MANY` or more arrows that share an outside
 * counterpart and a direction: each such set becomes one group. Problem arrows are never touched.
 * Returns `{ hide, groups }`: the keys hidden and `{ id, other, dir, keys, count }` per group.
 */
export function crossingPlan(edges, inners, keep = new Set()) {
  const hide = new Set();
  const groups = [];
  for (const { id, ids } of inners) {
    const buckets = new Map();
    for (const e of edges) {
      const from = ids.has(e.from);
      const to = ids.has(e.to);
      if ((!from && !to) || keep.has(e.from) || keep.has(e.to) || edgeLook(e).problem) continue;
      if (from && to) {
        hide.add(edgeKey(e));
        continue;
      }
      const dir = from ? "out" : "in";
      const other = from ? e.to : e.from;
      const at = `${other}|${dir}`;
      if (!buckets.has(at)) buckets.set(at, { id, other, dir, keys: [], count: 0 });
      const bucket = buckets.get(at);
      bucket.keys.push(edgeKey(e));
      bucket.count += e.count ?? 1;
    }
    for (const bucket of buckets.values()) {
      if (bucket.keys.length < MANY) continue;
      for (const key of bucket.keys) hide.add(key);
      groups.push(bucket);
    }
  }
  return { hide, groups };
}

/**
 * How an arrow is drawn under a visibility mode: `hidden`, `faint`, or `strong`, and in which
 * `dir` (`out`, `in` or `both`) it leaves the focus. `focus` is `{ ids, selected }`: the drawn ids
 * of the focused item and what is inside it, and the keys of the selected arrows.
 */
export function arrowState(edge, mode, focus) {
  const { problem } = edgeLook(edge);
  const key = edgeKey(edge);
  const chosen = Boolean(focus?.selected?.has(key));
  let dir = null;
  if (focus) {
    const from = focus.ids.has(edge.from);
    const to = focus.ids.has(edge.to);
    dir = from && to ? "both" : from ? "out" : to ? "in" : null;
  }
  if (chosen) return { vis: "strong", dir: dir ?? "both", problem };
  if (focus?.hide?.has(key) && !problem) return { vis: "hidden", dir: null, problem };
  if (mode === "none") return { vis: "hidden", dir: null, problem };
  if (dir) return { vis: "strong", dir, problem };
  if (problem) return { vis: "strong", dir: null, problem };
  if (mode === "all") return { vis: focus ? "ghost" : "faint", dir: null, problem };
  return { vis: "hidden", dir: null, problem };
}
