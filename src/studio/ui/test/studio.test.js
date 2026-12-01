import test from "node:test";
import assert from "node:assert/strict";
import {
  buildModel, chooseLevel, deriveId, fitName, fitRect, fitTransform, labelFit, levelFor, locateViolation, median, nodeDetail,
  pinchView, plural, representative, searchItems, settleSheet, SHEET_PEEK, sheetSnaps, shortName, visibleWorld, zoomAbout,
} from "../geom.js";
import { composeBudget, composeList, describeOps, directiveOp, directiveValue, parseBudget, parseList } from "../directive.js";
import { History } from "../history.js";
import { classify, describeChange } from "../review.js";
import { parseSel, selKey } from "../api.js";

const containers = [
  { id: "a", depth: 1, w: 1000 }, { id: "b", depth: 1, w: 600 }, { id: "c", depth: 1, w: 800 },
  { id: "a1", depth: 2, w: 400 }, { id: "a2", depth: 2, w: 300 }, { id: "b1", depth: 2, w: 350 },
  { id: "a11", depth: 3, w: 100 },
];

test("median of odd and even lists", () => {
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 2, 3]), 2.5);
  assert.equal(median([]), 0);
});

test("the level is the deepest whose containers are wide enough, and levels open in order", () => {
  assert.equal(chooseLevel(containers, 0.2, 3), 0); // depth 1 median 800 * 0.2 = 160
  assert.equal(chooseLevel(containers, 0.5, 3), 1); // 400 at depth 1, depth 2 median 350 * 0.5 = 175
  assert.equal(chooseLevel(containers, 1.2, 3), 2); // depth 2 median 350 * 1.2 = 420, depth 3 120
  assert.equal(chooseLevel(containers, 4, 3), 3);
  // a deeper level never opens before a shallower one
  const nested = [{ depth: 1, w: 100 }, { depth: 2, w: 900 }];
  assert.equal(chooseLevel(nested, 1, 2), 0);
});

test("hysteresis keeps the level near the threshold", () => {
  const one = [{ depth: 1, w: 100 }];
  const limit = 300 / 100;
  assert.equal(chooseLevel(one, limit * 1.05, 1, 0), 0, "opening needs 15 % more");
  assert.equal(chooseLevel(one, limit * 1.2, 1, 0), 1);
  assert.equal(chooseLevel(one, limit * 0.9, 1, 1), 1, "staying open needs 15 % less");
  assert.equal(chooseLevel(one, limit * 0.8, 1, 1), 0);
});

test("labels under 9 px are hidden, others are sized for the screen and shrunk to fit", () => {
  const big = labelFit({ text: "Engine", width: 400, k: 0.5, ideal: 14 });
  assert.equal(big.visible, true);
  assert.equal(big.size * 0.5, 14);
  const narrow = labelFit({ text: "a very long title indeed", width: 80, k: 1, ideal: 14 });
  assert.ok(narrow.size < 14 && !narrow.visible, "too narrow to read");
  const capped = labelFit({ text: "Engine", width: 400, k: 0.2, ideal: 14, maxWorld: 20 });
  assert.equal(capped.size, 20);
  assert.equal(capped.visible, false, "20 world px at 0.2 is 4 px");
  const edge = labelFit({ text: "x", width: 400, k: 1, ideal: 9 });
  assert.equal(edge.visible, true);
});

test("node detail follows the card width on screen", () => {
  assert.equal(nodeDetail(100), "plain");
  assert.equal(nodeDetail(359), "plain");
  assert.equal(nodeDetail(360), "meters");
  assert.equal(nodeDetail(519), "meters");
  assert.equal(nodeDetail(520), "street");
});

test("fit centres the drawing and never magnifies it", () => {
  const view = fitTransform({ w: 1000, h: 500 }, { w: 800, h: 600 }, 32);
  assert.ok(Math.abs(view.k - 0.736) < 1e-9);
  assert.ok(Math.abs(view.x - (800 - 1000 * view.k) / 2) < 1e-9);
  assert.ok(Math.abs(view.y - (600 - 500 * view.k) / 2) < 1e-9);
  assert.equal(fitTransform({ w: 10, h: 10 }, { w: 800, h: 600 }).k, 1);
  const rect = fitRect({ x: 100, y: 100, w: 200, h: 100 }, { w: 800, h: 600 }, 0, 10);
  assert.equal(rect.k, 4);
  assert.equal(rect.x + 200 * rect.k, 400, "the centre of the rect lands on the centre of the box");
  assert.equal(rect.y + 150 * rect.k, 300);
});

