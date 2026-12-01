// The map: one SVG whose world group is panned and zoomed, redrawn per semantic-zoom level.

import { allSelected, applyEdit, bus, nodeInfo, select, selectMany, store, toast, undo } from "./api.js";
import {
  chooseLevel, deriveId, fitView, flyFrame, LEVEL_PX, levelFor, median, openScale, rectOf, representative, visibleWorld, within, wheelFactor, zoomAbout, zoomLimits,
} from "./geom.js";
import { attachGestures, followDrag } from "./gestures.js";
import { drawFrame, drawNode, drawTile, measure, svg } from "./items.js";
import { describeEdge, drawEdge, edgeMembers, edgeShown, markers, sizeMarkers } from "./edges.js";
import { anchorShifts, arrowState, crossingPlan, curveBetween, edgeKey as arrowKey, placeLabels } from "./layout.js";
import { containerKey, edgeKey, nodeKey } from "./review.js";
import { setTool } from "./tools.js";

let root, canvasSvg, world, defs, bands, over, tip, handle, rubber;
let view = { x: 0, y: 0, k: 1 };
let layer = null;
let level = 0;
let animation = 0;
let infoTimer = 0;
let hover = null;
let hoverEdge = null;
let preview = null;
let previewTimer = 0;
let arrowMode = "focus";
const MODES = ["focus", "all", "none"];
const MODE_KEY = "driftwall.studio.arrows";
const PREVIEW_MS = 150;
const selectors = new Set();
const lastRects = new Map();

const box = () => ({ w: root.clientWidth, h: root.clientHeight });
const levelPx = () => (store.mobile ? Math.max(LEVEL_PX, root.clientWidth * 0.9) : LEVEL_PX);
const insets = () => ({ top: store.insets?.top ?? 0, bottom: store.insets?.bottom ?? 0 });
let flushing = 0;
let settleTimer = 0;
let gestures = null;
let lastTouch = 0;
let tipTimer = 0;
let tipSeq = 0;
let pillId = 0;
// why: while the person has not moved the view, a resize (a panel opening) fits the drawing again.
let autoFit = false;
let startedAt = 0;
const FIT_PAD = 24;
const fixed = (n) => Math.round(n * 100) / 100;

export function currentView() {
  return { view, box: box(), level };
}

/**
 * Moves the world group, once per frame, and nothing else. The text sizes and the level follow in
 * `settle`, a moment after the view stopped changing: no DOM is rebuilt while a finger is moving.
 */
function applyView(next, { now = false } = {}) {
  view = next;
  hideTip();
  if (now) {
    cancelAnimationFrame(flushing);
    flush();
    return settle();
  }
  if (!flushing) flushing = requestAnimationFrame(flush);
  clearTimeout(settleTimer);
  settleTimer = setTimeout(settle, 120);
}

/** Lays the text out again once the canvas stopped changing size: its visible rect decides the outside labels. */
function relayout() {
  clearTimeout(settleTimer);
  settleTimer = setTimeout(settle, 120);
}

function flush() {
  flushing = 0;
  world.setAttribute("transform", `translate(${fixed(view.x)} ${fixed(view.y)}) scale(${view.k})`);
  bus.emit("view", currentView());
}

function settle() {
  clearTimeout(settleTimer);
  lod();
  bus.emit("view", currentView());
}

function lod() {
  if (!store.model) return;
  const next = chooseLevel([...store.model.containers.values()], view.k, store.model.maxLevel, level, levelPx());
  if (next !== level || !layer) return switchLevel(next);
  paintLayer();
  paintSelection();
}

function paintLayer() {
  const k = view.k;
  sizeMarkers(defs, k);
  for (const rec of layer.recs) rec.update(k);
  paintLabels();
  placeHandle();
  clearTimeout(infoTimer);
  infoTimer = setTimeout(loadInfo, 120);
}

function loadInfo() {
  const live = layer;
  const area = visibleWorld(view, box());
  for (const rec of live.recs) {
    if (!rec.wantsInfo || rec.fetched) continue;
    const n = store.model.nodes.get(rec.id);
    if (n.x > area.x + area.w || n.x + n.w < area.x || n.y > area.y + area.h || n.y + n.h < area.y) continue;
    rec.fetched = true;
    nodeInfo(rec.id).then((info) => {
      if (layer !== live) return;
      rec.setInfo(info);
      rec.update(view.k);
    });
  }
}

function buildLayer(lvl, animate) {
  const { model, flags } = store;
  const g = svg("g", { class: "lvl" });
  const bodies = svg("g", { class: "bodies" });
  const edgesLow = svg("g", { class: "edges" });
  const edgesHigh = svg("g", { class: "edges high" });
  const tops = svg("g", { class: "tops" });
  // why: focused and problem arrows with their count pills are drawn over the tile headers, or the headers would cut the pills.
  const pills = svg("g", { class: "pills" });
  const labels = svg("g", { class: "olabels" });
  g.append(bodies, edgesLow, tops, edgesHigh, pills, labels);
  const recs = [];
  const add = (rec, id) => {
    rec.id = id;
    recs.push(rec);
    bodies.append(rec.g);
    tops.append(rec.tg);
  };
  const from = (item) => {
    const old = lastRects.get(item.id);
    return animate && old && (Math.abs(old.x - item.x) > 0.5 || Math.abs(old.y - item.y) > 0.5) ? old : undefined;
  };
  const ctx = { model, flags };
  const containers = model.atlas.containers;
  for (const c of containers) if (c.depth <= lvl) add(drawFrame(c, ctx, from(c)), c.id);
  for (const c of containers) if (c.depth === lvl + 1) add(drawTile(c, ctx, from(c)), c.id);
  for (const n of model.atlas.nodes) if (n.depth <= lvl + 1) add(drawNode(n, ctx, from(n)), n.id);
  // why: with a closed tile on the map the server's wires would route around tiles; straight curves read better.
  const street = !containers.some((c) => c.depth === lvl + 1);
  const shown = model.atlas.levels[lvl].edges.filter((x) => edgeShown(x, flags));
  const pairs = street ? [] : shown.flatMap((e) => (rectOf(model, e.from) && rectOf(model, e.to) ? [{ key: arrowKey(e), from: e.from, to: e.to, a: rectOf(model, e.from), b: rectOf(model, e.to) }] : []));
  const shifts = anchorShifts(pairs);
  for (const e of shown) {
    const rec = drawEdge(e, geometry(model, e, street, shifts.get(arrowKey(e))));
    recs.push(rec);
    edgesLow.append(rec.g);
    pills.append(rec.pill);
  }
  return { level: lvl, g, recs, edgesLow, edgesHigh, labels, pills, aggs: [], named: new Map() };
}

