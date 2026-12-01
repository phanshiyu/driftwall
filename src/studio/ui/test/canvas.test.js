import test from "node:test";
import assert from "node:assert/strict";
import {
  arrowState, cellTitle, clipToRect, crossingPlan, curveBetween, edgeLook, edgeWidth, ellipsize, footerPlan, frameCaption, healthOf, layoutHeader,
  layoutInline, miniatures, placeLabels, splitLabel, worse, wrapLines,
} from "../layout.js";
import { chooseLevel, COMFORT_OVER, COMFORT_PX, fitView, flyFrame, openScale, pinchView, wheelFactor, zoomAbout, zoomLimits } from "../geom.js";

// every character is `size / 2` px wide, bold or not
const measure = (text, size) => text.length * size * 0.5;

test("a label splits on its first colon into title and description", () => {
  assert.deepEqual(splitLabel("cli: args: flags and paths"), { title: "cli", desc: "args: flags and paths" });
  assert.deepEqual(splitLabel("plain name"), { title: "plain name", desc: "" });
  assert.deepEqual(splitLabel("a:b"), { title: "a:b", desc: "" });
  assert.deepEqual(splitLabel("  spaced   out:  words  here "), { title: "spaced out", desc: "words here" });
  assert.deepEqual(splitLabel(undefined), { title: "", desc: "" });
});

test("ellipsize keeps the most characters that fit and says how many", () => {
  assert.deepEqual(ellipsize("short", 100, measure, 10), { text: "short", cut: false, chars: 5 });
  const cut = ellipsize("a long title here", 50, measure, 10);
  assert.ok(cut.cut);
  assert.ok(measure(cut.text, 10) <= 50);
  assert.ok(cut.text.endsWith("…"));
  assert.equal(cut.chars, cut.text.length - 1);
  assert.equal(ellipsize("anything", 2, measure, 10).text, "");
});

test("wrapLines breaks on words and ends the last line with an ellipsis", () => {
  assert.deepEqual(wrapLines("one two three four", 60, 3, measure, 10), { lines: ["one two", "three four"], cut: false });
  const cut = wrapLines("one two three four five six seven", 60, 2, measure, 10);
  assert.equal(cut.lines.length, 2);
  assert.ok(cut.cut);
  assert.ok(cut.lines[1].endsWith("…"));
  for (const line of cut.lines) assert.ok(measure(line, 10) <= 60);
  const long = wrapLines("unbreakableidentifier", 40, 2, measure, 10);
  assert.ok(measure(long.lines[0], 10) <= 40);
  assert.ok(long.cut);
});

test("a header takes the largest size that fits and puts the description below it", () => {
  const lay = layoutHeader({ title: "service", desc: "GitLab calls and pipeline logic, no HTML", w: 240, h: 100, measure, sizes: [15, 13, 12, 11] });
  assert.equal(lay.title.size, 15);
  assert.equal(lay.title.text, "service");
  assert.ok(lay.lines.length >= 1 && lay.lines.length <= 2);
  assert.ok(lay.lines[0].baseline > lay.title.baseline);
  assert.equal(lay.title.x, 12);
});

test("a title too wide for its box shrinks, then is cut, then is hidden with a tooltip", () => {
  const shrink = layoutHeader({ title: "controller", w: 74, h: 60, measure, sizes: [15, 13, 12, 11], pad: 8 });
  assert.equal(shrink.title.size, 11);
  assert.equal(shrink.title.text, "controller");
  const cut = layoutHeader({ title: "a-very-long-boundary-name", w: 100, h: 60, measure, sizes: [13, 11], pad: 8 });
  assert.ok(cut.title.text.endsWith("…"));
  assert.ok(cut.tooltip);
  const gone = layoutHeader({ title: "configuration", w: 28, h: 60, measure, sizes: [13, 11], pad: 4 });
  assert.equal(gone.title, null);
  assert.ok(gone.tooltip);
});