test("zooming keeps the point under the pointer still, and stays in range", () => {
  const view = { x: 40, y: 20, k: 1 };
  const next = zoomAbout(view, 2, 300, 200);
  assert.equal((300 - next.x) / next.k, (300 - view.x) / view.k);
  assert.equal((200 - next.y) / next.k, (200 - view.y) / view.k);
  assert.equal(zoomAbout(view, 1e9, 0, 0).k, 24);
  assert.ok(zoomAbout(view, 1e-9, 0, 0).k > 0);
  assert.deepEqual(visibleWorld({ x: -100, y: -50, k: 2 }, { w: 400, h: 200 }), { x: 50, y: 25, w: 200, h: 100 });
});

test("search ranks an exact id, then a prefix, then a substring, then a label", () => {
  const items = [
    { id: "contract-db", label: "stores", type: "node" },
    { id: "contract", label: "what the contract says", type: "node" },
    { id: "shared", label: "contracts live here", type: "container" },
    { id: "uses-contract", type: "node" },
    { id: "other", label: "nope", type: "node" },
  ];
  assert.deepEqual(searchItems(items, "contract").map((i) => i.id), ["contract", "contract-db", "uses-contract", "shared"]);
  assert.deepEqual(searchItems(items, "  CONTRACT ").map((i) => i.id)[0], "contract");
  assert.deepEqual(searchItems(items, ""), []);
  assert.deepEqual(searchItems(items, "zzz"), []);
  assert.equal(searchItems(items, "c", 2).length, 2);
});

const state = {
  contract_path: "architecture.mmd",
  outline: {
    boundaries: [{ id: "top", label: "Top", parent: null, line: 3, end_line: 9 }, { id: "mid", label: "Mid", parent: "top", line: 4, end_line: 8 }],
    nodes: [{ id: "n1", label: "n1", parent: "mid", line: 5 }, { id: "n0", label: null, parent: null, line: 10 }],
    edges: [{ from: "n0", to: "n1", kind: "implemented", label: null, line: 12 }],
    directives: [],
  },
  brief: { nodes: [{ id: "n1", dirs: ["src/n1/", "src/lib.rs"] }, { id: "n0", dirs: ["src/"] }] },
  atlas: {
    levels: [{}, {}, {}],
    containers: [
      { id: "top", depth: 1, parent: null, x: 0, y: 0, w: 500, h: 300 },
      { id: "mid", depth: 2, parent: "top", x: 10, y: 30, w: 400, h: 200 },
    ],
    nodes: [
      { id: "n1", depth: 3, parent: "mid", x: 20, y: 60, w: 100, h: 50 },
      { id: "n0", depth: 1, parent: null, x: 600, y: 0, w: 100, h: 50 },
    ],
  },
};

test("an element is represented by itself or by the tile that holds it", () => {
  const model = buildModel(state);
  assert.equal(representative(model, "n1", 0), "top");
  assert.equal(representative(model, "n1", 1), "mid");
  assert.equal(representative(model, "n1", 2), "n1");
  assert.equal(representative(model, "n0", 0), "n0");
  assert.equal(representative(model, "nowhere", 0), null);
  assert.equal(levelFor(model, "n1"), 2);
  assert.equal(levelFor(model, "top"), 0);
});

test("a finding is located by its edge key, its file, its line or the id in its message", () => {
  const model = buildModel(state);
  const find = (v) => locateViolation(model, state, v);
  assert.deepEqual(find({ key: "undeclared-edge n0 --> n1", at: { file: "x", line: 1 } }), { kind: "edge", from: "n0", to: "n1" });
  assert.deepEqual(find({ at: { file: "src/n1/a.rs", line: 3 } }), { kind: "node", id: "n1" });
  assert.deepEqual(find({ at: { file: "src/other.rs", line: 3 } }), { kind: "node", id: "n0" }, "the longest directory wins");
  assert.deepEqual(find({ at: { file: "architecture.mmd", line: 4 } }), { kind: "container", id: "mid" });
  assert.deepEqual(find({ message: "`n1` is too big" }), { kind: "node", id: "n1" });
  assert.equal(find({ message: "nothing" }), null);
});

