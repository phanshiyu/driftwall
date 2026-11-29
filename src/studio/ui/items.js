// The boxes of the map: open frames, closed tiles and node cards. Each draw function returns
// `{ g, update(k) }`; `update` re-sizes the text for the zoom so labels stay readable.

import { fitName, labelFit, nodeDetail, shortName } from "./geom.js";

const NS = "http://www.w3.org/2000/svg";
let uid = 0;

/** Makes an SVG element with attributes and children. */
export function svg(tag, attrs = {}, ...children) {
  const node = document.createElementNS(NS, tag);
  for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, value);
  node.append(...children);
  return node;
}

/** Makes an HTML element: `props` are set as properties, or as attributes when there is none. */
export function h(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name === "style" || !(name in node)) node.setAttribute(name, value);
    else node[name] = value;
  }
  node.append(...children.filter((child) => child !== "" && child != null));
  return node;
}

const px = (n) => Math.round(n * 100) / 100;
const place = (g, x, y) => (g.style.transform = `translate(${px(x)}px, ${px(y)}px)`);

function text(cls, content = "") {
  const t = svg("text", { class: cls });
  t.textContent = content;
  return t;
}

function setText(t, content, size, x, y, anchor = "middle") {
  t.textContent = content;
  t.setAttribute("font-size", px(size));
  t.setAttribute("x", px(x));
  t.setAttribute("y", px(y));
  t.setAttribute("text-anchor", anchor);
  t.style.display = "";
}

const hide = (...nodes) => nodes.forEach((n) => (n.style.display = "none"));

function meterClass(meter) {
  const ratio = meter.actual / Math.max(1, meter.limit);
  return ratio > 1 ? "red" : ratio >= 0.85 ? "amber" : "";
}

/** The shared frame of an item: a group at its place with its rect. */
function box(item, kind, rectClass, radius, from) {
  const g = svg("g", { class: `item ${kind}`, "data-id": item.id, "data-kind": kind });
  const rect = svg("rect", { class: rectClass, width: item.w, height: item.h, rx: radius });
  g.append(rect);
  place(g, from?.x ?? item.x, from?.y ?? item.y);
  if (from) requestAnimationFrame(() => requestAnimationFrame(() => place(g, item.x, item.y)));
  return { g, rect };
}

/** An open boundary: a frame with its title in the top band. */
export function drawFrame(c, from) {
  const { g } = box(c, "frame", "cont-box", 8, from);
  const title = text("ttl");
  g.append(title);
  const label = c.lines.join(" ");
  return {
    g,
    update(k) {
      const fit = fitName({ names: [label, shortName(label), c.id], width: c.w - 16, height: 26, k, ideal: 14, maxWorld: 44 });
      title.classList.toggle("outside", fit.outside);
      setText(title, fit.text, fit.size, 12, fit.outside ? -fit.size * 0.3 : 6 + fit.size * 0.85, "start");
    },
  };
}

