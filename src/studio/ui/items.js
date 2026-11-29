// The boxes of the map: open frames, closed tiles and node cards. Each draw function returns a
// record `{ g, tg, put(x, y), update(k), tip() }`: `g` is the body, drawn under the arrows, and `tg`
// the text over them. `update` lays the text out in screen px for the zoom (see layout.js), so a
// label is never drawn outside its box.

import { nodeDetail, plural, within } from "./geom.js";
import { CELL_BAR, CELL_PAD, cellTitle, ellipsize, footerPlan, frameCaption, healthOf, layoutHeader, layoutInline, miniatures, splitLabel, worse } from "./layout.js";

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

let gauge = null;
const widths = new Map();

/**
 * The width in px of `text` as the map draws it. It is measured on an SVG text element, which
 * resolves the page's font stack exactly as the drawn labels do: a canvas does not resolve every
 * system font keyword and measured narrower than the text rendered, so text ran out of its box.
 */
export function measure(text, size, bold = false) {
  if (!gauge) {
    const probe = svg("svg", { "aria-hidden": "true", style: "position:absolute;width:0;height:0;visibility:hidden;pointer-events:none" });
    gauge = svg("text");
    probe.append(gauge);
    document.body.append(probe);
  }
  const key = `${bold ? 6 : 4}|${size}|${text}`;
  let width = widths.get(key);
  if (width === undefined) {
    gauge.style.fontWeight = bold ? "600" : "400";
    gauge.setAttribute("font-size", size);
    gauge.textContent = text;
    width = gauge.getComputedTextLength();
    if (widths.size > 4000) widths.clear();
    widths.set(key, width);
  }
  return width;
}

const px = (n) => Math.round(n * 100) / 100;
const place = (g, x, y) => (g.style.transform = `translate(${px(x)}px, ${px(y)}px)`);

function text(cls) {
  return svg("text", { class: cls, style: "display:none" });
}

/** Sets a text from a layout `spec` (screen px), at world scale `k`, or hides it. */
function put(node, spec, k, anchor = "start") {
  if (!spec) return void (node.style.display = "none");
  node.textContent = spec.text;
  // why: sized in screen px and scaled into the world, the system font picks the optical size it was
  // measured at; sized in world units its advances differ and the text outgrows its box.
  node.setAttribute("transform", `scale(${Math.round(100000 / k) / 100000})`);
  node.setAttribute("font-size", spec.size);
  node.setAttribute("x", px(spec.x));
  node.setAttribute("y", px(spec.baseline));
  node.setAttribute("text-anchor", anchor);
  node.style.display = "";
}

const meterTone = (m) => {
  const ratio = m.actual / Math.max(1, m.limit);
  return ratio > 1 ? "bad" : ratio >= 0.85 ? "warn" : "";
};

/** The shared frame of an item: body and text groups at their place, with the body rect. */
function frame(item, kind, from) {
  const g = svg("g", { class: `item ${kind}`, "data-id": item.id, "data-kind": kind });
  const tg = svg("g", { class: `item-top ${kind}`, "data-id": item.id });
  const rect = svg("rect", { class: `box ${kind}-box`, width: item.w, height: item.h });
  g.append(rect);
  // why: whatever a layout gets wrong, text is never drawn outside its own box.
  const clip = svg("clipPath", { id: `clip-${(uid += 1)}` }, svg("rect", { width: item.w, height: item.h }));
  tg.setAttribute("clip-path", `url(#${clip.id})`);
  tg.append(clip);
  const rec = {
    g,
    tg,
    rect,
    tipLines: null,
    label: { text: item.id, needs: false },
    put(x, y) {
      place(g, x, y);
      place(tg, x, y);
    },
    tip: () => rec.tipLines,
  };
  rec.put(from?.x ?? item.x, from?.y ?? item.y);
  if (from) requestAnimationFrame(() => requestAnimationFrame(() => rec.put(item.x, item.y)));
  return rec;
}