function geometry(model, e, street, shift) {
  if (!street) {
    const a = rectOf(model, e.from);
    const b = rectOf(model, e.to);
    const curve = a && b && curveBetween(a, b, 0.1, shift?.a, shift?.b);
    if (curve) return { d: curve.d, mid: curve.mid, len: Math.hypot(curve.p1.x - curve.p0.x, curve.p1.y - curve.p0.y) };
  }
  const len = e.points.slice(1).reduce((sum, p, i) => sum + Math.hypot(p.x - e.points[i].x, p.y - e.points[i].y), 0);
  return { d: e.d, mid: e.label ?? e.points[e.points.length >> 1], len };
}

/** Outside labels for the items whose title does not fit inside them, placed in screen px (see `placeLabels`). */
function paintLabels() {
  const { k } = view;
  const items = visibleItems().map((rec) => {
    const r = itemRect(rec.id);
    return { id: rec.id, title: rec.label.text, needs: rec.label.needs, solid: rec.g.dataset.kind !== "frame", rect: { x: view.x + r.x * k, y: view.y + r.y * k, w: r.w * k, h: r.h * k } };
  });
  const placed = placeLabels({ items, bounds: visibleRect(), measure });
  layer.named.clear();
  layer.labels.replaceChildren(
    ...[...placed].map(([id, p]) => {
      const box = svg("rect", { width: p.w, height: p.h, rx: p.h / 2 });
      const label = svg("text", { x: p.w / 2, y: 12.6, "font-size": 11, "text-anchor": "middle" });
      label.textContent = p.text;
      const clip = svg("clipPath", { id: `olabel-${(pillId += 1)}` }, svg("rect", { width: p.w, height: p.h, rx: p.h / 2 }));
      label.setAttribute("clip-path", `url(#${clip.id})`);
      const g = svg("g", { class: "olabel", "data-for": id, transform: `translate(${fixed((p.x - view.x) / k)} ${fixed((p.y - view.y) / k)}) scale(${1 / k})` }, clip, box, label);
      layer.named.set(id, g);
      return g;
    }),
  );
}

function mount(next, fade) {
  const old = layer;
  layer = next;
  if (fade) next.g.classList.add("fade-in");
  world.insertBefore(next.g, over);
  if (old) {
    if (fade) {
      old.g.classList.add("fade-out");
      setTimeout(() => old.g.remove(), 200);
    } else old.g.remove();
  }
  if (fade) requestAnimationFrame(() => requestAnimationFrame(() => next.g.classList.remove("fade-in")));
  for (const rec of next.recs) {
    const item = store.model.nodes.get(rec.id) ?? store.model.containers.get(rec.id);
    if (item && !rec.edge) lastRects.set(rec.id, { x: item.x, y: item.y });
  }
  paintLayer();
  paintSelection();
}

function switchLevel(next) {
  level = next;
  store.level = next;
  mount(buildLayer(next, false), true);
  bus.emit("level", next);
}

function rebuild() {
  const { atlas } = store.model;
  bands.replaceChildren(
    ...atlas.layers.map((l, i) => svg("rect", { class: `layer${i % 2 ? " alt" : ""}`, x: 0, y: l.y, width: atlas.width, height: l.h })),
  );
  level = Math.min(level, store.model.maxLevel);
  store.level = level;
  mount(buildLayer(level, true), false);
  bus.emit("level", level);
}

/* ---- selection, focus and the review glow ---- */

/** The drawn ids a selection stands for: its representative and every drawn item inside it. */
function focusIds(sel) {
  const { model } = store;
  const ids = new Set();
  if (sel.kind === "edge") return ids;
  ids.add(representative(model, sel.id, level));
  for (const rec of layer.recs) if (!rec.edge && within(model, rec.id, sel.id)) ids.add(rec.id);
  return ids;
}

/** The focus of a list of selections: the ids arrows leave from or arrive at, the arrows chosen, and the ids kept lit. */
function focusOf(list) {
  const ids = new Set();
  const selected = new Set();
  const lit = new Set();
  for (const sel of list) {
    if (sel.kind === "edge") {
      selected.add(`${sel.from}>${sel.to}`);
      lit.add(sel.from);
      lit.add(sel.to);
    } else for (const id of focusIds(sel)) ids.add(id);
  }
  for (const rec of layer.recs) {
    if (!rec.edge) continue;
    if (ids.has(rec.edge.from) || ids.has(rec.edge.to)) {
      lit.add(rec.edge.from);
      lit.add(rec.edge.to);
    }
  }
  for (const id of ids) lit.add(id);
  return { ids, selected, lit };
}

const bothGroups = (rec, cls, on) => {
  rec.g.classList.toggle(cls, on);
  rec.tg.classList.toggle(cls, on);
};

