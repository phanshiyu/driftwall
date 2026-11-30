// The source pane: the contract text with line numbers, the selection's lines and parse errors.

import { bus, select, setSource, store } from "./api.js";
import { edgeMembers } from "./edges.js";
import { h } from "./items.js";

const LINE = 20;
let area, gutter, marks, scroller, status, problem;
let autosave = 0;
let dirty = false;
let failure = null;
let saving = false;

const lineCount = () => area.value.split("\n").length;

function layout() {
  const lines = lineCount();
  gutter.textContent = Array.from({ length: lines }, (_, i) => i + 1).join("\n");
  const widest = Math.max(...area.value.split("\n").map((l) => l.length), 20);
  area.style.height = `${lines * LINE + 16}px`;
  area.style.width = `${widest + 4}ch`;
}

/** The 1-indexed line ranges the selection occupies. */
export function selectedLines() {
  const { sel, state, model } = store;
  if (!sel || !state) return [];
  if (sel.kind === "edge") {
    const exact = state.outline.edges.filter((e) => e.from === sel.from && e.to === sel.to);
    return (exact.length ? exact : edgeMembers(model, store.level ?? 0, sel)).map((e) => [e.line, e.line]);
  }
  const decl = model.decl.get(sel.id);
  if (!decl) return [];
  const directives = state.outline.directives.filter((d) => d.subject === sel.id).map((d) => [d.line, d.line]);
  return [[decl.line, decl.end_line ?? decl.line], ...directives];
}

function paintMarks() {
  const wanted = failure ?? (store.state.parse_error ? { line: store.state.parse_error.line, message: store.state.parse_error.message } : null);
  const bars = selectedLines().map(([a, b]) => h("div", { className: "mark sel", style: `top:${8 + (a - 1) * LINE}px;height:${(b - a + 1) * LINE}px` }));
  if (wanted?.line > 0) bars.push(h("div", { className: "mark bad", style: `top:${8 + (wanted.line - 1) * LINE}px;height:${LINE}px` }));
  marks.replaceChildren(...bars);
  problem.hidden = !wanted;
  problem.textContent = wanted ? `${wanted.line > 0 ? `line ${wanted.line}: ` : ""}${wanted.message}${failure ? "" : " (showing the last good drawing)"}` : "";
  status.textContent = dirty ? (failure ? "not applied" : "applying\u2026") : store.state.review ? "proposal" : "applied";
}

function reveal() {
  const first = selectedLines()[0];
  if (!first || document.getElementById("source-pane").hidden) return;
  const top = 8 + (first[0] - 1) * LINE;
  if (top < scroller.scrollTop || top > scroller.scrollTop + scroller.clientHeight - LINE * 2) scroller.scrollTop = Math.max(0, top - scroller.clientHeight / 3);
}

async function save() {
  if (!dirty || saving) return;
  saving = true;
  const result = await setSource(area.value);
  if (result.ok) {
    failure = null;
    // why: what was typed while the request ran is not applied yet; it stays, and is sent next.
    dirty = area.value !== store.state.source;
    if (dirty) {
      clearTimeout(autosave);
      autosave = setTimeout(save, 900);
    }
  } else if (result.error && result.error !== "stale") {
    const at = /line (\d+)/i.exec(result.error);
    failure = { line: at ? Number(at[1]) : 0, message: result.error.replace(/^(.*?parse error:?\s*)?(line \d+:\s*)?/i, "") };
  }
  saving = false;
  paintMarks();
}

function elementAt(line) {
  const { outline } = store.state;
  const node = outline.nodes.find((n) => n.line === line);
  if (node) return { kind: "node", id: node.id };
  const container = outline.boundaries.find((b) => b.line === line);
  if (container) return { kind: "container", id: container.id };
  const edge = outline.edges.find((e) => e.line === line);
  if (edge) return { kind: "edge", from: edge.from, to: edge.to };
  const directive = outline.directives.find((d) => d.line === line && d.subject);
  if (directive) return { kind: store.model.nodes.has(directive.subject) ? "node" : "container", id: directive.subject };
  return null;
}

/** Scrolls the source to a line and puts the cursor there. */
export function revealLine(line) {
  const top = 8 + (line - 1) * LINE;
  scroller.scrollTop = Math.max(0, top - scroller.clientHeight / 3);
  const offset = area.value.split("\n").slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0);
  area.focus({ preventScroll: true });
  area.setSelectionRange(offset, offset);
}

export function renderSource() {
  if (!dirty && area.value !== store.state.source) {
    area.value = store.state.source;
    failure = null;
  }
  layout();
  paintMarks();
}

export function initSource() {
  area = document.getElementById("source-text");
  gutter = document.getElementById("gutter");
  marks = document.getElementById("marks");
  scroller = document.getElementById("src-scroll");
  status = document.getElementById("src-status");
  problem = document.getElementById("src-problem");
  area.addEventListener("input", () => {
    dirty = area.value !== store.state.source;
    failure = null;
    layout();
    paintMarks();
    // why: there is no save button; the text is applied once typing pauses, if it parses.
    clearTimeout(autosave);
    autosave = setTimeout(save, 900);
  });
  area.addEventListener("keydown", (e) => {
    if (e.key === "Escape") area.blur();
    if (!(e.metaKey || e.ctrlKey)) e.stopPropagation();
  });
  area.addEventListener("click", () => {
    const line = area.value.slice(0, area.selectionStart).split("\n").length;
    const found = !dirty && elementAt(line);
    if (found) select(found);
  });
  document.getElementById("src-close").addEventListener("click", () => bus.emit("close-source"));
  bus.on("state", renderSource);
  bus.on("selection", () => {
    paintMarks();
    reveal();
  });
  bus.on("level", paintMarks);
  bus.on("save-source", save);
  // The pane is resized by dragging its top edge.
  const pane = document.getElementById("source-pane");
  const grip = document.getElementById("src-grip");
  grip.addEventListener("pointerdown", (e) => {
    grip.setPointerCapture(e.pointerId);
    const start = { y: e.clientY, h: pane.offsetHeight };
    const move = (ev) => (pane.style.height = `${Math.max(120, Math.min(window.innerHeight * 0.7, start.h + start.y - ev.clientY))}px`);
    const up = () => {
      grip.removeEventListener("pointermove", move);
      grip.removeEventListener("pointerup", up);
    };
    grip.addEventListener("pointermove", move);
    grip.addEventListener("pointerup", up);
  });
}
