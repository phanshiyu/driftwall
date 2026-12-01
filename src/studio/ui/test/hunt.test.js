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

test("a name that Mermaid reads as syntax does not become the id of a new node", async () => {
  const { deriveId, MERMAID_WORDS, MERMAID_HYPHEN_WORDS } = await import("../geom.js");
  for (const label of ["End", "Class", "Style guide", "end user", "Subgraph", "Flowchart: x"]) {
    const id = deriveId(label, new Set());
    assert.ok(id.startsWith("n-"), `${label} -> ${id}`);
  }
  assert.equal(deriveId("Ending", new Set()), "ending");
  assert.equal(deriveId("Click-through", new Set()), "click-through");
  // why: the lists are kept equal to those of `NodeId::mermaid_rejects` by tests/undrawable.rs.
  assert.ok(MERMAID_WORDS.includes("class") && MERMAID_HYPHEN_WORDS.includes("end"));
});

test("a name cut with an ellipsis never ends in half an emoji", async () => {
  const { ellipsize } = await import("../layout.js");
  const { fitName } = await import("../geom.js");
  const units = (text, size) => text.length * size * 0.6;
  const cut = ellipsize("\u{1F600}".repeat(6), 40, units, 10);
  assert.ok(cut.cut);
  assert.ok(!/[\ud800-\udbff](?![\udc00-\udfff])/.test(cut.text), JSON.stringify(cut.text));
  for (let width = 40; width < 140; width += 3) {
    const name = fitName({ names: ["\u{1F600}".repeat(30)], width, height: 100, k: 1, charWidth: 0.56 });
    assert.ok(!/[\ud800-\udbff](?![\udc00-\udfff])/.test(name.text), `${width}: ${JSON.stringify(name.text)}`);
  }
});

test("Esc in the middle of a drag ends it as not ok and is not heard by the page", async () => {
  const { followDrag } = await import("../gestures.js");
  const fire = (target, type, init = {}) => {
    const ev = Object.assign(new Event(type, { cancelable: true }), init);
    target.dispatchEvent(ev);
    return ev;
  };
  for (const cancel of ["Escape", "pointercancel"]) {
    const surface = new EventTarget();
    const keys = new EventTarget();
    let page = 0;
    const seen = [];
    followDrag(surface, { clientX: 0, clientY: 0, pointerId: 1 }, { move: () => seen.push("move"), up: (ev, moved, ok) => seen.push(["up", moved, ok]) }, keys);
    keys.addEventListener("keydown", () => (page += 1));
    fire(surface, "pointermove", { clientX: 20, clientY: 0 });
    if (cancel === "Escape") fire(keys, "keydown", { key: "Escape" });
    else fire(surface, "pointercancel");
    fire(surface, "pointermove", { clientX: 40, clientY: 0 });
    fire(surface, "pointerup");
    assert.deepEqual(seen, ["move", ["up", true, false]], cancel);
    assert.equal(page, 0, "the page's own Esc handler does not run");
  }
  const surface = new EventTarget();
  const keys = new EventTarget();
  const seen = [];
  followDrag(surface, { clientX: 0, clientY: 0, pointerId: 1 }, { up: (ev, moved, ok) => seen.push([moved, ok]) }, keys);
  fire(keys, "keydown", { key: "a" });
  fire(surface, "pointerup");
  assert.deepEqual(seen, [[false, true]]);
  fire(keys, "keydown", { key: "Escape" });
  assert.equal(seen.length, 1, "the key listener is gone after the drag");
});

test("Retry against a restarted server (new token) says so and does not need a state", async () => {
  const { store, reconnect } = await import("../api.js");
  const answer = (status, data) => async () => ({ ok: status < 300, status, headers: { get: () => "application/json" }, json: async () => data });
  store.state = null;
  globalThis.fetch = answer(403, { error: "bad token" });
  assert.equal(await reconnect(), "refused");
  globalThis.fetch = async () => {
    throw new Error("down");
  };
  assert.equal(await reconnect(), "unreachable");
});

test("a long id in the outline shrinks with an ellipsis instead of pushing the row past the sheet", () => {
  const css = readFileSync(new URL("../chrome.css", import.meta.url), "utf8");
  const rule = /^\.tree-id \{([^}]*)\}/m.exec(css)[1];
  assert.ok(!/flex:\s*none/.test(rule));
  assert.match(rule, /text-overflow:\s*ellipsis/);
  assert.match(rule, /min-width:\s*0/);
});

test("a touch that catches a coasting map stops it and is not a tap", () => {
  const frames = [];
  globalThis.requestAnimationFrame = (fn) => frames.push(fn);
  globalThis.cancelAnimationFrame = () => { frames.length = 0; };
  const listeners = {};
  const el = { addEventListener: (name, fn) => (listeners[name] = fn), getBoundingClientRect: () => ({ left: 0, top: 0 }) };
  const taps = [];
  const g = attachGestures(el, { view: () => ({ k: 1, x: 0, y: 0 }), setView() {}, limits: () => ({ min: 0.05, max: 24 }), done() {}, tap: (e) => taps.push(e), longPress() {}, doubleTap() {}, takeover: () => false });
  const ev = (x, y, type) => ({ pointerId: 1, clientX: x, clientY: y, type });
  g.down(ev(100, 100, "pointerdown"));
  listeners.pointermove(ev(140, 100, "pointermove"));
  listeners.pointermove(ev(200, 100, "pointermove"));
  listeners.pointerup(ev(200, 100, "pointerup"));
  assert.equal(frames.length, 1, "the map coasts after a fast flick");
  g.down(ev(150, 150, "pointerdown"));
  listeners.pointerup(ev(150, 150, "pointerup"));
  assert.equal(taps.length, 0, "the touch that stopped the coast selects nothing");
  g.down(ev(150, 150, "pointerdown"));
  listeners.pointerup(ev(150, 150, "pointerup"));
  assert.equal(taps.length, 1, "the next tap is a tap");
});

test("a drag from the finger that long-pressed closes the menu", () => {
  globalThis.cancelAnimationFrame = () => {};
  globalThis.requestAnimationFrame = () => 0;
  const listeners = {};
  const el = { addEventListener: (name, fn) => (listeners[name] = fn), getBoundingClientRect: () => ({ left: 0, top: 0 }) };
  const calls = [];
  const timers = [];
  const realSet = globalThis.setTimeout;
  globalThis.setTimeout = (fn) => timers.push(fn);
  try {
    const g = attachGestures(el, { view: () => ({ k: 1, x: 0, y: 0 }), setView() {}, limits: () => ({ min: 0.05, max: 24 }), done() {}, tap() {}, longPress: () => calls.push("press"), dismissMenu: () => calls.push("dismiss"), doubleTap() {}, takeover: () => false });
    const ev = (x, y, type) => ({ pointerId: 1, clientX: x, clientY: y, type });
    g.down(ev(100, 100, "pointerdown"));
    timers.at(-1)();
    listeners.pointermove(ev(100, 140, "pointermove"));
    assert.deepEqual(calls, ["press", "dismiss"]);
  } finally {
    globalThis.setTimeout = realSet;
  }
});