function paintSelection() {
  if (!layer) return;
  const chosen = allSelected();
  const previewing = preview && !chosen.some((c) => c.kind !== "edge" && c.id === preview);
  const list = previewing ? [{ kind: store.model.nodes.has(preview) ? "node" : "container", id: preview }] : chosen;
  const focus = list.length ? focusOf(list) : null;
  const groups = focus ? planCrossings(list, focus) : [];
  const diff = store.diff;
  const model = store.model;
  const picked = new Set(chosen.filter((c) => c.kind === "edge").map((c) => `${c.from}>${c.to}`));
  for (const rec of layer.recs) {
    if (rec.edge) {
      const key = arrowKey(rec.edge);
      const members = diff ? edgeMembers(model, level, rec.edge) : [];
      const added = members.some((m) => diff.added.has(edgeKey(m.from, m.to)));
      const changed = members.some((m) => diff.changed.has(edgeKey(m.from, m.to)));
      const state = arrowState(rec.edge, arrowMode, focus);
      if ((added || changed) && state.vis !== "strong") state.vis = "strong";
      rec.apply(state, { selected: picked.has(key), hot: hoverEdge === key, added, changed });
      (rec.shown && state.vis === "strong" ? layer.edgesHigh : layer.edgesLow).append(rec.g);
    } else {
      const related = !focus || focus.lit.has(rec.id) || rec.g.dataset.kind === "frame";
      bothGroups(rec, "dim", !related);
      bothGroups(rec, "sel", chosen.some((c) => c.kind !== "edge" && c.id === rec.id));
      const key = model.nodes.has(rec.id) ? nodeKey(rec.id) : containerKey(rec.id);
      const subtree = (set) => (rec.g.dataset.kind === "tile" ? [...set].some((k) => within(model, k.slice(k.indexOf(":") + 1).split(">")[0], rec.id)) : set.has(key));
      bothGroups(rec, "added", Boolean(diff) && subtree(diff.added));
      bothGroups(rec, "changed", Boolean(diff) && subtree(diff.changed));
    }
  }
  for (const rec of layer.recs) if (!rec.edge) layer.named.get(rec.id)?.classList.toggle("dim", rec.g.classList.contains("dim"));
  paintGroups(groups);
  declutterPills();
  for (const rec of [...layer.recs, ...layer.aggs]) if (rec.edge) rec.update(view.k);
}

/**
 * A focused boundary shows the arrows that cross its border only; those sharing an outside
 * counterpart are merged into one (see `crossingPlan`). Sets `focus.hide` and returns the merged
 * arrows that can be drawn as curves between the two rects.
 */
function planCrossings(list, focus) {
  const boxes = list.filter((s) => s.kind === "container").map((s) => ({ id: s.id, ids: focusIds(s) }));
  if (!boxes.length) return [];
  const keep = new Set(list.filter((s) => s.kind === "node").flatMap((s) => [...focusIds(s)]));
  const plan = crossingPlan(layer.recs.filter((r) => r.edge).map((r) => r.edge), boxes, keep);
  focus.hide = plan.hide;
  const drawn = [];
  for (const g of plan.groups) {
    const a = rectOf(store.model, g.dir === "out" ? g.id : g.other);
    const b = rectOf(store.model, g.dir === "out" ? g.other : g.id);
    const curve = a && b && curveBetween(a, b, 0.1);
    if (curve) drawn.push({ ...g, curve });
    else for (const key of g.keys) plan.hide.delete(key);
  }
  return drawn;
}

/** Draws the merged arrows of a boundary focus in the top arrow layer, replacing the last ones. */
function paintGroups(groups) {
  for (const rec of layer.aggs) {
    rec.g.remove();
    rec.pill.remove();
  }
  layer.aggs = groups.map((g) => {
    const edge = { from: g.dir === "out" ? g.id : g.other, to: g.dir === "out" ? g.other : g.id, kind: "implemented", status: "implemented", count: g.count, members: g.keys.length };
    const rec = drawEdge(edge, { d: g.curve.d, mid: g.curve.mid, len: Math.hypot(g.curve.p1.x - g.curve.p0.x, g.curve.p1.y - g.curve.p0.y) });
    rec.g.dataset.agg = "1";
    rec.apply({ vis: "strong", dir: g.dir, problem: false }, {});
    layer.edgesHigh.append(rec.g);
    layer.pills.append(rec.pill);
    return rec;
  });
}

/** Keeps the count pills of the busiest arrows and drops those that would sit on top of one. */
function declutterPills() {
  const kept = [];
  const pills = [...layer.recs, ...layer.aggs].filter((r) => r.edge && r.pillOn).sort((a, b) => b.edge.count - a.edge.count);
  for (const rec of pills) {
    const at = { x: rec.geo.mid.x * view.k, y: rec.geo.mid.y * view.k };
    // why: on a short arrow the pill would cover the line it labels.
    if (rec.geo.len * view.k < 90 || kept.some((o) => Math.hypot(o.x - at.x, o.y - at.y) < 28)) rec.hidePill();
    else kept.push(at);
  }
}

/* ---- view animation ---- */

// why: where the running animation ends, so that quick zoom steps add up; `last` is the view it set
// why: last, and any other change of the view makes the animation stale.
let heading = null;

/** The view a zoom step starts from: where the running animation ends, else the view now. */
const zoomBase = () => (heading && heading.last === view ? heading.target : view);

function animateTo(target, ms = 480) {
  cancelAnimationFrame(animation);
  heading = { target, last: view };
  const size = box();
  const centre = (v) => ({ x: (size.w / 2 - v.x) / v.k, y: (size.h / 2 - v.y) / v.k });
  const a = { ...view, c: centre(view) };
  const c1 = centre(target);
  const start = performance.now();
  let lastSettle = start;
  const step = (now) => {
    const t = Math.min(1, (now - start) / ms);
    const e = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
    const k = Math.exp(Math.log(a.k) + (Math.log(target.k) - Math.log(a.k)) * e);
    const cx = a.c.x + (c1.x - a.c.x) * e;
    const cy = a.c.y + (c1.y - a.c.y) * e;
    const next = { k, x: size.w / 2 - cx * k, y: size.h / 2 - cy * k };
    applyView(next);
    if (heading) heading.last = next;
    if (t < 1) {
      if (now - lastSettle > 180) {
        lastSettle = now;
        lod();
      }
      animation = requestAnimationFrame(step);
    } else settle();
  };
  animation = requestAnimationFrame(step);
}

