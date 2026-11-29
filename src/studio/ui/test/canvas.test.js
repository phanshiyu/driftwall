import test from "node:test";
import assert from "node:assert/strict";
import {
  arrowState, clipToRect, curveBetween, edgeLook, edgeWidth, ellipsize, footerPlan, healthOf, layoutHeader, layoutInline,
  miniatures, splitLabel, worse, wrapLines,
} from "../layout.js";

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
  assert.deepEqual(cells[1], { id: "b", x: 40, y: 2, w: 30, h: 20, tone: "warn" });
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