test("a budget value parses to meters and composes back in the canonical order", () => {
  const value = "fan-out 2, files 10, lines 1600, interface 6";
  assert.deepEqual(parseBudget(value), { "fan-out": 2, files: 10, lines: 1600, interface: 6 });
  assert.equal(composeBudget(parseBudget(value)), value);
  assert.equal(composeBudget({ lines: 700, interface: 3 }), "lines 700, interface 3");
  assert.equal(composeBudget({ interface: 3, "fan-out": 1 }), "fan-out 1, interface 3");
  assert.equal(composeBudget({}), "");
});

test("a budget ignores what is not a meter and keeps zero", () => {
  assert.deepEqual(parseBudget("lines 5, bogus 3, files x, files 2 3, interface 0"), { lines: 5, interface: 0 });
  assert.equal(composeBudget({ files: 0, lines: -1, interface: 1.5 }), "files 0");
  assert.deepEqual(parseBudget(null), {});
});

test("lists split on commas and compose with one comma and space", () => {
  assert.deepEqual(parseList(" a ,b,, c "), ["a", "b", "c"]);
  assert.equal(composeList(["a", " b ", ""]), "a, b");
  assert.deepEqual(parseList(""), []);
});

test("directive values come from the outline and become set_directive ops", () => {
  const outline = { directives: [{ kind: "budget", subject: "cli", text: "budget cli: fan-out 10, files 15" }, { kind: "packages", subject: "x", text: "packages x:" }] };
  assert.equal(directiveValue(outline, "budget", "cli"), "fan-out 10, files 15");
  assert.equal(directiveValue(outline, "packages", "x"), "");
  assert.equal(directiveValue(outline, "budget", "nope"), null);
  assert.deepEqual(directiveOp("budget", "cli", "files 3"), { op: "set_directive", kind: "budget", subject: "cli", value: "files 3" });
  assert.deepEqual(directiveOp("budget", "cli", ""), { op: "set_directive", kind: "budget", subject: "cli" });
  assert.deepEqual(directiveOp("packages", "cli", ""), { op: "set_directive", kind: "packages", subject: "cli", value: "" });
});

test("undo and redo walk the stack of source texts", () => {
  const history = new History();
  assert.equal(history.undo("x"), null);
  history.record("a");
  history.record("b");
  assert.equal(history.canUndo, true);
  assert.equal(history.undo("c"), "b");
  assert.equal(history.undo("b"), "a");
  assert.equal(history.undo("a"), null);
  assert.equal(history.redo("a"), "b");
  assert.equal(history.redo("b"), "c");
  assert.equal(history.redo("c"), null);
});

test("a new edit ends the redo chain, the same text is not recorded twice, and the stack is capped", () => {
  const history = new History(3);
  history.record("a");
  history.record("a");
  assert.equal(history.undos.length, 1);
  history.undo("b");
  assert.equal(history.canRedo, true);
  history.record("z");
  assert.equal(history.canRedo, false);
  for (const text of ["1", "2", "3", "4"]) history.record(text);
  assert.deepEqual(history.undos, ["2", "3", "4"]);
});

const base = {
  nodes: [{ id: "a", label: "A", parent: "g" }, { id: "b", label: null, parent: null }, { id: "gone", label: null, parent: null }],
  boundaries: [{ id: "g", label: "G", parent: null }],
  edges: [{ from: "a", to: "b", kind: "implemented", label: null }, { from: "b", to: "gone", kind: "planned", label: null }],
  directives: [{ kind: "budget", subject: "b", text: "budget b: files 3" }],
};