function go(target, animate = true, auto = false) {
  autoFit = auto;
  if (animate && !matchMedia("(prefers-reduced-motion: reduce)").matches) animateTo(target);
  else {
    cancelAnimationFrame(animation);
    applyView(target, { now: true });
  }
}

/** The part of the canvas nothing covers: below the top bar and toolbar, above the zoom control, the bottom bar and an open sheet. */
function visibleRect() {
  const { w, h } = box();
  let top = insets().top;
  let bottom = h - insets().bottom;
  if (!store.mobile) {
    const at = root.getBoundingClientRect();
    const bar = root.querySelector("#toolbar")?.getBoundingClientRect();
    const zoom = root.querySelector("#zoombar")?.getBoundingClientRect();
    if (bar?.height) top = Math.max(top, bar.bottom - at.top + 8);
    if (zoom?.height) bottom = Math.min(bottom, zoom.top - at.top - 8);
  }
  return { x: 0, y: top, w, h: Math.max(60, bottom - top) };
}

const fitOf = () => {
  const { atlas } = store.model;
  return fitView({ w: atlas.width, h: atlas.height }, visibleRect(), FIT_PAD);
};

/** The zoom range, widened to take in where the view already is. */
function limits() {
  const { atlas, maxLevel } = store.model;
  const l = zoomLimits({ fitK: fitOf().k, boxW: box().w, nodes: atlas.nodes, containers: atlas.containers, maxLevel, openPx: levelPx() });
  return { min: Math.min(l.min, view.k), max: Math.max(l.max, view.k) };
}

export function fit(animate = true) {
  go(fitOf(), animate, true);
}

function flyToSelection(sel, animate = true) {
  const { model } = store;
  const ends = sel.kind === "edge" ? [sel.from, sel.to] : [sel.id];
  const rects = ends.map((id) => rectOf(model, id)).filter(Boolean);
  if (!rects.length) return;
  const x = Math.min(...rects.map((r) => r.x));
  const y = Math.min(...rects.map((r) => r.y));
  const rect = { x, y, w: Math.max(...rects.map((r) => r.x + r.w)) - x, h: Math.max(...rects.map((r) => r.y + r.h)) - y };
  // why: the same visible rect as fit, so the bars and an open sheet never cover the item.
  const nodeW = sel.kind === "node" ? rect.w : median([...model.nodes.values()].map((n) => n.w));
  const target = flyFrame({ rect, area: visibleRect(), nodeW, pad: store.mobile ? 24 : 40 });
  const need = levelFor(model, sel.kind === "edge" ? sel.from : sel.id);
  const containers = [...model.containers.values()];
  if (need > 0 && chooseLevel(containers, target.k, model.maxLevel, 0, levelPx()) < need) {
    // why: a deep element must be reachable: zoom in until its level opens.
    const area = visibleRect();
    target.k = openScale(containers, need, model.maxLevel, levelPx());
    // why: an item wider than the area after the zoom starts at its left edge, where its title is.
    const pad = store.mobile ? 24 : 40;
    target.x = rect.w * target.k > area.w - 2 * pad ? area.x + pad - rect.x * target.k : area.x + area.w / 2 - (rect.x + rect.w / 2) * target.k;
    target.y = rect.h * target.k > area.h - 2 * pad ? area.y + pad - rect.y * target.k : area.y + area.h / 2 - (rect.y + rect.h / 2) * target.k;
  }
  go(target, animate);
}

/* ---- tooltips, handle, rubber band ---- */

/** Hides the tooltip and drops any that is still being fetched. */
function hideTip() {
  tipSeq += 1;
  clearTimeout(tipTimer);
  if (tip) tip.hidden = true;
}

function showTip(lines, x, y) {
  tip.replaceChildren(
    ...lines.map((l) => {
      const row = document.createElement("div");
      row.className = l.head ? "tip-head" : l.dim ? "tip-dim" : l.mono ? "tip-mono" : "";
      row.textContent = l.head ?? l.dim ?? l.text;
      return row;
    }),
  );
  tip.hidden = false;
  const bounds = root.getBoundingClientRect();
  const left = Math.min(x - bounds.left + 14, bounds.width - tip.offsetWidth - 8);
  const top = Math.min(y - bounds.top + 16, bounds.height - tip.offsetHeight - 8);
  tip.style.transform = `translate(${Math.max(8, left)}px, ${Math.max(8, top)}px)`;
}

function placeHandle() {
  const id = hover ?? (store.sel?.kind === "node" && lastTouch ? store.sel.id : null);
  if (!id || !layer) return void (handle.style.display = "none");
  hover = id;
  const item = store.model.nodes.get(id) ?? store.model.containers.get(id);
  if (!item) return void (handle.style.display = "none");
  handle.style.display = "";
  const r = 6 / view.k;
  const c = handle.firstChild;
  c.setAttribute("cx", item.x + item.w);
  c.setAttribute("cy", item.y + item.h / 2);
  c.setAttribute("r", r);
  c.setAttribute("stroke-width", 1.5 / view.k);
  const big = handle.lastChild;
  big.setAttribute("cx", item.x + item.w);
  big.setAttribute("cy", item.y + item.h / 2);
  big.setAttribute("r", (lastTouch ? 24 : 10) / view.k);
}

const toWorld = (e) => {
  const b = root.getBoundingClientRect();
  return { x: (e.clientX - b.left - view.x) / view.k, y: (e.clientY - b.top - view.y) / view.k };
};

/** Follows a pointer drag: `move` for each step, `up` once at the end (with whether it moved, and false when Esc or a cancel ended it). */
const drag = (e, hooks) => followDrag(canvasSvg, e, hooks);

const visibleItems = () => layer.recs.filter((r) => !r.edge);
const itemRect = (id) => rectOf(store.model, id);
const inside = (inner, outer) => inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h;

