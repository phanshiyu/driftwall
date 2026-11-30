// The server API, the shared store and the event bus every pane listens on.

import { History } from "./history.js";
import { buildModel } from "./geom.js";
import { describeOps } from "./directive.js";

const hash = () => new URLSearchParams(globalThis.location?.hash.slice(1) ?? "");
export const token = hash().get("t") ?? "";

export const store = {
  state: null,
  model: null,
  diff: null,
  sel: null,
  extra: [],
  tool: "select",
  pinned: false,
  flags: { test: true, planned: true, meters: true, all: false },
  history: new History(),
  nodeCache: new Map(),
  finished: false,
  focused: false,
  arrows: "focus",
  building: false,
};

const listeners = new Map();
export const bus = {
  on(name, fn) {
    if (!listeners.has(name)) listeners.set(name, new Set());
    listeners.get(name).add(fn);
  },
  emit(name, data) {
    for (const fn of listeners.get(name) ?? []) fn(data);
  },
};

export const toast = (text, kind = "info", undoable = false) => bus.emit("toast", { text, kind, undoable });

export async function call(path, body) {
  const options = { headers: { "X-Driftwall-Token": token } };
  if (body !== undefined) {
    options.method = "POST";
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(body);
  }
  let response;
  try {
    response = await fetch(`/api/${path}`, options);
  } catch {
    return { ok: false, status: 0, data: { error: "the studio is not reachable" } };
  }
  const type = response.headers.get("Content-Type") ?? "";
  const data = type.includes("json") ? await response.json() : await response.text();
  return { ok: response.ok, status: response.status, data };
}

let epoch = 0;

export function adopt(state) {
  epoch += 1;
  store.state = state;
  store.model = buildModel(state);
  bus.emit("state");
}

export async function loadState() {
  const seen = epoch;
  const result = await call("state");
  // why: the server answers 202 while its first scan runs; the page waits for it.
  store.building = Boolean(result.ok && result.data?.building);
  // why: a state read that an edit overtook is older than the one the edit answered with.
  if (result.ok && !store.building && seen === epoch) adopt(result.data);
  return result.ok && !store.building;
}

/** Asks the server which version it has and reloads the state when it moved. */
export async function poll() {
  if (store.finished) return;
  const result = await call("version");
  if (result.status === 0) throw new Error("unreachable");
  if (result.ok && result.data.version && result.data.version !== store.state?.version) {
    const before = store.state?.source;
    // why: the version also moves with the scan, so only a change of the contract text is news.
    if ((await loadState()) && before !== undefined && before !== store.state.source) toast("Updated");
  }
}

/**
 * What "Retry" on the stopped banner finds: `"unreachable"` (nothing answers), `"refused"` (a
 * server answers but not to this page's token: it restarted, and the page needs its new address),
 * `"reload"` (the page never loaded a state and the server now gives one) or `"ok"`.
 */
export async function reconnect() {
  const version = await call("version");
  if (version.status === 0) return "unreachable";
  if (!version.ok) return "refused";
  if (!store.state) return (await loadState()) ? "reload" : "unreachable";
  await poll();
  return "ok";
}

/** `/api/node/<id>` for the state now, kept per version. */
export async function nodeInfo(id) {
  const key = `${store.state.version}:${id}`;
  if (!store.nodeCache.has(key)) {
    if (store.nodeCache.size > 200) store.nodeCache.clear();
    store.nodeCache.set(key, call(`node/${encodeURIComponent(id)}`).then((r) => (r.ok ? r.data : null)));
  }
  return store.nodeCache.get(key);
}

/**
 * Sends ops. On success the new state is adopted and the text before the edit goes on the undo
 * stack. A stale base or a refused op is explained in a toast. Resolves to `{ ok, error }`.
 */
let queue = Promise.resolve();

// why: edits go one at a time, each on the state the one before it answered with.
const enqueue = (task) => (queue = queue.then(task, task));

export const applyEdit = (ops, options) => enqueue(() => sendEdit(ops, options));

async function sendEdit(ops, { record = true, quiet = false, say } = {}) {
  const before = store.state.source;
  const result = await call("edit", { base: store.state.version, ops });
  if (result.ok) {
    if (record) store.history.record(before);
    adopt(result.data);
    if (!quiet && (record || say)) toast(say ?? describeOps(ops), "info", true);
    return { ok: true };
  }
  if (result.status === 409) {
    if (result.data.state) adopt(result.data.state);
    toast("the contract changed; your edit was not applied", "warn");
    return { ok: false, error: "stale" };
  }
  const error = result.data?.error ?? "the edit was refused";
  toast(error, "error");
  return { ok: false, error };
}

export const setSource = (text, options) => applyEdit([{ op: "set_source", text }], options);

const travel = (name) =>
  enqueue(async () => {
    const text = store.history[name](store.state.source);
    if (text === null) return toast(name === "undo" ? "nothing to undo" : "nothing to redo");
    const result = await sendEdit([{ op: "set_source", text }], { record: false });
    if (!result.ok) store.history[name === "undo" ? "redo" : "undo"](text);
  });

export const undo = () => travel("undo");
export const redo = () => travel("redo");

export const selKey = (sel) => (!sel ? "" : sel.kind === "edge" ? `edge:${sel.from}>${sel.to}` : `${sel.kind}:${sel.id}`);

export function parseSel(text) {
  const at = text.indexOf(":");
  if (at < 0) return null;
  const kind = text.slice(0, at);
  const rest = text.slice(at + 1);
  if (kind === "edge") {
    const [from, to] = rest.split(">");
    return from && to ? { kind, from, to } : null;
  }
  return kind === "node" || kind === "container" ? { kind, id: rest } : null;
}

export const allSelected = () => [store.sel, ...store.extra].filter(Boolean);

function announce(fly) {
  const params = hash();
  if (store.sel) params.set("sel", selKey(store.sel));
  else params.delete("sel");
  history.replaceState(null, "", `#${params.toString()}`);
  bus.emit("selection", { sel: store.sel, fly });
}

/** Changes the selection, which the URL hash records; `fly` asks the canvas to go there; `toggle`
 * adds the element to the selection, or takes it out when it is in. */
export function select(sel, { fly = false, toggle = false } = {}) {
  if (toggle && sel) {
    const all = allSelected();
    const at = all.findIndex((c) => selKey(c) === selKey(sel));
    if (at >= 0) all.splice(at, 1);
    else all.push(sel);
    return selectMany(all);
  }
  store.sel = sel;
  store.extra = [];
  announce(fly);
}

export function selectMany(list) {
  store.sel = list[0] ?? null;
  store.extra = list.slice(1);
  announce(false);
}

export function selectionExists(sel) {
  const model = store.model;
  if (!sel || !model) return false;
  if (sel.kind === "edge") {
    const same = (e) => e.from === sel.from && e.to === sel.to;
    return model.outline.edges.some(same) || model.atlas.levels.some((l) => l.edges.some(same));
  }
  return sel.kind === "node" ? model.nodes.has(sel.id) : model.containers.has(sel.id);
}

/** The outline edge between exactly these ends, if the contract declares one. */
export const declaredEdge = (from, to) => store.state.outline.edges.find((e) => e.from === from && e.to === to);