/** A 3 px bar on the left edge, in the tone of the item, clipped to its rounded corners. */
function healthBar(rec, item) {
  const id = `clip-${(uid += 1)}`;
  const clip = svg("rect", { width: item.w, height: item.h });
  const bar = svg("rect", { class: "health", width: 0, height: item.h, "clip-path": `url(#${id})`, style: "display:none" });
  rec.g.append(svg("clipPath", { id }, clip), bar);
  return (k, tone, radius) => {
    clip.setAttribute("rx", px(radius / k));
    bar.style.display = tone === "ok" ? "none" : "";
    bar.setAttribute("width", px(3 / k));
    bar.setAttribute("class", `health ${tone}`);
  };
}

/** The pill with a finding count at the top-right; returns its width in px, or 0 when hidden. */
function findingBadge(item, host) {
  const box = svg("rect", { class: "find-box" });
  const label = svg("text", { class: "find-text", "text-anchor": "middle" });
  const g = svg("g", { class: "find-g", style: "display:none" }, box, label);
  host.append(g);
  return (k, count, w, h, inset) => {
    const show = count > 0 && w >= 72 && h >= 32;
    g.style.display = show ? "" : "none";
    if (!show) return 0;
    const word = count > 99 ? "99+" : String(count);
    const width = 14 + word.length * 6.5;
    box.setAttribute("x", px((w - inset - width) / k));
    box.setAttribute("y", px(inset / k));
    box.setAttribute("width", px(width / k));
    box.setAttribute("height", px(16 / k));
    box.setAttribute("rx", px(8 / k));
    label.textContent = word;
    label.setAttribute("font-size", px(11 / k));
    label.setAttribute("x", px((w - inset - width / 2) / k));
    label.setAttribute("y", px((inset + 11.8) / k));
    return width + 8;
  };
}

const padOf = (w) => (w >= 200 ? 12 : w >= 100 ? 8 : 4);

/** Fills the title and description texts from a header layout. */
function paintHeader(nodes, lay, k) {
  put(nodes.title, lay.title && { ...lay.title }, k);
  nodes.lines.forEach((t, i) => put(t, lay.lines[i] && { ...lay.lines[i], size: lay.descSize }, k));
}

/** An open boundary: a frame with its title and purpose in the top band. */
export function drawFrame(c, ctx, from) {
  const rec = frame(c, "frame", from);
  const title = text("ttl");
  const desc = text("sub");
  rec.tg.append(title, desc);
  const { title: name, desc: purpose } = splitLabel(ctx.model.decl.get(c.id)?.label ?? c.lines.join(" "));
  const kids = [...ctx.model.atlas.nodes, ...ctx.model.atlas.containers].filter((n) => n.parent === c.id);
  const band = kids.length ? Math.min(...kids.map((n) => n.y)) - c.y : 30;
  rec.update = (k) => {
    rec.rect.setAttribute("rx", px(Math.min(10, (c.w * k) / 4, (c.h * k) / 4) / k));
    const lay = layoutInline({ title: name || c.id, desc: purpose, w: c.w * k, band: Math.min(band * k, 32), measure });
    put(title, lay.title, k);
    put(desc, lay.desc, k);
    rec.tipLines = lay.tooltip ? [{ head: name }, ...(purpose ? [{ dim: purpose }] : [])] : null;
    rec.label = { text: name || c.id, needs: lay.title === null };
  };
  return rec;
}

/** One miniature cell: a tiny card drawn in screen px at a world position, so its text never scales. */
function cellCard(m) {
  const g = svg("g", { class: "cell-g" });
  const box = svg("rect", { class: "cell", x: 0.5, y: 0.5 });
  const bar = svg("rect", { class: `cell-bar ${m.tone}`, x: 0.5, width: CELL_BAR, rx: 1 });
  const label = text("cell-ttl");
  const clip = svg("clipPath", { id: `clip-${(uid += 1)}` }, svg("rect", {}));
  label.setAttribute("clip-path", `url(#${clip.id})`);
  g.append(clip, box, ...(m.tone === "ok" ? [] : [bar]), label);
  return {
    g,
    set(x, y, w, h, k) {
      g.setAttribute("transform", `translate(${px(x)} ${px(y)}) scale(${1 / k})`);
      const r = Math.min(3, h / 4);
      box.setAttribute("width", px(Math.max(0, w - 1)));
      box.setAttribute("height", px(Math.max(0, h - 1)));
      box.setAttribute("rx", px(r));
      clip.firstChild.setAttribute("width", px(Math.max(0, w - 1)));
      clip.firstChild.setAttribute("height", px(Math.max(0, h - 1)));
      bar.setAttribute("y", px(r + 0.5));
      bar.setAttribute("height", px(Math.max(0, h - 1 - 2 * r)));
      const t = cellTitle({ title: m.title, w, h, measure });
      put(label, t && { text: t.text, size: t.size, x: CELL_BAR + CELL_PAD, baseline: h / 2 + t.size * 0.35 }, 1);
    },
  };
}