test("a proposal is classified into added, changed and removed elements", () => {
  const next = {
    nodes: [{ id: "a", label: "A renamed", parent: "g" }, { id: "b", label: null, parent: null }, { id: "c", label: null, parent: "g" }],
    boundaries: [{ id: "g", label: "G", parent: null }, { id: "h", label: null, parent: null }],
    edges: [{ from: "a", to: "b", kind: "planned", label: null }, { from: "a", to: "c", kind: "implemented", label: null }],
    directives: [{ kind: "budget", subject: "b", text: "budget b: files 4" }],
  };
  const diff = classify(base, next);
  assert.deepEqual([...diff.added].sort(), ["container:h", "edge:a>c", "node:c"]);
  assert.deepEqual([...diff.changed].sort(), ["edge:a>b", "node:a", "node:b"]);
  assert.deepEqual(diff.removed.map((r) => r.key).sort(), ["edge:b>gone", "node:gone"]);
  assert.match(diff.removed.find((r) => r.type === "edge").text, /b to gone/);
});

test("an unchanged proposal changes nothing", () => {
  const diff = classify(base, structuredClone(base));
  assert.equal(diff.added.size + diff.changed.size + diff.removed.length, 0);
});

test("a change of the review is described in a line", () => {
  assert.equal(describeChange({ change: "added_edges", from: "a", to: "b", kind: "implemented" }), "added edges: a to b");
  assert.equal(describeChange({ change: "added_nodes", value: "x" }), "added nodes: x");
  assert.equal(describeChange({ change: "moved", file: "f", from: "a" }), "moved: f a");
});

test("a selection round-trips through the URL hash form", () => {
  for (const sel of [{ kind: "node", id: "cli" }, { kind: "container", id: "engine" }, { kind: "edge", from: "a", to: "b" }]) {
    assert.deepEqual(parseSel(selKey(sel)), sel);
  }
  assert.equal(parseSel("bogus"), null);
  assert.equal(parseSel("edge:a"), null);
  assert.equal(selKey(null), "");
});

test("a name is never hidden: the label, the short label, the id, an ellipsis, then outside the box", () => {
  const names = ["billing: invoices and payments", "billing", "billing-service"];
  assert.deepEqual(fitName({ names, width: 600, height: 80, k: 1 }).text, "billing: invoices and payments");
  const short = fitName({ names, width: 110, height: 80, k: 1 });
  assert.equal(short.text, "billing");
  assert.ok(short.size >= 11 && !short.outside);
  const cut = fitName({ names: ["a-long-identifier"], width: 70, height: 80, k: 1 });
  assert.match(cut.text, /\u2026$/);
  assert.ok(cut.size * 1 >= 11);
  const tiny = fitName({ names: ["identifier"], width: 20, height: 12, k: 0.5 });
  assert.equal(tiny.outside, true);
  assert.equal(tiny.text, "identifier");
  assert.equal(tiny.size * 0.5, 11, "an outside label is 11 px on screen");
  assert.equal(shortName("cli: args, exit codes"), "cli");
  assert.equal(shortName("plain"), "plain");
});

test("an id is derived from a label in kebab-case and made unique", () => {
  const taken = new Set(["billing-service", "billing-service-2"]);
  assert.equal(deriveId("Billing Service", taken), "billing-service-3");
  assert.equal(deriveId("cli: args and exit codes", new Set()), "cli");
  assert.equal(deriveId("Caf\u00e9 \u2014 Orders!", new Set()), "cafe-orders");
  assert.equal(deriveId("42 things", new Set()), "n-42-things");
  assert.equal(deriveId("???", new Set()), "item");
  assert.match(deriveId("a_b c", new Set()), /^[a-z][a-z0-9-]*$/);
});

test("a change is described for the toast after it", () => {
  assert.equal(describeOps([{ op: "add_edge", from: "cli", to: "lint", kind: "implemented" }]), "added arrow cli \u2192 lint");
  assert.equal(describeOps([{ op: "move_node", id: "a" }]), "moved a to the top level");
  assert.equal(describeOps([{ op: "move_node", id: "a", parent: "g" }]), "moved a into g");
  assert.equal(describeOps([{ op: "add_boundary", id: "g" }, { op: "move_node", id: "a", parent: "g" }]), "added boundary g (2 changes)");
  assert.equal(describeOps([{ op: "delete_node", id: "a" }, { op: "delete_node", id: "b" }]), "2 changes");
  assert.equal(describeOps([{ op: "set_source", text: "" }]), "edited the source");
});

