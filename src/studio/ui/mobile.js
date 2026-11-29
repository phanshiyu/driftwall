// The phone layout: a top row, a bottom bar and bottom sheets for the outline, the inspector and
// the source. The map sits between the bars; `store.insets` tells it what the open sheet covers.

import { bus, store } from "./api.js";
import { settleSheet, sheetSnaps } from "./geom.js";
import { icon } from "./icons.js";
import { h } from "./items.js";
import { currentTab, showTab } from "./navigator.js";
import { openPalette, paletteOpen, closePalette } from "./palette.js";
import { setTool, TOOLS } from "./tools.js";

const $ = (id) => document.getElementById(id);
const SHEETS = { nav: "nav", inspector: "inspector", source: "source-pane" };
const HINTS = { node: "Tap where the node goes", boundary: "Drag a rectangle round the nodes", arrow: "Drag from a box to another", hand: "Drag to pan" };
let current = null;

// why: in review the Accept bar sits on top of the tab bar, and sheets and the map end above both.
const barHeight = () => $("bottombar").offsetHeight + (document.body.classList.contains("reviewing") ? ($("review").querySelector(".rv-actions")?.offsetHeight ?? 0) : 0);
const snaps = () => sheetSnaps(window.innerHeight, barHeight());

/** Tells the canvas how much of its edges the bars and the open sheet cover. */
export function measure() {
  // why: the done screen replaces the page; the observers can still fire once.
  if (!$("topbar")) return;
  if (!store.mobile) {
    store.insets = { top: 0, bottom: 0 };
    return;
  }
  const banner = $("review");
  const top = $("topbar").offsetHeight + (banner.hidden ? 0 : banner.offsetHeight);
  const sheet = current && !$(SHEETS[current]).hidden ? $(SHEETS[current]).offsetHeight : 0;
  // why: the bars are solid and the map ends at them; only the open sheet covers the map itself.
  store.insets = { top: 0, bottom: sheet };
  const root = document.documentElement.style;
  root.setProperty("--canvas-top", `${top}px`);
  root.setProperty("--bar-h", `${$("bottombar").offsetHeight}px`);
  root.setProperty("--dock-h", `${barHeight()}px`);
  root.setProperty("--sheet-h", `${sheet}px`);
  bus.emit("insets");
}

function height(name, px) {
  const el = $(SHEETS[name]);
  el.style.height = `${Math.round(px)}px`;
  measure();
}

/** Shows a sheet at a resting height (`peek`, `half`, `full`); only one is open at a time. */
export function openSheet(name, snap = "half") {
  if (current && current !== name) $(SHEETS[current]).hidden = true;
  const el = $(SHEETS[name]);
  const first = el.hidden;
  el.hidden = false;
  current = name;
  if (first) el.classList.remove("rising");
  if (first) void el.offsetWidth;
  if (first) el.classList.add("rising");
  el.dataset.snap = snap;
  height(name, snaps()[snap]);
  paintBar();
}

export function closeSheet() {
  if (!current) return;
  $(SHEETS[current]).hidden = true;
  current = null;
  measure();
  paintBar();
}

/** Opens a sheet, closes it when it is the one open, or follows `force`. */
export function toggleSheet(name, force, snap = "half") {
  const open = current === name;
  if (force === undefined ? open : !force) return closeSheet();
  if (!open) openSheet(name, snap);
}

function paintBar() {
  const nav = current === "nav";
  $("m-nav").setAttribute("aria-pressed", String(nav && currentTab() !== "issues"));
  $("m-issues").setAttribute("aria-pressed", String(nav && currentTab() === "issues"));
  $("m-map").setAttribute("aria-pressed", String(!current && !paletteOpen()));
  $("m-search").setAttribute("aria-pressed", String(paletteOpen()));
}