test("nothing is ever laid out outside its box", () => {
  for (const w of [20, 48, 90, 160, 320, 700]) {
    for (const h of [10, 18, 30, 52, 96, 200]) {
      const lay = layoutHeader({ title: "pipelines", desc: "what one feature shows of another, in two lines at most", w, h, measure, sizes: [15, 13, 12, 11], pad: 8, padY: 6, reserve: h > 60 ? 16 : 0, reserveRight: 20 });
      const bottom = h - (h > 60 ? 16 : 0);
      if (lay.title) {
        assert.ok(lay.title.x + measure(lay.title.text, lay.title.size) <= w - 8 - 20 + 0.001, `title width at ${w}x${h}`);
        assert.ok(lay.title.baseline <= bottom, `title baseline at ${w}x${h}`);
      }
      for (const line of lay.lines) {
        assert.ok(line.x + measure(line.text, lay.descSize) <= w - 8 + 0.001, `line width at ${w}x${h}`);
        assert.ok(line.baseline <= bottom, `line baseline at ${w}x${h}`);
      }
      assert.ok(lay.bottom <= bottom + 0.001, `bottom at ${w}x${h}`);
      assert.ok(lay.lines.length <= 2);
    }
  }
});

test("the description is limited to two lines and to the room left above the footer", () => {
  const text = "word ".repeat(40).trim();
  const roomy = layoutHeader({ title: "node", desc: text, w: 200, h: 200, measure });
  assert.equal(roomy.lines.length, 2);
  assert.ok(roomy.tooltip);
  const tight = layoutHeader({ title: "node", desc: text, w: 200, h: 60, measure, reserve: 24 });
  assert.ok(tight.lines.length <= 1);
  const none = layoutHeader({ title: "node", desc: "x", w: 200, h: 28, measure });
  assert.equal(none.lines.length, 0);
  assert.ok(none.tooltip);
});

test("an open boundary shows its title and description on one line, in the band", () => {
  const lay = layoutInline({ title: "features", desc: "one folder per screen of the product", w: 600, band: 24, measure });
  assert.equal(lay.title.size, 13);
  assert.ok(lay.desc.x > lay.title.x + measure("features", 13));
  assert.ok(lay.desc.x + measure(lay.desc.text, 13) <= 600 - 12 + 0.001);
  const thin = layoutInline({ title: "features", desc: "x".repeat(40), w: 180, band: 12, measure });
  assert.equal(thin.title, null);
  assert.ok(thin.tooltip);
  const short = layoutInline({ title: "features", desc: "one folder per screen", w: 120, band: 24, measure });
  assert.equal(short.desc, null);
  assert.ok(short.tooltip);
});

test("health is the worst of findings and meters", () => {
  assert.equal(healthOf({}), "ok");
  assert.equal(healthOf({ findings: 2 }), "bad");
  assert.equal(healthOf({ meters: [{ actual: 84, limit: 100 }] }), "ok");
  assert.equal(healthOf({ meters: [{ actual: 85, limit: 100 }] }), "warn");
  assert.equal(healthOf({ meters: [{ actual: 101, limit: 100 }, { actual: 1, limit: 100 }] }), "bad");
  assert.equal(healthOf({ meters: [null] }), "ok");
  assert.equal(worse("ok", "warn"), "warn");
  assert.equal(worse("bad", "warn"), "bad");
});

test("miniatures keep the real rects and colour each by health", () => {
  const cells = miniatures([
    { id: "a", x: 1, y: 2, w: 30, h: 20, findings: 0, meters: [] },
    { id: "b", x: 40, y: 2, w: 30, h: 20, findings: 0, meters: [{ actual: 9, limit: 10 }] },
    { id: "c", x: 80, y: 2, w: 30, h: 20, findings: 3, meters: [] },
  ]);
  assert.deepEqual(cells.map((c) => c.tone), ["ok", "warn", "bad"]);
  assert.deepEqual(cells[1], { id: "b", x: 40, y: 2, w: 30, h: 20, tone: "warn", title: "b" });
});