/** A closed boundary: one tile with its title and what is inside. */
export function drawTile(c, from) {
  const { g } = box(c, "tile", "tile-box", 10, from);
  const title = text("ttl tile-ttl");
  const sub = text("sub");
  const worst = text("sub mute");
  const track = svg("rect", { class: "track", rx: 1 });
  const bar = svg("rect", { class: "bar", rx: 1 });
  const badge = svg("g", { class: "badge-g" }, svg("rect", { class: "badge-box", rx: 7 }), text("badge"));
  g.append(title, sub, worst, track, bar, badge);
  const s = c.summary;
  const label = c.lines.join(" ");
  const counts = `${s.nodes} node${s.nodes === 1 ? "" : "s"}${s.findings ? ` · ${s.findings} finding${s.findings === 1 ? "" : "s"}` : ""}`;
  const meter = s.worst_meter;
  const meterText = meter ? `${meter.meter} ${meter.actual}/${meter.limit} · ${meter.node}` : "";
  return {
    g,
    update(k) {
      hide(title, sub, worst, track, bar, badge);
      const t = fitName({ names: [label, shortName(label), c.id], width: c.w - 20, height: c.h * 0.7, k, ideal: 17, maxWorld: c.h * 0.55 });
      title.classList.toggle("outside", t.outside);
      if (t.outside) return setText(title, t.text, t.size, c.w / 2, -t.size * 0.3);
      const a = labelFit({ text: counts, width: c.w - 20, k, ideal: 12, maxWorld: t.size * 0.8 });
      const b = labelFit({ text: meterText, width: c.w - 20, k, ideal: 11, maxWorld: t.size * 0.7 });
      // why: the block of lines must fit the tile, so the meter line goes first, then the counts.
      const heights = [t.size * 1.25, a.visible ? a.size * 1.5 : 0, meter && b.visible ? b.size * 2.4 : 0];
      if (heights.reduce((x, r) => x + r, 0) > c.h * 0.92) heights[2] = 0;
      if (heights.reduce((x, r) => x + r, 0) > c.h * 0.92) heights[1] = 0;
      const rows = heights;
      let y = (c.h - rows.reduce((x, r) => x + r, 0)) / 2;
      setText(title, t.text, t.size, c.w / 2, (y += t.size));
      y += t.size * 0.25;
      if (rows[1]) setText(sub, counts, a.size, c.w / 2, (y += a.size * 1.35));
      if (rows[2]) {
        setText(worst, meterText, b.size, c.w / 2, (y += b.size * 1.5));
        const width = Math.min(c.w * 0.6, 160 / k);
        const height = Math.max(2, 3 / k);
        const at = { x: (c.w - width) / 2, y: y + b.size * 0.45, height };
        track.setAttribute("x", px(at.x));
        track.setAttribute("y", px(at.y));
        track.setAttribute("width", px(width));
        track.setAttribute("height", px(height));
        bar.setAttribute("x", px(at.x));
        bar.setAttribute("y", px(at.y));
        bar.setAttribute("width", px(Math.min(1, meter.ratio) * width));
        bar.setAttribute("height", px(height));
        bar.setAttribute("class", `bar ${meterClass(meter)}`);
        for (const n of [track, bar]) n.style.display = "";
      }
      if (s.findings) {
        const size = Math.min(14 / k, 30);
        const word = String(s.findings);
        const w = size * (0.9 + 0.55 * word.length);
        badge.style.display = "";
        const [r, tx] = badge.children;
        r.setAttribute("x", px(c.w - w - 8));
        r.setAttribute("y", 8);
        r.setAttribute("width", px(w));
        r.setAttribute("height", px(size * 1.2));
        r.setAttribute("rx", px(size * 0.6));
        setText(tx, word, size * 0.8, c.w - w / 2 - 8, 8 + size * 0.9);
      }
    },
  };
}

function trim(word, chars) {
  return word.length > chars ? `${word.slice(0, Math.max(1, chars - 1))}…` : word;
}

const baseName = (path) => path.slice(path.lastIndexOf("/") + 1);