/** The innermost open frame or closed tile that contains the whole rect, or null at the top level. */
function containerAround(rect) {
  let best = null;
  for (const c of store.model.atlas.containers) {
    if (c.depth > level + 1 || !inside(rect, c)) continue;
    if (!best || c.depth > best.depth) best = c;
  }
  return best?.id ?? null;
}

/** The node or tile nearest to a world point within 32 screen px, or the item under it. */
function targetAt(ev, from) {
  const under = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.(".item");
  if (under && under.dataset.id !== from && under.dataset.kind !== "frame") return under.dataset.id;
  const p = toWorld(ev);
  let best = null;
  let near = 32 / view.k;
  for (const rec of visibleItems()) {
    if (rec.id === from || rec.g.dataset.kind === "frame") continue;
    const r = itemRect(rec.id);
    const d = Math.hypot(Math.max(r.x - p.x, 0, p.x - r.x - r.w), Math.max(r.y - p.y, 0, p.y - r.y - r.h));
    if (d < near) {
      near = d;
      best = rec.id;
    }
  }
  return best ?? (under && under.dataset.id !== from ? under.dataset.id : null);
}

function markDrop(id) {
  for (const rec of layer.recs) if (!rec.edge) rec.g.classList.toggle("drop", id !== null && rec.id === id);
}

/** Rubber-band from an item to another one: the target snaps and glows; releasing adds the edge. */
function connect(e, from, startAt) {
  const rect = itemRect(from);
  const sx = startAt ? startAt.x : rect.x + rect.w;
  const sy = startAt ? startAt.y : rect.y + rect.h / 2;
  root.classList.add("connecting");
  rubber.style.display = "";
  let target = null;
  drag(e, {
    threshold: 0,
    move(ev) {
      const p = toWorld(ev);
      rubber.setAttribute("d", `M ${sx} ${sy} L ${p.x} ${p.y}`);
      rubber.setAttribute("stroke-width", 2 / view.k);
      target = targetAt(ev, from);
      markDrop(target);
    },
    up(ev, moved, ok) {
      root.classList.remove("connecting");
      rubber.style.display = "none";
      markDrop(null);
      if (!target || !ok || !moved) return;
      const to = target;
      applyEdit([{ op: "add_edge", from, to, kind: ev.altKey ? "planned" : "implemented" }]).then((r) => r.ok && select({ kind: "edge", from, to }));
    },
  });
}

/** Drags a node: the boundary under the pointer glows and the node moves into it on release. */
function dragNode(e, id, shift) {
  const home = itemRect(id);
  const rec = layer.recs.find((r) => r.id === id && !r.edge);
  const parent = store.model.nodes.get(id).parent;
  let target = parent;
  const put = (x, y) => rec.put(x, y);
  drag(e, {
    move(ev, start) {
      bothGroups(rec, "dragging", true);
      put(home.x + (ev.clientX - start.x) / view.k, home.y + (ev.clientY - start.y) / view.k);
      const under = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.(".item");
      const id2 = under?.dataset.id ?? null;
      target = !id2 ? null : store.model.nodes.has(id2) ? store.model.nodes.get(id2).parent : id2;
      markDrop(target !== parent ? target : null);
      root.classList.toggle("drop-top", target === null && parent !== null);
    },
    up(ev, moved, ok) {
      root.classList.remove("drop-top");
      markDrop(null);
      bothGroups(rec, "dragging", false);
      if (!moved) return select({ kind: "node", id }, { toggle: shift });
      put(home.x, home.y); // why: the layout is automatic, so a node dropped where it already is snaps back
      if (!ok || target === parent) return;
      applyEdit([{ op: "move_node", id, ...(target ? { parent: target } : {}) }]);
    },
  });
}

/** Clicks select; a drag over empty space selects everything inside the rectangle. */
function clickOrBox(e, pick, shift) {
  const rect = Object.assign(document.createElement("div"), { className: "box-select" });
  const bounds = root.getBoundingClientRect();
  drag(e, {
    move(ev, start) {
      if (!rect.isConnected) root.append(rect);
      const x = Math.min(start.x, ev.clientX) - bounds.left;
      const y = Math.min(start.y, ev.clientY) - bounds.top;
      rect.style.cssText = `left:${x}px;top:${y}px;width:${Math.abs(ev.clientX - start.x)}px;height:${Math.abs(ev.clientY - start.y)}px`;
    },
    up(ev, moved, ok) {
      rect.remove();
      if (!ok) return;
      if (!moved) return select(pick, { toggle: shift });
      const a = toWorld({ clientX: Math.min(e.clientX, ev.clientX), clientY: Math.min(e.clientY, ev.clientY) });
      const b = toWorld({ clientX: Math.max(e.clientX, ev.clientX), clientY: Math.max(e.clientY, ev.clientY) });
      const area = { x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y };
      const hits = visibleItems().filter((r) => r.g.dataset.kind !== "frame" && inside(itemRect(r.id), area));
      const picked = hits.map((r) => ({ kind: store.model.nodes.has(r.id) ? "node" : "container", id: r.id }));
      selectMany(shift ? [...allSelected(), ...picked] : picked);
    },
  });
}

/** Drag a rectangle: the nodes inside become the members of a new boundary. */
function drawBoundary(e) {
  const rect = Object.assign(document.createElement("div"), { className: "box-select boundary" });
  const bounds = root.getBoundingClientRect();
  drag(e, {
    threshold: 3,
    move(ev, start) {
      if (!rect.isConnected) root.append(rect);
      rect.style.cssText = `left:${Math.min(start.x, ev.clientX) - bounds.left}px;top:${Math.min(start.y, ev.clientY) - bounds.top}px;width:${Math.abs(ev.clientX - start.x)}px;height:${Math.abs(ev.clientY - start.y)}px`;
    },
    up(ev, moved, ok) {
      rect.remove();
      setTool("select");
      if (!moved || !ok) return;
      const a = toWorld({ clientX: Math.min(e.clientX, ev.clientX), clientY: Math.min(e.clientY, ev.clientY) });
      const b = toWorld({ clientX: Math.max(e.clientX, ev.clientX), clientY: Math.max(e.clientY, ev.clientY) });
      const area = { x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y };
      const members = visibleItems().filter((r) => r.g.dataset.kind === "node" && inside(itemRect(r.id), area)).map((r) => r.id);
      const parents = new Set(members.map((m) => store.model.nodes.get(m).parent));
      createBoundary(members, parents.size === 1 ? [...parents][0] : containerAround(area));
    },
  });
}

