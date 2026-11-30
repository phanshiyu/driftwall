import { readFileSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import { edgeOf, fixesFor } from "../fixes.js";
import { attachGestures } from "../gestures.js";
import { buildModel, locateViolation } from "../geom.js";

const v = (kind, key) => ({ kind, severity: "warning", at: null, message: "", hint: null, key: `${kind} ${key}` });
const outline = { nodes: [], boundaries: [], edges: [], directives: [] };

test("an edge key keeps its ends when it ends in (test) or a symbol, and when the arrow is dotted or labelled", () => {
  assert.deepEqual(edgeOf(v("undeclared-edge", "a --> b (test)")), { from: "a", to: "b" });
  assert.deepEqual(edgeOf(v("private-symbol", "a --> b widget")), { from: "a", to: "b" });
  assert.deepEqual(edgeOf(v("stale-edge", "a -.-> b")), { from: "a", to: "b" });
  assert.deepEqual(edgeOf(v("stale-edge", "a -->|test| b")), { from: "a", to: "b" });
  assert.deepEqual(edgeOf(v("stale-edge", "a -.->|type, test| b")), { from: "a", to: "b" });
  assert.equal(edgeOf(v("isolation-breach", "feat: a --> b")), null);
  const fixes = fixesFor(v("undeclared-edge", "a --> b (test)"), outline);
  assert.equal(fixes[0].ops[0].to, "b");
});

const state = {
  contract_path: "architecture.mmd",
  outline: { nodes: [{ id: "n0", label: "", parent: null }, { id: "n1", label: "", parent: null }], boundaries: [], edges: [], directives: [] },
  atlas: { levels: [{ edges: [] }], containers: [], nodes: [{ id: "n0", depth: 1 }, { id: "n1", depth: 1 }] },
  brief: { nodes: [] },
};

test("a finding on a dotted or labelled arrow is located on that arrow", () => {
  const model = buildModel(state);
  const find = (key) => locateViolation(model, state, { key, at: { file: "x", line: 1 } });
  assert.deepEqual(find("stale-edge n0 -.-> n1"), { kind: "edge", from: "n0", to: "n1" });
  assert.deepEqual(find("stale-edge n0 -->|test| n1"), { kind: "edge", from: "n0", to: "n1" });
});

test("a refused accept (409) rebuilds the model from the state it answers with", async () => {
  const { store } = await import("../api.js");
  const { decide } = await import("../review.js");
  const next = { ...state, version: "v2", source: "b", outline: { ...state.outline, nodes: [{ id: "n9", label: "", parent: null }] }, atlas: { ...state.atlas, nodes: [{ id: "n9", depth: 1 }] } };
  store.state = { ...state, version: "v1" };
  globalThis.document = { getElementById: () => ({ value: "" }) };
  globalThis.fetch = async () => ({ ok: false, status: 409, headers: { get: () => "application/json" }, json: async () => ({ error: "stale", state: next }) });
  await decide("accept");
  assert.equal(store.state.version, "v2");
  assert.ok(store.model.nodes.has("n9"), "the model follows the state");
});

test("two quick taps on Accept send one decision", async () => {
  const { store } = await import("../api.js");
  const { decide } = await import("../review.js");
  store.state = { ...state, version: "v1" };
  let sent = 0;
  globalThis.document = { getElementById: () => ({ value: "" }) };
  globalThis.fetch = async () => {
    sent += 1;
    await new Promise((r) => setTimeout(r, 10));
    return { ok: false, status: 500, headers: { get: () => "application/json" }, json: async () => ({ error: "x" }) };
  };
  await Promise.all([decide("accept"), decide("accept")]);
  assert.equal(sent, 1);
  await decide("accept");
  assert.equal(sent, 2, "a failed decision can be tried again");
});

test("lifting a third finger keeps the pinch going with the two that remain", () => {
  globalThis.cancelAnimationFrame = () => {};
  globalThis.requestAnimationFrame = () => 0;
  const listeners = {};
  const el = { addEventListener: (name, fn) => (listeners[name] = fn), getBoundingClientRect: () => ({ left: 0, top: 0 }) };
  const views = [];
  const done = [];
  const g = attachGestures(el, { view: () => ({ k: 1, x: 0, y: 0 }), setView: (v) => views.push(v), limits: () => ({ min: 0.05, max: 24 }), done: () => done.push(1), tap() {}, longPress() {}, doubleTap() {}, takeover: () => false });
  const ev = (pointerId, x, y, type = "pointermove") => ({ pointerId, clientX: x, clientY: y, type });
  for (const [id, x] of [[1, 100], [2, 200], [3, 300]]) g.down(ev(id, x, 100, "pointerdown"));
  listeners.pointerup(ev(3, 300, 100, "pointerup"));
  assert.equal(done.length, 0, "two fingers are still down");
  const before = views.length;
  listeners.pointermove(ev(2, 260, 100));
  assert.ok(views.length > before, "the pinch still moves the view");
});

test("text typed while the source is being applied is kept and applied next", async () => {
  const { store, bus } = await import("../api.js");
  const { initSource } = await import("../source.js");
  const fake = (extra = {}) => {
    const handlers = {};
    return { handlers, style: {}, value: "", children: [], addEventListener(n, f) { handlers[n] = f; }, replaceChildren() {}, setPointerCapture() {}, ...extra };
  };
  const els = Object.fromEntries(["source-text", "gutter", "marks", "src-scroll", "src-status", "src-problem", "src-close", "source-pane", "src-grip"].map((id) => [id, fake()]));
  globalThis.document = { getElementById: (id) => els[id] };
  const saved = [];
  let release;
  globalThis.fetch = (url, options) => {
    const text = JSON.parse(options.body).ops[0].text;
    saved.push(text);
    return new Promise((resolve) => {
      release = () => resolve({ ok: true, status: 200, headers: { get: () => "application/json" }, json: async () => ({ ...state, version: `v${saved.length}`, source: text }) });
    });
  };
  const timers = [];
  const realSet = globalThis.setTimeout;
  const realClear = globalThis.clearTimeout;
  globalThis.setTimeout = (fn) => timers.push(fn);
  globalThis.clearTimeout = () => {};
  store.state = { ...state, version: "v0", source: "one", parse_error: null, review: null };
  store.history.undos = [];
  initSource();
  const area = els["source-text"];
  area.value = "one";
  bus.emit("state");
  area.value = "two";
  area.handlers.input();
  const first = timers.pop();
  const pending = first();
  await new Promise((r) => setImmediate(r));
  area.value = "three";
  area.handlers.input();
  release();
  await pending;
  assert.equal(area.value, "three");
  bus.emit("state");
  assert.equal(area.value, "three", "a later refresh does not overwrite what was typed");
  assert.ok(timers.length >= 1, "the rest is queued to be applied");
  globalThis.setTimeout = realSet;
  globalThis.clearTimeout = realClear;
});

test("a long id in the outline shrinks with an ellipsis instead of pushing the row past the sheet", () => {
  const css = readFileSync(new URL("../chrome.css", import.meta.url), "utf8");
  const rule = /^\.tree-id \{([^}]*)\}/m.exec(css)[1];
  assert.ok(!/flex:\s*none/.test(rule));
  assert.match(rule, /text-overflow:\s*ellipsis/);
  assert.match(rule, /min-width:\s*0/);
});