test("the meter footer is hidden on small cards and grows with the width", () => {
  const meters = [1, 2, 3, 4].map((n) => ({ name: `m${n}`, actual: 1, limit: 10 }));
  assert.equal(footerPlan(100, 80, meters).mode, "none");
  assert.equal(footerPlan(300, 40, meters).mode, "none");
  assert.equal(footerPlan(300, 60, meters).mode, "bars");
  assert.equal(footerPlan(180, 80, []).mode, "none");
  assert.equal(footerPlan(180, 80, meters).mode, "bars");
  const wide = footerPlan(300, 80, meters);
  assert.equal(wide.mode, "captions");
  assert.equal(wide.meters.length, 3);
});

test("a ray from the centre leaves the rect on its border", () => {
  const r = { x: 100, y: 100, w: 200, h: 100 };
  assert.deepEqual(clipToRect(r, { x: 500, y: 150 }), { x: 300, y: 150 });
  assert.deepEqual(clipToRect(r, { x: 200, y: 0 }), { x: 200, y: 100 });
  const corner = clipToRect(r, { x: 400, y: 250 });
  assert.ok(Math.abs(corner.x - 300) < 1e-9 && Math.abs(corner.y - 200) < 1e-9);
  assert.deepEqual(clipToRect(r, { x: 200, y: 150 }), { x: 200, y: 150 });
});

test("a curve runs from the border of one rect to the border of the other", () => {
  const a = { x: 0, y: 0, w: 100, h: 50 };
  const b = { x: 400, y: 200, w: 100, h: 50 };
  const c = curveBetween(a, b, 0.1);
  const onBorder = (p, r) => {
    const inX = p.x >= r.x - 1e-6 && p.x <= r.x + r.w + 1e-6;
    const inY = p.y >= r.y - 1e-6 && p.y <= r.y + r.h + 1e-6;
    const edge = Math.abs(p.x - r.x) < 1e-6 || Math.abs(p.x - r.x - r.w) < 1e-6 || Math.abs(p.y - r.y) < 1e-6 || Math.abs(p.y - r.y - r.h) < 1e-6;
    return inX && inY && edge;
  };
  assert.ok(onBorder(c.p0, a));
  assert.ok(onBorder(c.p1, b));
  assert.match(c.d, /^M [\d.]+ [\d.]+ C /);
  const back = curveBetween(b, a, 0.1);
  assert.ok(back.mid.x !== c.mid.x || back.mid.y !== c.mid.y);
});

test("a curve bows to opposite sides for the two directions of a cycle", () => {
  const a = { x: 0, y: 0, w: 100, h: 50 };
  const b = { x: 300, y: 0, w: 100, h: 50 };
  const out = curveBetween(a, b);
  const back = curveBetween(b, a);
  assert.ok(out.mid.y !== back.mid.y);
  assert.ok(Math.abs(out.mid.y - 25) > 5);
});

test("no curve is drawn between rects that overlap", () => {
  const a = { x: 0, y: 0, w: 100, h: 100 };
  assert.equal(curveBetween(a, { x: 50, y: 50, w: 100, h: 100 }), null);
  assert.equal(curveBetween(a, { x: 20, y: 20, w: 10, h: 10 }), null);
  assert.equal(curveBetween(a, a), null);
});

test("line width is one plus log2 of the count, at most six", () => {
  assert.equal(edgeWidth(1), 1);
  assert.equal(edgeWidth(2), 2);
  assert.equal(edgeWidth(8), 4);
  assert.equal(edgeWidth(1e9), 6);
  assert.equal(edgeWidth(0), 1);
});

test("an arrow looks by its status and kind", () => {
  assert.deepEqual(edgeLook({ kind: "implemented", status: "undeclared" }), { tone: "bad", problem: true });
  assert.equal(edgeLook({ kind: null, status: "denied" }).problem, true);
  assert.equal(edgeLook({ kind: "implemented", status: "declared" }).tone, "unreal");
  assert.equal(edgeLook({ kind: "planned", status: "planned" }).tone, "planned");
  assert.equal(edgeLook({ kind: "test", status: "ok" }).tone, "test");
  assert.equal(edgeLook({ kind: null, status: "open" }).tone, "impl");
  assert.equal(edgeLook({ kind: "implemented", status: "ok" }).problem, false);
});