function pickEdge(target) {
  const g = target.closest?.(".edge-g");
  return g ? { kind: "edge", from: g.dataset.from, to: g.dataset.to } : null;
}

function pickItem(target) {
  const g = target.closest?.(".item");
  if (!g) return null;
  return { kind: store.model.nodes.has(g.dataset.id) ? "node" : "container", id: g.dataset.id, frame: g.dataset.kind === "frame" };
}

function startPan(e) {
  cancelAnimationFrame(animation);
  autoFit = false;
  root.classList.add("panning");
  let last = { x: e.clientX, y: e.clientY };
  drag(e, {
    threshold: 0,
    move(ev) {
      applyView({ ...view, x: view.x + ev.clientX - last.x, y: view.y + ev.clientY - last.y });
      last = { x: ev.clientX, y: ev.clientY };
    },
    up: () => root.classList.remove("panning"),
  });
}

/** A touch on the map in the select or hand tool: the handle connects, everything else is a gesture. */
function onTouch(e) {
  lastTouch = performance.now();
  cancelAnimationFrame(animation);
  if (!gestures.active() && e.target.closest(".handle") && hover) return connect(e, hover);
  gestures.down(e);
}

/** What a tap shows: the selection, the arrow's tooltip, the neighbourhood a hover would light up. */
function tapAt(ev) {
  const under = document.elementFromPoint(ev.clientX, ev.clientY) ?? ev.target;
  const edge = pickEdge(under);
  const item = pickItem(under);
  const pick = item && !item.frame ? item : (edge ?? item);
  hideTip();
  const seq = tipSeq;
  if (edge && (!item || item.frame)) {
    const rec = layer.recs.find((r) => r.g.dataset.from === edge.from && r.g.dataset.to === edge.to);
    if (rec) describeEdge(store.model, level, rec.edge, [...layer.recs].some((r) => r.wantsInfo), (lines) => seq === tipSeq && showTip(lines, ev.clientX, ev.clientY));
    clearTimeout(tipTimer);
    tipTimer = setTimeout(hideTip, 3500);
  }
  const labelled = item && layer.recs.find((r) => !r.edge && r.id === item.id)?.tip();
  if (labelled && !edge) {
    showTip(labelled, ev.clientX, ev.clientY);
    clearTimeout(tipTimer);
    tipTimer = setTimeout(hideTip, 3500);
  }
  hover = pick && pick.kind !== "edge" && !pick.frame ? pick.id : null;
  hoverEdge = null;
  placeHandle();
  select(pick ? (pick.kind === "edge" ? pick : { kind: pick.kind, id: pick.id }) : null);
}

/** A press: the element under the finger is selected and its menu opens there. */
function pressAt(ev) {
  const under = document.elementFromPoint(ev.clientX, ev.clientY) ?? ev.target;
  const pick = pickItem(under);
  if (pick && !pick.frame) select(pick);
  navigator.vibrate?.(8);
  bus.emit("menu", { x: ev.clientX, y: ev.clientY, target: pick ? { kind: pick.kind, id: pick.id } : { kind: "canvas", at: toWorld(ev) } });
}

/** A one-finger drag that starts on the selected node moves it; anywhere else it pans. */
function claimDrag(ev) {
  const under = document.elementFromPoint(ev.clientX, ev.clientY) ?? ev.target;
  const pick = pickItem(under);
  if (!pick || pick.kind !== "node" || allSelected().length !== 1 || store.sel?.id !== pick.id) return false;
  dragNode(ev, pick.id, false);
  return true;
}

/** Two quick taps, or a double click: rename what is under the pointer, or add a node there. */
function doubleAt(x, y, under) {
  const pick = pickItem(under);
  const at = toWorld({ clientX: x, clientY: y });
  const title = pick?.frame && at.y < (rectOf(store.model, pick.id)?.y ?? 0) + 30;
  if (pick && (!pick.frame || title)) return startRename(pick.id);
  if (!pickEdge(under)) createNode(pick ? pick.id : null);
}

function onDown(e) {
  if (e.pointerType === "touch" && (store.tool === "select" || store.tool === "hand")) return onTouch(e);
  if (e.button === 1 || (e.button === 0 && (store.tool === "hand" || spaceDown))) return startPan(e);
  if (e.button !== 0) return;
  cancelAnimationFrame(animation);
  const pick = pickEdge(e.target) ?? pickItem(e.target);
  if (store.tool === "node") return drag(e, { threshold: 0, up: (ev, moved, ok) => ok && createNode(containerAround({ ...toWorld(ev), w: 0, h: 0 })) });
  if (store.tool === "boundary") return drawBoundary(e);
  if (store.tool === "arrow") {
    if (!pick || pick.kind === "edge") return;
    return connect(e, pick.id, toWorld(e));
  }
  if (e.target.closest(".handle") && hover) return connect(e, hover);
  if (pick?.kind === "node") return dragNode(e, pick.id, e.shiftKey);
  clickOrBox(e, pick, e.shiftKey);
}