/** A nested boundary inside a miniature: an outline with its title as a caption in its top band. */
function cellFrame(title) {
  const g = svg("g", { class: "cell-g" });
  const box = svg("rect", { class: "cell-frame", x: 0.5, y: 0.5 });
  const label = text("cell-cap");
  g.append(box, label);
  return {
    g,
    set(x, y, w, h, band, k) {
      g.setAttribute("transform", `translate(${px(x)} ${px(y)}) scale(${1 / k})`);
      box.setAttribute("width", px(Math.max(0, w - 1)));
      box.setAttribute("height", px(Math.max(0, h - 1)));
      box.setAttribute("rx", px(Math.min(4, h / 4)));
      const cap = frameCaption({ title, w, band, measure });
      put(label, cap && { text: cap.text, size: cap.size, x: 6, baseline: 3 + 10 * 0.8 }, 1);
    },
  };
}

/** A closed boundary: a header strip with its name and purpose over a miniature of what is inside. */
export function drawTile(c, ctx, from) {
  const rec = frame(c, "tile", from);
  const { model } = ctx;
  const { title: name, desc: purpose } = splitLabel(model.decl.get(c.id)?.label ?? c.lines.join(" "));
  const inside = model.atlas.nodes.filter((n) => within(model, n.id, c.id));
  const labelOf = (id, fallback) => splitLabel(model.decl.get(id)?.label ?? fallback).title || id;
  const cells = svg("g", { class: "mini" });
  const minis = miniatures(inside, (n) => labelOf(n.id, n.lines?.join(" ") ?? "")).map((m) => ({ m, card: cellCard(m) }));
  const subs = model.atlas.containers.filter((b) => b.id !== c.id && within(model, b.id, c.id));
  const frames = subs.map((sub) => {
    const inner = [...model.atlas.nodes, ...model.atlas.containers].filter((n) => n.parent === sub.id);
    return { sub, band: inner.length ? Math.min(...inner.map((n) => n.y)) - sub.y : 0, card: cellFrame(labelOf(sub.id, sub.lines?.join(" ") ?? "")) };
  });
  cells.append(...frames.map((f) => f.card.g), ...minis.map((x) => x.card.g));
  rec.g.append(cells);
  const kids = [...model.atlas.nodes, ...model.atlas.containers].filter((n) => n.parent === c.id);
  const header = kids.length ? Math.min(...kids.map((n) => n.y)) - c.y : 0;
  const tone = healthOf({ findings: c.summary.findings, meters: c.summary.worst_meter ? [c.summary.worst_meter] : [] });
  const bar = healthBar(rec, c);
  const strip = svg("path", { class: "strip", style: "display:none" });
  const rule = svg("line", { class: "strip-rule", style: "display:none" });
  const nodes = { title: text("ttl tile-ttl"), lines: [text("sub"), text("sub")] };
  const foot = text("sub mute foot");
  const meter = text(`sub foot-meter ${tone}`);
  rec.tg.append(strip, rule, nodes.title, ...nodes.lines, foot, meter);
  const badge = findingBadge(c, rec.tg);
  const count = plural(c.summary.nodes, "node");
  const worst = c.summary.worst_meter;
  rec.update = (k) => {
    const w = c.w * k;
    const hh = c.h * k;
    const radius = Math.min(10, w / 4, hh / 4);
    rec.rect.setAttribute("rx", px(radius / k));
    bar(k, tone, radius);
    const pad = padOf(w);
    const reserveRight = badge(k, c.summary.findings, w, hh, 8);
    const small = hh < 72;
    const padY = small ? 6 : pad >= 12 ? 10 : pad;
    const lay = layoutHeader({
      title: name || c.id, desc: purpose, w, h: hh, measure, sizes: small ? [13, 12, 11] : [15, 13, 12, 11], pad, padY, reserveRight,
      descLimit: hh * 0.6, maxLines: 2,
    });
    paintHeader(nodes, lay, k);
    const shown = lay.title !== null;
    const sh = shown ? Math.min(hh, lay.bottom + Math.min(padY, 8)) : 0;
    const body = hh - sh;
    strip.style.display = shown ? "" : "none";
    rule.style.display = shown && body >= 12 ? "" : "none";
    // why: the miniature is squeezed into the part below the strip, so no cell is cut by it.
    const gap = 6;
    const squeeze = shown && header > 0 ? Math.max(0.05, (body - gap) / k / Math.max(1, c.h - header)) : 1;
    const lift = shown && header > 0 ? (sh + gap) / k - header * squeeze : 0;
    for (const { sub, band, card } of frames) card.set(sub.x - c.x, lift + (sub.y - c.y) * squeeze, sub.w * k, sub.h * squeeze * k, band * squeeze * k, k);
    for (const { m, card } of minis) card.set(m.x - c.x, lift + (m.y - c.y) * squeeze, m.w * k, m.h * squeeze * k, k);
    cells.style.display = body >= 12 || !shown ? "" : "none";
    if (shown) {
      const r = Math.min(radius, sh) / k;
      const W = c.w;
      const H = sh / k;
      strip.setAttribute("d", `M0 ${px(H)} V${px(r)} Q0 0 ${px(r)} 0 H${px(W - r)} Q${W} 0 ${W} ${px(r)} V${px(H)} Z`);
      for (const [attr, value] of Object.entries({ x1: 0, x2: W, y1: px(H), y2: px(H) })) rule.setAttribute(attr, value);
      const room = body;
      const x = pad;
      const base = hh - Math.min(pad, 8) - 3;
      const showCount = room >= 64 && w >= 96;
      put(foot, showCount && { text: count, size: 11, x, baseline: base }, k);
      const stat = worst && tone !== "ok" ? `${worst.meter} ${worst.actual}/${worst.limit}` : "";
      const left = w - 2 * pad - measure(count, 11) - 12;
      const fit = stat ? ellipsize(stat, left, measure, 11) : null;
      put(meter, showCount && fit && fit.chars >= 6 && { text: fit.text, size: 11, x: w - pad, baseline: base }, k, "end");
    } else {
      for (const t of [foot, meter]) t.style.display = "none";
    }
    rec.tipLines = lay.tooltip || !shown ? [{ head: name || c.id }, ...(purpose ? [{ dim: purpose }] : []), { dim: count }] : null;
    rec.label = { text: name || c.id, needs: !shown };
  };
  return rec;
}