test("a pinch keeps the world under the midpoint under the fingers", () => {
  const start = { x: 10, y: 20, k: 1 };
  const a0 = { x: 100, y: 200 };
  const b0 = { x: 200, y: 200 };
  const world = { x: (150 - start.x) / start.k, y: (200 - start.y) / start.k };
  const view = pinchView(start, a0, b0, { x: 80, y: 220 }, { x: 280, y: 220 });
  assert.equal(view.k, 2, "twice the distance is twice the scale");
  assert.ok(Math.abs(world.x * view.k + view.x - 180) < 1e-9, "the same world point is under the new midpoint");
  assert.ok(Math.abs(world.y * view.k + view.y - 220) < 1e-9);
  assert.equal(pinchView(start, a0, b0, a0, b0).k, 1, "fingers that do not move leave the view alone");
  assert.ok(pinchView(start, a0, b0, { x: 150, y: 200 }, { x: 150.0001, y: 200 }).k >= 0.05, "the scale is clamped");
});

test("a tile opens at nearly the width of a phone, not at 300 px", () => {
  const tiles = [{ depth: 1, w: 400 }, { depth: 1, w: 400 }];
  assert.equal(chooseLevel(tiles, 1, 1, 0), 1, "on a desktop 400 px opens it");
  assert.equal(chooseLevel(tiles, 1, 1, 0, 354), 0, "on a 393 px phone it must be bigger");
  assert.equal(chooseLevel(tiles, 1.1, 1, 0, 354), 1);
  assert.equal(chooseLevel(tiles, 0.9, 1, 1, 354), 1, "once open it stays open a little longer");
});

test("a sheet rests at a snap, never above 85 % of the window, or is dismissed", () => {
  const snaps = sheetSnaps(800, 56);
  assert.equal(snaps.peek, SHEET_PEEK);
  assert.ok(snaps.full + 56 <= 800 * 0.85, "the full sheet leaves the canvas visible");
  assert.ok(snaps.peek < snaps.half && snaps.half < snaps.full);
  assert.equal(settleSheet(snaps.peek + 10, 0, snaps), "peek");
  assert.equal(settleSheet(snaps.peek, 1.2, snaps), "half", "a flick up goes to the next snap");
  assert.equal(settleSheet(snaps.full - 20, 0, snaps), "full");
  assert.equal(settleSheet(snaps.peek, -0.8, snaps), null, "a flick down dismisses it");
  assert.equal(settleSheet(40, 0, snaps), null, "pulled well below the peek dismisses it");
});

test("in a short landscape window the full sheet stays below the top row", () => {
  const snaps = sheetSnaps(320, 56, 48);
  assert.ok(snaps.full + 56 + 48 <= 320, "the full sheet does not reach under the top row");
  assert.ok(snaps.peek <= snaps.half && snaps.half <= snaps.full);
});

test("fit uses the whole canvas, minus the bars over it, and moves clear of a floating toolbar", () => {
  const phone = fitTransform({ w: 1000, h: 1000 }, { w: 400, h: 800 }, 12, { top: 48, bottom: 56 });
  assert.ok(phone.y >= 48 + 0 && phone.y + 1000 * phone.k <= 800 - 56 + 1e-9, "the drawing sits between the bars");
  const desktop = fitTransform({ w: 1000, h: 400 }, { w: 1000, h: 800 }, 28, {}, 56);
  assert.ok(desktop.y >= 56 - 1e-9 || desktop.y + 400 * desktop.k >= 800 - 28, "the top clears the toolbar when there is slack");
  assert.ok(desktop.k <= 1);
});

test("counts are pluralised by the count", () => {
  assert.equal(plural(1, "file"), "1 file");
  assert.equal(plural(0, "file"), "0 files");
  assert.equal(plural(2, "boundary", "boundaries"), "2 boundaries");
  assert.equal(plural(1, "boundary", "boundaries"), "1 boundary");
});
