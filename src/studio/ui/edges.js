// Arrows: styled by kind and status as the SVG drawing does, with count labels and tooltips.

import { svg } from "./items.js";
import { plural, representative } from "./geom.js";
import { nodeInfo, store } from "./api.js";

const COLORS = ["ink", "muted", "bad", "warn", "stale"];

/** The marker id for an arrow, by colour and head. */
function look(edge) {
  const kind = edge.kind ?? "";
  const status = edge.status ?? "";
  const color =
    status === "undeclared" || status === "denied" ? "bad"
    : status === "stale" ? "stale"
    : status === "planned-realized" ? "warn"
    : status === "test-only" || status === "open" || kind.includes("test") ? "muted"
    : "ink";
  const classes = ["edge"];
  if (kind.includes("planned")) classes.push("k-planned");
  if (kind.includes("test")) classes.push("k-test");
  classes.push(`s-${status.replace(/[^a-z0-9]/gi, "-").toLowerCase()}`);
  return { classes: classes.join(" "), color, open: kind.includes("type") };
}

const markerId = (color, open) => `dw-${color}${open ? "-open" : ""}`;

/** The arrowhead definitions, one per colour and head. */
export function markers() {
  const defs = svg("defs");
  for (const color of COLORS) {
    for (const open of [false, true]) {
      const shape = open
        ? svg("path", { class: `m-${color} m-open`, d: "M 1 1 L 9 5 L 1 9" })
        : svg("path", { class: `m-${color}`, d: "M 0 0 L 10 5 L 0 10 z" });
      defs.append(svg("marker", { id: markerId(color, open), viewBox: "0 0 10 10", refX: 10, refY: 5, markerWidth: 10, markerHeight: 10, markerUnits: "userSpaceOnUse", orient: "auto" }, shape));
    }
  }
  return defs;
}

/** Sizes the arrowheads for the zoom: about 9 px on screen. */
export function sizeMarkers(defs, k) {
  const size = Math.max(6, Math.min(40, 9 / k));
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

export function drawEdge(edge) {
  const { classes, color, open } = look(edge);
  const g = svg("g", { class: "edge-g", "data-from": edge.from, "data-to": edge.to });
  const path = svg("path", { class: classes, d: edge.d, "marker-end": `url(#${markerId(color, open)})` });
  const hit = svg("path", { class: "hit", d: edge.d });
  const count = svg("text", { class: "cnt" });
  g.append(hit, path, count);
  const pts = edge.points;
  const last = pts[pts.length - 1];
  const prev = pts[pts.length - 2] ?? last;
  const length = Math.hypot(last.x - prev.x, last.y - prev.y) || 1;
  const dx = (last.x - prev.x) / length;
  const dy = (last.y - prev.y) / length;
  return {
    g,
    countEl: count,
    update(k) {
      const width = Math.min(Math.max(edge.stroke_width, 1.5 / k), 6 / k);
      const dash = Math.max(1, 1.8 / k);
      path.setAttribute("stroke-width", width);
      path.style.strokeDasharray = classes.includes("k-test") ? `${2 * dash} ${3 * dash}` : classes.includes("k-planned") || classes.includes("s-undeclared") ? `${6 * dash} ${4 * dash}` : "";
      hit.setAttribute("stroke-width", (store.mobile ? 28 : 12) / k);
      const show = edge.count > 1 && k >= 0.6;
      count.style.display = show ? "" : "none";
      if (!show) return;
      const size = 11 / k;
      const back = Math.min(length * 0.8, 10 / k + 12);
      count.setAttribute("font-size", size);
      count.setAttribute("x", last.x - dx * back - dy * size * 0.9);
      count.setAttribute("y", last.y - dy * back + dx * size * 0.9 + size * 0.35);
      count.setAttribute("text-anchor", "middle");
      count.textContent = String(edge.count);
    },
  };
}

/** The tooltip body of an arrow: its ends, kind, status, count, members and, close up, sites. */
export async function describeEdge(model, level, edge, street, paint) {
  const members = edgeMembers(model, level, edge);
  const lines = [
    { head: `${edge.from} → ${edge.to}` },
    { dim: `${edge.kind}, ${edge.status}, ${plural(edge.count, "site")}${edge.members > 1 ? `, ${edge.members} merged` : ""}` },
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