/** A node card: its label, meters and, close up, its files, interface and packages. */
export function drawNode(n, ctx, from) {
  const { g } = box(n, "node", "node-box", 6, from);
  const clip = `clip-${(uid += 1)}`;
  g.append(svg("clipPath", { id: clip }, svg("rect", { width: n.w, height: n.h, rx: 6 })));
  const label = svg("g", { class: "lbls" });
  const meters = svg("g", { class: "meters" });
  const street = svg("g", { class: "street", "clip-path": `url(#${clip})` });
  const badge = svg("g", { class: "badge-g" }, svg("rect", { class: "badge-box" }), text("badge"));
  g.append(label, meters, street, badge);
  const brief = ctx.model.brief.get(n.id);
  const state = { info: null };
  const barsTop = 8 + 17 * n.lines.length + 3;
  const detailsOf = () => {
    const files = (state.info?.files ?? []).map(baseName);
    const symbols = [...new Set((state.info?.interface ?? []).map((i) => i.symbol ?? i.name).filter(Boolean))];
    const packages = (brief?.packages ?? state.info?.node?.packages ?? []).map((p) => `${p.name} ${p.count}`);
    return [
      ["files", files, n.files],
      ["interface", symbols, symbols.length],
      ["packages", packages, packages.length],
    ];
  };
  const api = {
    g,
    wantsInfo: false,
    setInfo(info) {
      state.info = info;
    },
    update(k) {
      const mode = nodeDetail(n.w * k);
      label.replaceChildren();
      meters.replaceChildren();
      street.replaceChildren();
      api.wantsInfo = mode === "street";
      const bar = ctx.flags.meters ? n.meters : [];
      if (mode === "street") return drawStreet(k);
      // label: the wrapped lines in their slots, or the id alone when those would be too small
      const widest = Math.max(...n.lines.map((l) => l.length));
      const multi = labelFit({ text: "x".repeat(widest), width: n.w - 8, height: 17, k, ideal: 14, maxWorld: 13, min: 11 });
      if (multi.visible) {
        n.lines.forEach((line, i) => {
          const t = text("lbl");
          setText(t, line, multi.size, n.w / 2, 8 + 17 * i + 8.5 + multi.size * 0.35);
          label.append(t);
        });
      } else {
        const full = n.lines.join(" ");
        const one = fitName({ names: [full, shortName(full), n.id], width: n.w, height: n.h * 0.7, k, ideal: 14, maxWorld: 34 });
        const t = text(`lbl id${one.outside ? " outside" : ""}`);
        setText(t, one.text, one.size, n.w / 2, one.outside ? -one.size * 0.3 : n.h * 0.42 + one.size * 0.35);
        label.append(t);
      }
      if (mode === "plain" && k >= 0.8) bar.forEach((m, i) => meters.append(...meterBar(m, i, n, barsTop + i * 9, false)));
      else if (mode === "plain") {
        // why: far out, one bar for the meter closest to its limit, and only when it is a warning.
        const worst = [...bar].sort((a, b) => b.actual / Math.max(1, b.limit) - a.actual / Math.max(1, a.limit))[0];
        if (worst && meterClass(worst)) meters.append(...meterBar(worst, 0, n, n.h - 9, false));
      }
      else if (mode === "meters") bar.forEach((m, i) => meters.append(...meterBar(m, i, n, barsTop + i * 9, true)));
      drawBadge(k);
    },
  };
  function drawBadge(k) {
    badge.style.display = n.findings ? "" : "none";
    if (!n.findings) return;
    const size = Math.min(12, Math.max(9, 11 / k));
    const [r, t] = badge.children;
    const word = String(n.findings);
    const w = size * (0.9 + 0.55 * word.length);
    r.setAttribute("x", px(n.w - w - 4));
    r.setAttribute("y", -size * 0.5);
    r.setAttribute("width", px(w));
    r.setAttribute("height", px(size * 1.2));
    r.setAttribute("rx", px(size * 0.6));
    setText(t, word, size * 0.8, n.w - w / 2 - 4, size * 0.4);
  }
  function drawStreet(k) {
    const f1 = 15 / k;
    const f2 = 10.5 / k;
    const head = text("lbl street-ttl");
    setText(head, n.lines.join(" "), f1, 8, 4 + f1, "start");
    street.append(head);
    let y = 4 + f1 * 1.5;
    if (ctx.flags.meters && n.meters.length) {
      const line = text("sub");
      line.setAttribute("font-size", px(f2));
      line.setAttribute("x", 8);
      line.setAttribute("y", px((y += f2)));
      n.meters.forEach((m, i) => {
        const span = svg("tspan", { class: meterClass(m) ? `m-${meterClass(m)}` : "" });
        span.textContent = `${i ? "  ·  " : ""}${m.name} ${m.actual}/${m.limit}`;
        line.append(span);
      });
      street.append(line);
      y += f2 * 0.8;
    }
    const cols = detailsOf();
    const width = (n.w - 16) / 3;
    const step = f2 * 1.3;
    const rows = Math.max(1, Math.floor((n.h - y - 2) / step) - 1);
    const chars = Math.max(4, Math.floor((width - 4) / (f2 * 0.56)));
    cols.forEach(([name, items, total], c) => {
      const x = 8 + c * width;
      const h = text("sub mute street-col");
      setText(h, `${name} ${total}`, f2, x, y + step, "start");
      street.append(h);
      const shown = items.length > rows ? rows - 1 : items.length;
      items.slice(0, Math.max(0, shown)).forEach((item, i) => {
        const t = text("sub");
        setText(t, trim(item, chars), f2, x, y + step * (i + 2), "start");
        street.append(t);
      });
      if (items.length > shown) {
        const more = text("sub mute");
        setText(more, `+${items.length - Math.max(0, shown)} more`, f2, x, y + step * (Math.max(0, shown) + 2), "start");
        street.append(more);
      } else if (!items.length && !state.info && c < 2) {
        const wait = text("sub mute");
        setText(wait, "loading…", f2, x, y + step * 2, "start");
        street.append(wait);
      }
    });
    drawBadge(k);
  }
  return api;
}

/** A meter as svg.rs draws it: a track and a bar; with `named`, its name and value as well. */
function meterBar(m, index, n, y, named) {
  const x = 12;
  const width = n.w - 24;
  const share = Math.min(1, m.actual / Math.max(1, m.limit));
  const cls = meterClass(m);
  const parts = [];
  if (named) {
    const name = text("sub mute");
    setText(name, m.name, 5, x, y + 4.6, "start");
    const value = text(`sub ${cls ? `m-${cls}` : ""}`);
    setText(value, `${m.actual} / ${m.limit}`, 5, x + width, y + 4.6, "end");
    parts.push(name, value);
    y += 5.4;
  }
  const height = named ? 2.4 : 4;
  parts.push(
    svg("rect", { class: "track", x, y, width, height, rx: height / 2 }),
    svg("rect", { class: `bar ${cls}`, x, y, width: px(width * share), height, rx: height / 2 }),
  );
  return parts;
}