/** Drag the grip: the sheet follows the finger; on release it rests at a snap or is dismissed. */
function grip(name) {
  const el = $(SHEETS[name]);
  const bar = h("div", { className: "sheet-grip", role: "separator", "aria-orientation": "horizontal", "aria-label": "Drag to resize or dismiss" }, h("span", { className: "sheet-handle" }));
  el.prepend(bar);
  bar.addEventListener("pointerdown", (e) => {
    try { bar.setPointerCapture(e.pointerId); } catch {}
    el.classList.add("dragging");
    const start = { y: e.clientY, h: el.offsetHeight, t: performance.now() };
    let last = { y: e.clientY, t: start.t };
    let speed = 0;
    const limit = snaps();
    const move = (ev) => {
      const now = performance.now();
      speed = 0.6 * ((last.y - ev.clientY) / Math.max(1, now - last.t)) + 0.4 * speed;
      last = { y: ev.clientY, t: now };
      el.style.height = `${Math.max(0, Math.min(limit.full, start.h + start.y - ev.clientY))}px`;
      measure();
    };
    const up = (ev) => {
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", up);
      bar.removeEventListener("pointercancel", up);
      el.classList.remove("dragging");
      const tapped = Math.abs(ev.clientY - start.y) < 6 && performance.now() - start.t < 400;
      const snap = tapped ? (el.offsetHeight < limit.half ? "half" : el.offsetHeight < limit.full ? "full" : "half") : settleSheet(el.offsetHeight, speed, limit);
      if (snap === null) return closeSheet();
      el.dataset.snap = snap;
      height(name, limit[snap]);
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", up);
    bar.addEventListener("pointercancel", up);
  });
}

function button(id, name, label, run) {
  const b = $(id);
  b.replaceChildren(h("span", { className: "glyph" }, icon(name, 22)), h("span", { className: "cap", textContent: label }));
  b.addEventListener("click", run);
}

function tab(name) {
  if (current === "nav" && currentTab() === name) closeSheet();
  else {
    showTab(name);
    openSheet("nav", "half");
  }
  paintBar();
}

function hint() {
  const text = h("span", { id: "tool-hint-text" });
  const done = h("button", { type: "button", textContent: "Done" });
  done.addEventListener("click", () => setTool("select"));
  const pill = h("div", { id: "tool-hint", hidden: true }, text, done);
  document.body.append(pill);
  bus.on("tool", (tool) => {
    pill.hidden = !store.mobile || tool === "select";
    text.textContent = HINTS[tool] ?? "";
  });
}

export function initMobile() {
  const query = matchMedia("(max-width: 700px)");
  store.mobile = query.matches;
  document.body.classList.toggle("phone", store.mobile);
  for (const name of Object.keys(SHEETS)) grip(name);
  button("m-map", "map", "Map", () => {
    if (paletteOpen()) closePalette();
    else if (current) closeSheet();
    else bus.emit("fit");
    paintBar();
  });
  button("m-search", "search", "Search", () => openPalette());
  button("m-issues", "issues", "Issues", () => tab("issues"));
  button("m-nav", "outline", "Outline", () => tab("outline"));
  button("m-undo", "undo", "Undo", () => $("undo").click());
  hint();
  bus.on("state", () => {
    $("m-undo").disabled = !store.history.canUndo;
    measure();
  });
  bus.on("selection", ({ sel }) => {
    if (!store.mobile) return;
    // why: a tap on an element shows its summary at once; the sheet is pulled up for more.
    if (sel && (current === null || current === "nav" || current === "inspector")) openSheet("inspector", current === "inspector" ? $("inspector").dataset.snap : "peek");
    else if (!sel && current === "inspector" && $("inspector").dataset.snap === "peek") closeSheet();
  });
  const sync = () => {
    store.mobile = query.matches;
    document.body.classList.toggle("phone", store.mobile);
    for (const name of Object.keys(SHEETS)) {
      const el = $(SHEETS[name]);
      el.style.height = "";
      if (!store.mobile && name === current) current = null;
      if (store.mobile) el.hidden = true;
    }
    if (store.mobile) current = null;
    measure();
    bus.emit("layout");
  };
  query.addEventListener("change", sync);
  window.addEventListener("resize", () => {
    if (!store.mobile) return;
    if (current) height(current, snaps()[$(SHEETS[current]).dataset.snap ?? "half"]);
    else measure();
  });
  if (store.mobile) for (const name of Object.keys(SHEETS)) $(SHEETS[name]).hidden = true;
  // why: Safari zooms the page on a pinch whatever the viewport says; the map handles pinches itself.
  document.addEventListener("gesturestart", (e) => e.preventDefault());
  new ResizeObserver(measure).observe($("topbar"));
  new ResizeObserver(measure).observe($("review"));
  bus.on("palette", paintBar);
  bus.on("tab", paintBar);
  bus.on("open-changes", () => {
    showTab("changes");
    if (store.mobile) openSheet("nav", "half");
  });
  bus.on("close-source", () => closeSheet());
  measure();
}
