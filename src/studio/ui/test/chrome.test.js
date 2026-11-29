import test from "node:test";
import assert from "node:assert/strict";
import { budgetOf, edgeOf, fixesFor, groupIssues, healthSummary, layerChains, subjectOf } from "../fixes.js";
import { contractItems, fuzzy, rankItems } from "../palette.js";
import { impactLine, lintAfter, lintImpact, summarizeReview } from "../review.js";

const outline = {
  nodes: [], boundaries: [], edges: [],
  directives: [
    { kind: "budget", subject: "util", line: 19, text: "budget util: files 2, lines 900" },
    { kind: "packages", subject: "core", line: 20, text: "packages core: alpha, beta" },
  ],
};
const v = (kind, key, extra = {}) => ({ kind, severity: "warning", at: null, message: "", hint: null, key: `${kind} ${key}`, ...extra });

const finding = (key, severity, count = 1) => ({ key, kind: "stale-edge", severity, message: key, count });

test("the lint impact matches findings by key and counts sites like the pill", () => {
  const review = {
    baseline: [finding("a", "error", 2), finding("b", "warning"), finding("c", "warning")],
    proposed: [finding("c", "warning"), finding("d", "error")],
  };
  const impact = lintImpact(review);
  assert.deepEqual(impact.clears.map((f) => f.key), ["a", "b"]);
  assert.deepEqual(impact.adds.map((f) => f.key), ["d"]);
  assert.deepEqual(impactLine(impact), { clears: "clears 2 problems", adds: "adds 1", addsAny: true, extra: "warnings −1 +0" });
  assert.equal(lintImpact({ baseline: null, proposed: [] }), null);
});

test("with no problem changing, the warnings carry the line", () => {
  const impact = lintImpact({ baseline: [finding("w", "warning")], proposed: [] });
  assert.deepEqual(impactLine(impact), { clears: "clears 1 warning", adds: "adds 0", addsAny: false, extra: "" });
});

test("an undeclared arrow can be allowed, or kept as debt without changing anything", () => {
  const fixes = fixesFor(v("undeclared-edge", "app --> store", { severity: "error" }), outline);
  assert.deepEqual(fixes.map((f) => f.id), ["allow", "debt"]);
  assert.deepEqual(fixes[0].ops, [{ op: "add_edge", from: "app", to: "store", kind: "implemented" }]);
  assert.equal(fixes[0].say, "Allowed app → store");
  assert.deepEqual(fixes[1].ops, []);
});

test("an arrow nothing uses can be marked planned or removed, whatever arrow it is written with", () => {
  for (const key of ["core --> store", "core -.-> store", "core -->|test| store"]) {
    const [planned, remove] = fixesFor(v("stale-edge", key), outline);
    assert.deepEqual(planned.ops, [{ op: "set_edge_kind", from: "core", to: "store", kind: "planned" }]);
    assert.deepEqual(remove.ops, [{ op: "delete_edge", from: "core", to: "store" }]);
  }
});

test("a planned arrow code now uses can be made solid", () => {
  const [fix] = fixesFor(v("planned-realized", "a -.-> b"), outline);
  assert.deepEqual(fix.ops, [{ op: "set_edge_kind", from: "a", to: "b", kind: "implemented" }]);
});

test("raising a budget rewrites only the metric that is over", () => {
  const over = v("over-budget", "util files", { message: "node `util` is over its budget: files 4 exceeds the limit 2" });
  assert.deepEqual(budgetOf(over), { node: "util", metric: "files", actual: 4, limit: 2 });
  const [fix] = fixesFor(over, outline);
  assert.equal(fix.label, "Raise to 4");
  assert.deepEqual(fix.ops, [{ op: "set_directive", kind: "budget", subject: "util", value: "files 4, lines 900" }]);
  const bare = fixesFor(over, { ...outline, directives: [] })[0];
  assert.equal(bare.ops[0].value, "files 4");
});

