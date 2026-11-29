// Arrows: one record per drawn arrow, styled by status and by how the focus relates to it, with a
// count pill for a focused arrow and the tooltip body.

import { svg } from "./items.js";
import { plural, representative } from "./geom.js";
import { edgeLook, edgeWidth } from "./layout.js";
import { nodeInfo, store } from "./api.js";

const TONES = ["impl", "test", "bad", "planned", "unreal", "in", "out", "sel", "add", "change"];
const HEAD = 9;

const markerId = (tone, open) => `dw-${tone}${open ? "-open" : ""}`;

/** The arrowhead definitions, one per tone and head. */
export function markers() {
  const defs = svg("defs");
  for (const tone of TONES) {
    for (const open of [false, true]) {
      const shape = open
        ? svg("path", { class: `m-${tone} m-open`, d: "M 1 1.5 L 9 5 L 1 8.5" })
        : svg("path", { class: `m-${tone}`, d: "M 0.5 0.5 L 9.5 5 L 0.5 9.5 z" });
      defs.append(svg("marker", { id: markerId(tone, open), viewBox: "0 0 10 10", refX: 9.5, refY: 5, markerWidth: HEAD, markerHeight: HEAD, markerUnits: "userSpaceOnUse", orient: "auto" }, shape));
    }
  }
  return defs;
}

/** Sizes the arrowheads for the zoom: HEAD px on screen. */
export function sizeMarkers(defs, k) {
  const size = HEAD / k;
  for (const m of defs.children) {
    m.setAttribute("markerWidth", size);
    m.setAttribute("markerHeight", size);
  }
}

/** Whether the toggles let an edge be drawn. */
export function edgeShown(edge, flags) {
  const kind = edge.kind ?? "";
  if (!flags.test && kind.includes("test")) return false;
  if (!flags.planned && (kind.includes("planned") || edge.status === "planned")) return false;
  return true;
}

/** The outline edges an arrow of a level stands for. */
export function edgeMembers(model, level, edge) {
  return model.outline.edges.filter(
    (o) => representative(model, o.from, level) === edge.from && representative(model, o.to, level) === edge.to,
  );
}

/** An arrow along `geo` (`{ d, mid }`, in world px). Its look follows `apply`. */
export function drawEdge(edge, geo) {
  const look = edgeLook(edge);
  const open = (edge.kind ?? "").includes("type");
  const g = svg("g", { class: "edge-g", "data-from": edge.from, "data-to": edge.to });
  const hit = svg("path", { class: "hit", d: geo.d });
  const path = svg("path", { class: `edge t-${look.tone}`, d: geo.d });
  const pill = svg("g", { class: "count-pill", style: "display:none" }, svg("rect", { class: "count-box" }), svg("text", { class: "count-text" }));
  g.append(hit, path);
  // why: the pill lives in its own layer over every arrow, so no later arrow is drawn across its number.
  const rec = {
    g,
    pill,
    edge,
    look,
    geo,
    shown: false,
    hidePill() {
      rec.pillOn = false;
      pill.style.display = "none";
    },
    apply(state, { selected = false, hot = false, added = false, changed = false } = {}) {
      const vis = hot && state.vis !== "strong" ? "strong" : state.vis;
      rec.shown = vis !== "hidden";
      const focused = state.dir !== null || selected;
      g.setAttribute("class", `edge-g v-${vis}${state.dir ? ` d-${state.dir}` : ""}${look.problem ? " problem" : ""}${selected ? " sel" : ""}${hot ? " hot" : ""}${added ? " added" : ""}${changed ? " changed" : ""}`);
      const tone = selected ? "sel" : added ? "add" : changed ? "change" : state.dir === "in" ? "in" : state.dir ? "out" : look.tone;
      path.setAttribute("marker-end", vis === "hidden" ? "" : `url(#${markerId(tone, open)})`);
      path.setAttribute("stroke-width", vis === "strong" ? (look.problem ? Math.max(2, edgeWidth(edge.count)) : Math.min(3, edgeWidth(edge.count))) : 1);
      rec.pillOn = vis === "strong" && edge.count > 1 && focused;
      pill.style.display = rec.pillOn ? "" : "none";
    },
    update(k) {
      hit.setAttribute("stroke-width", store.mobile ? 24 : 10);
      if (!rec.pillOn) return;
      const word = String(edge.count);
      const width = 12 + word.length * 6.5;
      const [box, label] = pill.children;
      const mid = geo.mid;
      box.setAttribute("x", (mid.x - width / 2 / k).toFixed(2));
      box.setAttribute("y", (mid.y - 9 / k).toFixed(2));
      box.setAttribute("width", (width / k).toFixed(2));
      box.setAttribute("height", (18 / k).toFixed(2));
      box.setAttribute("rx", (9 / k).toFixed(2));
      label.textContent = word;
      label.setAttribute("font-size", (11 / k).toFixed(2));
      label.setAttribute("x", mid.x.toFixed(2));
      label.setAttribute("y", (mid.y + 4 / k).toFixed(2));
      label.setAttribute("text-anchor", "middle");
    },
  };
  return rec;
}

/** The tooltip body of an arrow: its ends, kind, status, count, members and, close up, sites. */
export async function describeEdge(model, level, edge, street, paint) {
  const members = edgeMembers(model, level, edge);
  const lines = [
    { head: `${edge.from} → ${edge.to}` },
    { dim: `${edge.kind ?? "layer order"}, ${edge.status}, ${plural(edge.count, "site")}${edge.members > 1 ? `, ${edge.members} merged` : ""}` },
  ];
  const single = members.length === 1 && members[0].from === edge.from && members[0].to === edge.to;
  for (const m of single ? [] : members.slice(0, 6)) lines.push({ text: `${m.from} → ${m.to}  ${m.kind}` });
  if (members.length > 6) lines.push({ dim: `+${members.length - 6} more` });
  paint(lines);
  if (!street || !model.nodes.has(edge.from) || !model.nodes.has(edge.to)) return;
  const info = await nodeInfo(edge.from);
  const sites = (info?.outgoing ?? []).filter((o) => o.to === edge.to).flatMap((o) => o.sites);
  if (!sites.length || store.state.version == null) return;
  const shown = sites.slice(0, 6).map((s) => ({ text: `${s.file}:${s.line}${s.test_only ? " (test)" : ""}`, mono: true }));
  if (sites.length > 6) shown.push({ dim: `+${sites.length - 6} more` });
  paint([...lines, ...shown]);
}