test("arrows are filtered by mode and focus", () => {
  const ok = { from: "a", to: "b", kind: "implemented", status: "ok", count: 3 };
  const bad = { from: "c", to: "d", kind: "implemented", status: "undeclared", count: 1 };
  const other = { from: "x", to: "y", kind: "implemented", status: "ok", count: 1 };
  const focus = { ids: new Set(["a"]), selected: new Set() };
  // focus mode, nothing selected: only problems
  assert.equal(arrowState(ok, "focus", null).vis, "hidden");
  assert.equal(arrowState(bad, "focus", null).vis, "strong");
  // focus mode, a selected: its arrows leave in `out`, the rest stay hidden but problems stay
  assert.deepEqual(arrowState(ok, "focus", focus), { vis: "strong", dir: "out", problem: false });
  assert.equal(arrowState(other, "focus", focus).vis, "hidden");
  assert.equal(arrowState(bad, "focus", focus).vis, "strong");
  assert.equal(arrowState({ ...ok, from: "z", to: "a" }, "focus", focus).dir, "in");
  assert.equal(arrowState({ ...ok, from: "a", to: "a" }, "focus", focus).dir, "both");
  // all: every arrow, faint; with a focus the unrelated ones step back further
  assert.equal(arrowState(other, "all", null).vis, "faint");
  assert.equal(arrowState(other, "all", focus).vis, "ghost");
  assert.equal(arrowState(ok, "all", focus).vis, "strong");
  assert.equal(arrowState(bad, "all", null).vis, "strong");
  // none: nothing, except an arrow that was chosen on purpose
  assert.equal(arrowState(bad, "none", null).vis, "hidden");
  assert.equal(arrowState(ok, "none", focus).vis, "hidden");
  assert.equal(arrowState(ok, "none", { ids: new Set(), selected: new Set(["a>b"]) }).vis, "strong");
});

test("a miniature cell shows its title whole at 11 px, else 10 px, else cut, else nothing", () => {
  assert.deepEqual(cellTitle({ title: "service", w: 100, h: 20, measure }), { text: "service", size: 11 });
  assert.deepEqual(cellTitle({ title: "controller", w: 66, h: 20, measure }), { text: "controller", size: 10 });
  const cut = cellTitle({ title: "a-very-long-title", w: 70, h: 20, measure });
  assert.equal(cut.size, 10);
  assert.ok(cut.text.endsWith("…") && measure(cut.text, 10) <= 70 - 8 - 4);
  assert.equal(cellTitle({ title: "service", w: 100, h: 12, measure }), null, "too short for a line of text");
  assert.equal(cellTitle({ title: "service", w: 14, h: 20, measure }), null, "too narrow for 3 characters");
});

test("a miniature carries the title it is given and its health", () => {
  const [a] = miniatures([{ id: "x", x: 1, y: 2, w: 3, h: 4, findings: 1 }], (n) => `title ${n.id}`);
  assert.equal(a.title, "title x");
  assert.equal(a.tone, "bad");
  assert.equal(miniatures([{ id: "y", x: 0, y: 0, w: 1, h: 1 }])[0].title, "y");
});

test("a nested boundary captions itself only when its top band has room", () => {
  assert.deepEqual(frameCaption({ title: "alpha", w: 200, band: 16, measure }), { text: "alpha", size: 10 });
  assert.equal(frameCaption({ title: "alpha", w: 200, band: 10, measure }), null);
  assert.equal(frameCaption({ title: "alpha", w: 20, band: 16, measure }), null);
  const cut = frameCaption({ title: "alpha-beta-gamma", w: 60, band: 16, measure });
  assert.ok(measure(cut.text, 10) <= 50);
});

const item = (id, x, y, w, h, extra = {}) => ({ id, title: id, rect: { x, y, w, h }, needs: true, solid: true, ...extra });
const touching = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const bounds = { x: 0, y: 0, w: 400, h: 600 };