test("an unlisted package is added to the list; a forbidden one has no fix", () => {
  const lists = v("forbidden-package", "core gamma", { message: "`core` imports `gamma` (third-party) but a.mmd:20 `%% packages core` lists only: alpha, beta" });
  const [fix] = fixesFor(lists, outline);
  assert.deepEqual(fix.ops, [{ op: "set_directive", kind: "packages", subject: "core", value: "alpha, beta, gamma" }]);
  assert.deepEqual(fixesFor(v("forbidden-package", "core gamma", { message: "`core` imports `gamma` (third-party) but a.mmd:21 `%% forbid-packages core` forbids it" }), outline), []);
  assert.deepEqual(fixesFor(v("forbidden-package", "core alpha", { message: "lists only: alpha" }), outline), [], "already listed");
});

test("a package entry nothing uses can be dropped from the list", () => {
  const [fix] = fixesFor(v("stale-package", "core beta"), outline);
  assert.deepEqual(fix.ops, [{ op: "set_directive", kind: "packages", subject: "core", value: "alpha" }]);
});

test("other rules explain themselves and offer no fix", () => {
  for (const kind of ["upward-edge", "unmapped-file", "private-symbol", "stale-map", "isolation-breach"]) assert.deepEqual(fixesFor(v(kind, "a --> b"), outline), [], kind);
});

test("keys parse with or without the kind in front", () => {
  assert.deepEqual(edgeOf({ kind: "stale-edge", key: "a --> b" }), { from: "a", to: "b" });
  assert.deepEqual(edgeOf({ kind: "stale-edge", key: "stale-edge a --> b" }), { from: "a", to: "b" });
  assert.equal(edgeOf({ kind: "over-budget", key: "over-budget util files" }), null);
  assert.equal(subjectOf(v("stale-edge", "a --> b")), "a → b");
  assert.equal(subjectOf(v("forbidden-package", "core gamma")), "core · gamma");
});

test("issues merge the sites of one key, errors first", () => {
  const list = groupIssues([
    v("stale-edge", "a --> b"),
    v("undeclared-edge", "x --> y", { severity: "error", at: { file: "s/x.ts", line: 1 } }),
    v("undeclared-edge", "x --> y", { severity: "error", at: { file: "s/x2.ts", line: 4 } }),
  ], outline);
  assert.equal(list.length, 2);
  assert.equal(list[0].kind, "undeclared-edge");
  assert.equal(list[0].evidence.length, 2);
  assert.equal(list[0].title, "Undeclared dependency");
  assert.ok(list[0].fixes.length && list[1].fixes.length);
});

test("the health pill leads with problems, trails warnings, and parse errors beat both", () => {
  const s = (errors, warnings, extra = {}) => ({ lint: { summary: { errors, warnings } }, ...extra });
  assert.deepEqual(healthSummary(s(0, 0)), { level: "ok", label: "Clean", sub: "", count: 0 });
  assert.deepEqual(healthSummary(s(0, 1)), { level: "warn", label: "1 warning", sub: "", count: 1 });
  assert.deepEqual(healthSummary(s(0, 2)), { level: "warn", label: "2 warnings", sub: "", count: 2 });
  assert.deepEqual(healthSummary(s(3, 2)), { level: "bad", label: "3 problems", sub: "2 warnings", count: 3 });
  assert.deepEqual(healthSummary(s(1, 3)), { level: "bad", label: "1 problem", sub: "3 warnings", count: 1 });
  assert.equal(healthSummary(s(0, 0, { parse_error: { line: 3, message: "x" } })).label, "Parse error");
});

test("a plain and an open chain with the same layers stay apart, and a repeated one shows once", () => {
  const chains = layerChains([["a", "b"], ["a", "b"], ["c", "d"], ["c", "d"]], [["c", "d"]]);
  assert.deepEqual(chains, [{ layers: ["a", "b"], open: false }, { layers: ["c", "d"], open: true }, { layers: ["c", "d"], open: false }]);
});