function onHover(e) {
  if (e.pointerType === "touch") return;
  if (root.classList.contains("connecting") || root.classList.contains("panning")) return;
  const edge = e.target.closest?.(".edge-g");
  const overEdge = edge ? `${edge.dataset.from}>${edge.dataset.to}` : null;
  if (overEdge !== hoverEdge) {
    hoverEdge = overEdge;
    paintSelection();
  }
  const item = e.target.closest?.(".item.node, .item.tile");
  if (edge) {
    const rec = layer.recs.find((r) => r.g === edge);
    const street = [...layer.recs].some((r) => r.wantsInfo);
    const seq = tipSeq;
    describeEdge(store.model, level, rec.edge, street, (lines) => seq === tipSeq && showTip(lines, e.clientX, e.clientY));
  } else {
    const under = e.target.closest?.(".item");
    const labelled = under && layer.recs.find((r) => !r.edge && r.id === under.dataset.id)?.tip();
    if (labelled) showTip(labelled, e.clientX, e.clientY);
    else hideTip();
  }
  if (e.target.closest(".handle")) return;
  const next = item?.dataset.id ?? null;
  if (next !== hover) {
    hover = next;
    placeHandle();
    clearTimeout(previewTimer);
    if (preview) {
      preview = null;
      paintSelection();
    }
    if (next) {
      previewTimer = setTimeout(() => {
        preview = hover;
        paintSelection();
      }, PREVIEW_MS);
    }
  }
}

/** Plain wheel and two-finger scroll pan; ctrl or cmd with the wheel, and a trackpad pinch, zoom about the pointer. */
function onWheel(e) {
  e.preventDefault();
  cancelAnimationFrame(animation);
  autoFit = false;
  const b = root.getBoundingClientRect();
  const lines = e.deltaMode === 1 ? 16 : 1;
  if (e.ctrlKey || e.metaKey) applyView(zoomAbout(view, wheelFactor(e.deltaY, e.deltaMode === 1), e.clientX - b.left, e.clientY - b.top, limits()));
  else applyView({ ...view, x: view.x - e.deltaX * lines, y: view.y - e.deltaY * lines });
}

/* ---- creating in place ---- */

const taken = () => new Set([...store.model.decl.keys()]);

// why: the id is derived from the state, so a second creation before the first one is answered would
// why: pick the same id, be refused by the server, and say nothing; it is ignored instead.
let creating = false;

/** Adds a node under `parent`, selects it and asks for its name; Esc takes it back. */
async function createNode(parent) {
  if (creating) return;
  creating = true;
  const id = deriveId("new node", taken());
  const r = await applyEdit([{ op: "add_node", id, ...(parent ? { parent } : {}) }], { quiet: true }).finally(() => (creating = false));
  if (!r.ok) return;
  setTool("select");
  select({ kind: "node", id }, { fly: levelFor(store.model, id) > level });
  setTimeout(() => startRename(id, { fresh: true }), levelFor(store.model, id) > level ? 700 : 120);
}

async function createBoundary(members, parent) {
  // why: a boundary with no node is not drawn, so nothing would show where it is or let it be named.
  if (!members.length) return toast("Draw the rectangle around the nodes to group", "error");
  if (creating) return;
  creating = true;
  const id = deriveId("new boundary", taken());
  const ops = [{ op: "add_boundary", id, ...(parent ? { parent } : {}) }, ...members.map((m) => ({ op: "move_node", id: m, parent: id }))];
  const r = await applyEdit(ops, { quiet: true }).finally(() => (creating = false));
  if (!r.ok) return;
  select({ kind: "container", id });
  setTimeout(() => startRename(id, { fresh: true }), 150);
}

/** The inline editor of a label. A fresh element is named by it (its id follows) or taken back. */
function startRename(id, { fresh = false } = {}) {
  const rec = layer.recs.find((r) => r.id === id && !r.edge);
  const decl = store.model.decl.get(id);
  if (!rec || !decl) return;
  const r = rec.g.getBoundingClientRect();
  const b = root.getBoundingClientRect();
  const input = document.createElement("input");
  input.className = "rename";
  input.value = fresh ? "" : (decl.label ?? id);
  input.placeholder = fresh ? "Name it" : id;
  input.setAttribute("aria-label", `Label of ${id}`);
  const width = Math.max(190, Math.min(r.width, 420));
  const top = Math.max(8, Math.min(r.top - b.top + 6, b.height - 40));
  input.style.cssText = store.mobile
    ? `left:8px;right:8px;top:${insets().top + 8}px`
    : `left:${Math.max(8, r.left - b.left + (r.width - width) / 2)}px;top:${top}px;width:${width}px`;
  let closed = false;
  const done = (commit) => {
    if (closed) return;
    closed = true;
    const label = input.value.trim();
    input.remove();
    if (fresh) {
      if (!commit || !label) return undo();
      const next = deriveId(label, new Set([...taken()].filter((x) => x !== id)));
      const ops = [...(next === id ? [] : [{ op: "rename_id", from: id, to: next }]), { op: "set_label", id: next, label }];
      return applyEdit(ops, { record: false, say: `added ${store.model.nodes.has(id) ? "node" : "boundary"} ${next}` }).then((res) => res.ok && select({ kind: store.model.nodes.has(next) ? "node" : "container", id: next }));
    }
    if (commit && label !== (decl.label ?? "")) applyEdit([{ op: "set_label", id, ...(label ? { label } : {}) }]);
  };
  input.addEventListener("keydown", (ev) => {
    ev.stopPropagation();
    if (ev.key === "Enter") done(true);
    if (ev.key === "Escape") done(false);
  });
  input.addEventListener("blur", () => done(true));
  root.append(input);
  input.focus();
  input.select();
}

/** Where a selection is on screen, as a rect in the canvas, or null when it is not drawn. */
export function screenRect(sel) {
  if (!store.model || !sel) return null;
  const ends = sel.kind === "edge" ? [sel.from, sel.to] : [sel.id];
  const rects = ends.map((id) => rectOf(store.model, id)).filter(Boolean);
  if (!rects.length) return null;
  const x0 = Math.min(...rects.map((r) => r.x));
  const y0 = Math.min(...rects.map((r) => r.y));
  const x1 = Math.max(...rects.map((r) => r.x + r.w));
  const y1 = Math.max(...rects.map((r) => r.y + r.h));
  const b = root.getBoundingClientRect();
  return { left: b.left + view.x + x0 * view.k, top: b.top + view.y + y0 * view.k, right: b.left + view.x + x1 * view.k, bottom: b.top + view.y + y1 * view.k };
}