test("an outside label goes directly above its item, else below, else beside", () => {
  const above = placeLabels({ items: [item("one", 100, 100, 60, 14)], bounds, measure });
  assert.equal(above.get("one").side, "above");
  assert.ok(above.get("one").y + above.get("one").h <= 100);
  const blocked = placeLabels({ items: [item("one", 100, 100, 60, 14), item("up", 90, 80, 100, 18)], bounds, measure });
  assert.equal(blocked.get("one").side, "below");
  const wedged = placeLabels({ items: [item("one", 100, 100, 60, 14), item("up", 90, 80, 100, 18), item("down", 90, 118, 100, 18)], bounds, measure });
  assert.equal(wedged.get("one").side, "right");
  const none = placeLabels({ items: [item("one", 100, 100, 60, 14), item("up", 90, 80, 100, 18), item("down", 90, 118, 100, 18), item("r", 163, 90, 200, 40), item("l", 0, 90, 97, 40)], bounds, measure });
  assert.equal(none.has("one"), false, "no free spot, no label");
});

test("an item that shows its title gets no label, and a frame never blocks one", () => {
  const out = placeLabels({ items: [item("shown", 100, 100, 60, 14, { needs: false }), item("frame", 0, 0, 400, 600, { needs: false, solid: false }), item("tiny", 200, 300, 20, 10)], bounds, measure });
  assert.deepEqual([...out.keys()], ["tiny"]);
});

test("labels never overlap an item, each other, or leave the bounds; bigger items choose first", () => {
  const items = [];
  for (let i = 0; i < 40; i += 1) items.push(item(`n${String(i).padStart(2, "0")}`, (i * 53) % 340, (i * 37) % 560, 20 + ((i * 7) % 60), 10 + ((i * 5) % 30)));
  const placed = placeLabels({ items, bounds, measure });
  assert.ok(placed.size > 5);
  for (const [id, p] of placed) {
    assert.ok(p.x >= 0 && p.y >= 0 && p.x + p.w <= bounds.w && p.y + p.h <= bounds.h, `${id} inside`);
    for (const o of items) if (o.id !== id) assert.ok(!touching(p, o.rect), `${id} over ${o.id}`);
    for (const [other, q] of placed) if (other !== id) assert.ok(!touching(p, q), `${id} over label ${other}`);
  }
  const big = item("big", 100, 200, 80, 40);
  const small = item("small", 100, 268, 80, 10);
  // the one free slot between them goes to the bigger item
  const both = placeLabels({ items: [small, big, item("wall", 0, 150, 400, 48), item("floor", 0, 290, 400, 300)], bounds, measure });
  assert.equal(both.get("big").side, "below");
  assert.equal(both.get("small").side, "right");
});

test("a long title is cut to fit its pill, and one that cannot keep 3 characters is skipped", () => {
  const out = placeLabels({ items: [item("long", 100, 100, 40, 14, { title: "a-really-long-boundary-name-indeed-yes" })], bounds, measure });
  assert.ok(out.get("long").w <= 150);
  assert.ok(out.get("long").text.endsWith("…"));
  assert.equal(placeLabels({ items: [item("off", 100, 100, 40, 14)], bounds: { x: 0, y: 0, w: 20, h: 20 }, measure }).size, 0);
});

test("fit takes the visible area and leaves the padding on every side", () => {
  const v = fitView({ w: 1000, h: 500 }, { x: 0, y: 64, w: 800, h: 700 }, 24);
  assert.ok(Math.abs(v.k - 0.752) < 1e-9);
  assert.ok(v.x >= 24 - 1e-9 && v.x + 1000 * v.k <= 800 - 24 + 1e-9);
  assert.ok(v.y >= 64 + 24 && v.y + 500 * v.k <= 64 + 700 - 24);
  assert.equal(fitView({ w: 10, h: 10 }, { x: 0, y: 0, w: 800, h: 600 }).k, 1);
});

test("a wheel tick zooms by exp(-dy * 0.0025), at most 25 % per event", () => {
  assert.ok(Math.abs(wheelFactor(-40) - Math.exp(0.1)) < 1e-12);
  assert.equal(wheelFactor(-100), 1.25);
  assert.equal(wheelFactor(100), 0.8);
  assert.equal(wheelFactor(-1e6), 1.25);
  assert.ok(wheelFactor(-100, true) <= 1.25);
  let k = 0.42;
  for (let i = 0; i < 4; i += 1) k *= wheelFactor(-100);
  assert.ok(k < 1.2, "four notches are a calm zoom, not a flight");
});