const baseName = (path) => path.slice(path.lastIndexOf("/") + 1);

/** A node card: title and purpose on top, meters in the footer and, close up, files, interface and packages. */
export function drawNode(n, ctx, from) {
  const rec = frame(n, "node", from);
  const bar = healthBar(rec, n);
  const { title: name, desc: purpose } = splitLabel(ctx.model.decl.get(n.id)?.label ?? n.lines.join(" "));
  const nodes = { title: text("ttl"), lines: [text("sub"), text("sub")] };
  const foot = svg("g", { class: "foot" });
  const cols = svg("g", { class: "cols" });
  rec.tg.append(nodes.title, ...nodes.lines, cols, foot);
  const badge = findingBadge(n, rec.tg);
  const brief = ctx.model.brief.get(n.id);
  const state = { info: null };
  const detailsOf = () => {
    const files = (state.info?.files ?? []).map(baseName);
    const symbols = [...new Set((state.info?.interface ?? []).map((i) => i.symbol ?? i.name).filter(Boolean))];
    const packages = (brief?.packages ?? state.info?.node?.packages ?? []).map((p) => `${p.name} ${p.count}`);
    return [["files", files, n.files], ["interface", symbols, symbols.length], ["packages", packages, packages.length]];
  };
  rec.wantsInfo = false;
  rec.setInfo = (info) => {
    state.info = info;
  };
  rec.update = (k) => {
    const w = n.w * k;
    const hh = n.h * k;
    const radius = Math.min(6, w / 4, hh / 4);
    const meters = ctx.flags.meters ? n.meters : [];
    const tone = worse(healthOf({ findings: n.findings, meters }), "ok");
    rec.rect.setAttribute("rx", px(radius / k));
    bar(k, tone, radius);
    const pad = padOf(w);
    const street = nodeDetail(w) === "street" && hh >= 110;
    rec.wantsInfo = street;
    const plan = footerPlan(w, hh, meters);
    const reserveRight = badge(k, n.findings, w, hh, 8);
    const lay = layoutHeader({ title: name || n.id, desc: purpose, w, h: hh, measure, sizes: [13, 12, 11], pad, padY: pad >= 12 ? 10 : pad, reserve: plan.reserve, reserveRight, maxLines: 2 });
    paintHeader(nodes, lay, k);
    foot.replaceChildren();
    cols.replaceChildren();
    if (plan.mode !== "none" && lay.title) paintMeters(foot, plan, w, hh, pad, k);
    if (street && lay.title) paintColumns(cols, detailsOf(), state.info, { w, hh, pad, top: lay.bottom + 10, bottom: hh - plan.reserve - 8, k });
    rec.tipLines = lay.tooltip || !lay.title ? [{ head: name || n.id }, ...(purpose ? [{ dim: purpose }] : [])] : null;
    rec.label = { text: name || n.id, needs: !lay.title };
  };
  return rec;
}