const items = [
  { kind: "action", title: "Fit everything", sub: "view" },
  { kind: "node", id: "billing", title: "billing", sub: "invoices and payments" },
  { kind: "node", id: "gateway", title: "gateway", sub: "http entry" },
  { kind: "container", id: "core", title: "core", sub: "boundary" },
  { kind: "edge", from: "billing", to: "core", title: "billing → core", sub: "implemented" },
];
const titles = (query) => rankItems(items, query).map((r) => r.item.title);

test("fuzzy matching prefers a prefix, then a word start, then a scattered subsequence", () => {
  assert.ok(fuzzy("billing", "bil").score > fuzzy("a billing", "bil").score);
  assert.ok(fuzzy("a billing", "bil").score > fuzzy("rebill", "bil").score);
  assert.ok(fuzzy("rebill", "bil").score > fuzzy("b-i-l", "bil").score);
  assert.equal(fuzzy("billing", "xyz"), null);
  assert.deepEqual(fuzzy("billing", "blg").at, [0, 2, 6]);
});

test("palette ranking puts the best title first and needs every token to match", () => {
  assert.equal(titles("gate")[0], "gateway");
  assert.equal(titles("fit")[0], "Fit everything");
  assert.deepEqual(titles("bil"), ["billing", "billing → core"]);
  assert.deepEqual(titles("zzz"), []);
  assert.equal(titles("invoices")[0], "billing", "a description matches too");
});

test("an arrow is found by its ends in either spelling", () => {
  assert.equal(titles("billing core")[0], "billing → core");
  assert.equal(titles("billing > core")[0], "billing → core");
  assert.equal(titles("billing->core")[0], "billing → core");
});

test("an empty query lists actions first, then boundaries, nodes and arrows", () => {
  assert.deepEqual(rankItems(items, "").map((r) => r.item.kind), ["action", "container", "node", "node", "edge"]);
});

test("palette items come from the outline", () => {
  const list = contractItems({ boundaries: [{ id: "core", label: "Core" }], nodes: [{ id: "a", label: "a: the first" }], edges: [{ from: "a", to: "b", kind: "implemented" }] });
  assert.deepEqual(list.map((i) => [i.kind, i.title, i.sub]), [["container", "core", "Core"], ["node", "a", "the first"], ["edge", "a → b", "implemented"]]);
});

const base = {
  nodes: [{ id: "a", label: "a", parent: null }],
  boundaries: [],
  edges: [{ from: "a", to: "b", kind: "implemented", label: "" }, { from: "a", to: "c", kind: "implemented", label: "" }],
  directives: [{ kind: "budget", subject: "a", text: "budget a: files 3" }],
};

test("the review summary counts added, removed and changed elements", () => {
  const next = {
    nodes: [{ id: "a", label: "a", parent: null }, { id: "n1", label: "n1", parent: null }, { id: "n2", label: "n2", parent: null }],
    boundaries: [],
    edges: [
      { from: "a", to: "b", kind: "planned", label: "" },
      { from: "a", to: "n1", kind: "implemented", label: "" },
      { from: "a", to: "n2", kind: "implemented", label: "" },
      { from: "n1", to: "n2", kind: "implemented", label: "" },
    ],
    directives: [{ kind: "budget", subject: "a", text: "budget a: files 5" }],
  };
  assert.equal(summarizeReview(base, next).text, "+2 nodes · +3 arrows · −1 arrow · 1 arrow change · 1 element change · 1 budget change");
});

test("an unchanged proposal says so, and singular counts are singular", () => {
  assert.equal(summarizeReview(base, base).text, "No changes");
  const one = { ...base, edges: [base.edges[0]], directives: [] };
  assert.equal(summarizeReview(base, one).text, "−1 arrow · 1 element change · 1 budget change");
});

test("the lint line says what the proposal leaves", () => {
  assert.equal(lintAfter({ lint: { summary: { errors: 0, warnings: 0 } } }), "lints clean");
  assert.equal(lintAfter({ lint: { summary: { errors: 2, warnings: 1 } } }), "leaves 2 problems and 1 warning");
});