test("the zoom range is half the fit up to the smallest node filling 70 % of the viewport, at most 800 %", () => {
  const nodes = [{ w: 100 }, { w: 240 }];
  const lim = zoomLimits({ fitK: 0.4, boxW: 1000, nodes, containers: [], maxLevel: 0, openPx: 300 });
  assert.equal(lim.min, 0.2);
  assert.equal(lim.max, 7);
  assert.equal(zoomLimits({ fitK: 0.4, boxW: 1000, nodes: [{ w: 10 }], containers: [], maxLevel: 0, openPx: 300 }).max, 8);
  const deep = zoomLimits({ fitK: 0.1, boxW: 1000, nodes: [{ w: 500 }], containers: [{ depth: 1, w: 100 }, { depth: 1, w: 100 }], maxLevel: 1, openPx: 300 });
  assert.equal(deep.max, 3.6, "the deepest level can always be opened");
  const clamped = zoomAbout({ k: 1, x: 0, y: 0 }, 5, 0, 0, { min: 0.5, max: 2 });
  assert.equal(clamped.k, 2);
  assert.equal(zoomAbout({ k: 1, x: 0, y: 0 }, 0.01, 0, 0, { min: 0.5, max: 2 }).k, 0.5);
});

test("a header never lays text outside its box, at any size", () => {
  for (let w = 20; w <= 600; w += 13) {
    for (let h = 12; h <= 200; h += 11) {
      const lay = layoutHeader({ title: "a-fairly-long-title", desc: "one description that is long enough to wrap onto several lines of text", w, h, measure, sizes: [15, 13, 12, 11], pad: w >= 200 ? 12 : 4, reserve: 0 });
      const texts = [...(lay.title ? [{ ...lay.title, bold: true }] : []), ...lay.lines.map((l) => ({ ...l, size: lay.descSize }))];
      for (const t of texts) {
        assert.ok(t.x + measure(t.text, t.size) <= w + 1e-9, `${w}x${h}: "${t.text}" is wider than its box`);
        assert.ok(t.baseline <= h, `${w}x${h}: "${t.text}" sits below its box`);
      }
    }
  }
});

test("flying to an item frames it at 60 % of the visible area, never deeper than 1.6 times a comfortable card", () => {
  const area = { x: 0, y: 60, w: 1000, h: 600 };
  const node = flyFrame({ rect: { x: 400, y: 300, w: 200, h: 100 }, area, nodeW: 200 });
  assert.equal(node.k, (COMFORT_OVER * COMFORT_PX) / 200, "a node is held at the comfort cap, not the 60 % frame");
  assert.equal(node.x + 500 * node.k, 500, "centred horizontally in the area");
  assert.equal(node.y + 350 * node.k, 360, "centred vertically in the visible area, below the bar");
  const boundary = flyFrame({ rect: { x: 0, y: 0, w: 400, h: 300 }, area, nodeW: 100 });
  assert.equal(boundary.k, Math.min((0.6 * 1000) / 400, (0.6 * 600) / 300), "60 % of the tighter dimension");
  assert.ok(boundary.k * 400 <= 0.6 * 1000 + 1e-9 && boundary.k * 300 <= 0.6 * 600 + 1e-9);
  const small = flyFrame({ rect: { x: 0, y: 0, w: 50, h: 50 }, area, nodeW: 50 });
  assert.equal(small.k, 7.2, "60 % of the height binds before the cap of 8.96");
  assert.equal(flyFrame({ rect: { x: 0, y: 0, w: 50, h: 50 }, area, nodeW: 0 }).k, 7.2, "no cap without a reference node");
});