/** The meter bars of a card footer; captioned bars when there is room for the words. */
function paintMeters(foot, plan, w, hh, pad, k) {
  const gap = 8;
  const slot = (w - 2 * pad - gap * (plan.meters.length - 1)) / plan.meters.length;
  plan.meters.forEach((m, i) => {
    const x = pad + i * (slot + gap);
    const share = Math.min(1, m.actual / Math.max(1, m.limit));
    const tone = meterTone(m);
    const y = hh - 11;
    foot.append(
      svg("rect", { class: "track", x: px(x / k), y: px(y / k), width: px(slot / k), height: px(3 / k), rx: px(1.5 / k) }),
      svg("rect", { class: `bar ${tone}`, x: px(x / k), y: px(y / k), width: px((slot * share) / k), height: px(3 / k), rx: px(1.5 / k) }),
    );
    if (plan.mode !== "captions") return;
    const caption = text(`sub foot-meter ${tone}`);
    const cut = ellipsize(`${m.name} ${m.actual}/${m.limit}`, slot, measure, 11);
    if (cut.chars >= 6) put(caption, { text: cut.text, size: 11, x, baseline: hh - 17 }, k);
    foot.append(caption);
  });
}

/** Files, interface and packages in columns, as many rows as the card has height for. */
function paintColumns(host, columns, info, { w, pad, top, bottom, k }) {
  const step = 15;
  const rows = Math.floor((bottom - top) / step) - 1;
  if (rows < 1) return;
  const gap = 12;
  const width = (w - 2 * pad - 2 * gap) / 3;
  columns.forEach(([name, items, total], c) => {
    const x = pad + c * (width + gap);
    const head = text("sub mute col-head");
    put(head, { text: `${name} ${total}`, size: 11, x, baseline: top + 11 }, k);
    host.append(head);
    const shown = items.length > rows ? rows - 1 : items.length;
    items.slice(0, Math.max(0, shown)).forEach((item, i) => {
      const t = text("sub");
      put(t, { text: ellipsize(item, width, measure, 11).text, size: 11, x, baseline: top + 11 + step * (i + 1) }, k);
      host.append(t);
    });
    const extra = items.length > shown;
    if (extra || (!items.length && !info && c < 2)) {
      const more = text("sub mute");
      put(more, { text: extra ? `+${items.length - Math.max(0, shown)} more` : "loading…", size: 11, x, baseline: top + 11 + step * (Math.max(0, shown) + 1) }, k);
      host.append(more);
    }
  });
}