let spaceDown = false;

/** How arrows are drawn: `focus` (problems and the focused item's), `all` (faint) or `none`. */
export function setArrowMode(mode) {
  if (!MODES.includes(mode) || mode === arrowMode) return;
  arrowMode = mode;
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {}
  store.flags.all = mode === "all";
  paintSelection();
  bus.emit("arrow-mode", mode);
}

export const getArrowMode = () => arrowMode;

/** Focuses a node or boundary: selects it and dims what is unrelated, without moving the view. `null` clears it. */
export function focus(id) {
  if (id === null || id === undefined) return select(null);
  select({ kind: store.model.nodes.has(id) ? "node" : "container", id });
}

/** Flies the view to a node or boundary and selects it. */
export function flyTo(id, animate = true) {
  const sel = { kind: store.model.nodes.has(id) ? "node" : "container", id };
  select(sel);
  flyToSelection(sel, animate);
}

/** Calls `cb(selection)` whenever the selection changes; returns the function that stops it. */
export function onSelect(cb) {
  selectors.add(cb);
  return () => selectors.delete(cb);
}

export function initCanvas(element) {
  root = element;
  try {
    const saved = localStorage.getItem(MODE_KEY);
    if (MODES.includes(saved)) arrowMode = saved;
  } catch {}
  store.flags.all = arrowMode === "all";
  let seenAll = store.flags.all;
  canvasSvg = svg("svg", { id: "map", role: "img", "aria-label": "Architecture map" });
  defs = markers();
  bands = svg("g", { class: "bands" });
  over = svg("g", { class: "over" });
  handle = svg("g", { class: "handle", style: "display:none" }, svg("circle", {}), svg("circle", { class: "grab" }));
  rubber = svg("path", { class: "rubber", style: "display:none" });
  over.append(handle, rubber);
  world = svg("g", { id: "world" }, bands, over);
  canvasSvg.append(defs, world);
  tip = Object.assign(document.createElement("div"), { id: "tip", hidden: true });
  root.append(canvasSvg, tip);
  canvasSvg.addEventListener("pointerdown", onDown);
  canvasSvg.addEventListener("pointermove", onHover);
  canvasSvg.addEventListener("pointerleave", (e) => {
    if (e.pointerType === "touch") return;
    hideTip();
    hoverEdge = null;
    clearTimeout(previewTimer);
    preview = null;
    if (!root.classList.contains("connecting")) {
      hover = null;
      placeHandle();
      paintSelection();
    }
  });
  canvasSvg.addEventListener("wheel", onWheel, { passive: false });
  canvasSvg.addEventListener("dblclick", (e) => {
    // why: the pointer is captured by the svg, so the event target is not the item under it.
    if (performance.now() - lastTouch > 800) doubleAt(e.clientX, e.clientY, document.elementFromPoint(e.clientX, e.clientY) ?? e.target);
  });
  canvasSvg.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (performance.now() - lastTouch < 1500) return;
    const pick = pickItem(e.target);
    if (pick && !pick.frame) select(pick);
    bus.emit("menu", { x: e.clientX, y: e.clientY, target: pick ? { kind: pick.kind, id: pick.id } : { kind: "canvas", at: toWorld(e) } });
  });
  gestures = attachGestures(canvasSvg, {
    view: () => view,
    setView: (v) => {
      autoFit = false;
      applyView(v);
    },
    limits,
    done: settle,
    tap: tapAt,
    longPress: pressAt,
    dismissMenu: () => bus.emit("menu-close"),
    doubleTap: (ev) => doubleAt(ev.clientX, ev.clientY, document.elementFromPoint(ev.clientX, ev.clientY) ?? ev.target),
    takeover: claimDrag,
  });
  bus.on("fit", () => fit());
  bus.on("zoom-by", (factor) => {
    const size = box();
    const { top, bottom } = insets();
    go(zoomAbout(zoomBase(), factor, size.w / 2, top + (size.h - top - bottom) / 2, limits()), true);
  });
  bus.on("pan-to", ({ x, y }) => {
    const size = box();
    go({ ...view, x: size.w / 2 - x * view.k, y: size.h / 2 - y * view.k }, false);
  });
  bus.on("rename", startRename);
  bus.on("space", (down) => {
    spaceDown = down;
    root.classList.toggle("space", down);
  });
  bus.on("tool", (tool) => {
    for (const name of ["select", "hand", "node", "boundary", "arrow"]) root.classList.toggle(`tool-${name}`, tool === name);
  });
  bus.on("selection", ({ sel, fly }) => {
    hideTip();
    for (const cb of selectors) cb(sel);
    if (lastTouch && sel?.kind === "node") hover = sel.id;
    else if (!sel && lastTouch) hover = null;
    placeHandle();
    paintSelection();
    if (sel && fly) flyToSelection(sel, true);
  });
  bus.on("flags", () => {
    // why: the old "all edges" toggle drives the mode until the new control replaces it.
    if (store.flags.all !== seenAll) {
      seenAll = store.flags.all;
      setArrowMode(seenAll ? "all" : "focus");
    }
    if (store.model) rebuild();
  });
  bus.on("arrow-mode", () => (seenAll = store.flags.all));
  bus.on("review-paint", paintSelection);
  let first = true;
  bus.on("state", () => {
    rebuild();
    if (first) {
      first = false;
      startedAt = performance.now();
      if (store.sel) flyToSelection(store.sel, false);
      else fit(false);
    }
  });
  new ResizeObserver(() => {
    if (!store.model) return;
    if (autoFit) fit(performance.now() - startedAt > 1500);
    else relayout();
  }).observe(root);
  bus.on("insets", () => store.model && relayout());
}