test("a boundary wider than the area is fitted by width, and a tall one starts at the top", () => {
  const area = { x: 0, y: 50, w: 400, h: 600 };
  const wide = flyFrame({ rect: { x: 100, y: 0, w: 2000, h: 300 }, area, nodeW: 200, pad: 20 });
  assert.equal(wide.k, 360 / 2000);
  assert.equal(wide.x + 100 * wide.k, 20, "the left edge sits one pad in");
  const tall = flyFrame({ rect: { x: 0, y: 500, w: 2000, h: 9000 }, area, nodeW: 200, pad: 20 });
  assert.equal(tall.y + 500 * tall.k, 70, "the top edge sits one pad below the area top");
});

test("the open scale is where chooseLevel reaches the needed level", () => {
  const containers = [{ depth: 1, w: 1000 }, { depth: 1, w: 600 }, { depth: 2, w: 400 }, { depth: 2, w: 300 }, { depth: 3, w: 100 }];
  const k = openScale(containers, 2, 3, 300);
  assert.ok(chooseLevel(containers, k, 3, 0, 300) >= 2);
  assert.ok(chooseLevel(containers, k / 1.05, 3, 0, 300) < 2, "and not much deeper than that");
  assert.ok(openScale(containers, 0, 3, 300) <= 0.05 + 1e-9, "level 0 needs no zoom");
});

test("a focused boundary keeps arrows that cross its border and merges those sharing a counterpart", () => {
  const e = (from, to, extra = {}) => ({ from, to, count: 2, kind: "implemented", status: "implemented", ...extra });
  const edges = [e("a", "b"), e("a", "x"), e("b", "x"), e("c", "x"), e("y", "a"), e("a", "z"), e("b", "c", { status: "undeclared" }), e("q", "r")];
  const plan = crossingPlan(edges, [{ id: "box", ids: new Set(["a", "b", "c"]) }]);
  assert.deepEqual([...plan.hide].sort(), ["a>b", "a>x", "b>x", "c>x"], "inside arrows and the three to x are hidden; the problem inside stays");
  assert.deepEqual(plan.groups, [{ id: "box", other: "x", dir: "out", keys: ["a>x", "b>x", "c>x"], count: 6 }]);
  assert.ok(!plan.hide.has("y>a") && !plan.hide.has("a>z") && !plan.hide.has("q>r"));
  const kept = crossingPlan(edges, [{ id: "box", ids: new Set(["a", "b", "c"]) }], new Set(["a"]));
  assert.ok(!kept.hide.has("a>b") && !kept.hide.has("a>x"), "a node focused on its own keeps its arrows");
  const state = arrowState(e("a", "b"), "focus", { ids: new Set(["a", "b"]), selected: new Set(), hide: plan.hide });
  assert.equal(state.vis, "hidden");
  assert.equal(arrowState(e("b", "c", { status: "undeclared" }), "focus", { ids: new Set(["b", "c"]), selected: new Set(), hide: plan.hide }).vis, "strong");
});

test("a pinch follows the fingers 1:1 inside the zoom range", () => {
  const start = { k: 1, x: 0, y: 0 };
  const a0 = { x: 100, y: 100 };
  const b0 = { x: 200, y: 100 };
  assert.equal(pinchView(start, a0, b0, { x: 50, y: 100 }, { x: 250, y: 100 }, { min: 0.5, max: 8 }).k, 2);
  assert.equal(pinchView(start, a0, b0, { x: 0, y: 100 }, { x: 800, y: 100 }, { min: 0.5, max: 3 }).k, 3);
});

test("ellipsize never cuts inside an emoji sequence or before a combining mark", () => {
  const family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
  const text = `${family}${family}e\u0301e\u0301e\u0301`;
  for (let width = 10; width < 120; width += 1) {
    const cut = ellipsize(text, width, measure, 10).text.replace(/…$/, "");
    assert.ok(!cut.endsWith("\u200d"), `${width}: ${JSON.stringify(cut)}`);
    assert.ok([...new Intl.Segmenter().segment(cut)].map((s) => s.segment).join("") === cut);
    assert.ok(text.startsWith(cut) && [0, family.length, 2 * family.length].concat([...Array(4).keys()].map((i) => 2 * family.length + 2 * i)).includes(cut.length), `${width}: ${JSON.stringify(cut)}`);
  }
});
