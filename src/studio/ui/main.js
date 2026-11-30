// The page: boots the panes, the bars, the keyboard and the poll of the server.

import { allSelected, bus, call, loadState, parseSel, poll, reconnect, redo, select, selectionExists, store, toast, undo } from "./api.js";
import * as canvas from "./canvas.js";
import { healthSummary } from "./fixes.js";
import { icon } from "./icons.js";
import { initInspector } from "./inspector.js";
import { h } from "./items.js";
import { initMobile, measure, toggleSheet } from "./mobile.js";
import { initNavigator, showTab } from "./navigator.js";
import { closePalette, initPalette, openPalette, paletteOpen } from "./palette.js";
import { classify, focusReview, renderBanner } from "./review.js";
import { initSource, revealLine } from "./source.js";
import { setTool, showShortcuts, TOOLS, toolForKey } from "./tools.js";
import { initWidgets } from "./widgets.js";

const $ = (id) => document.getElementById(id);
const POLL_MS = 1500;
const MAC = /Mac|iPhone|iPad/.test(navigator.platform);
const MOD = MAC ? "⌘" : "Ctrl";

const remember = (key, value) => {
  try {
    if (value === undefined) return localStorage.getItem(key);
    localStorage.setItem(key, value);
  } catch {
    return null;
  }
};

/* ---- theme and arrows mode ---- */

const dark = () => (document.documentElement.dataset.theme ? document.documentElement.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches);

function paintTheme() {
  const slot = $("theme").firstElementChild;
  slot.replaceChildren(icon(dark() ? "sun" : "moon"));
  document.querySelector('meta[name="theme-color"]').content = dark() ? "#0f1115" : "#ffffff";
  bus.emit("theme");
}

function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  remember("dw-theme", theme);
  paintTheme();
}

const toggleTheme = () => setTheme(dark() ? "light" : "dark");

const ARROW_MODES = [["focus", "Focus", "2"], ["all", "All", "1"], ["none", "None", "0"]];

function setArrows(mode) {
  store.arrows = mode;
  remember("dw-arrows", mode);
  store.flags.all = mode === "all";
  canvas.setArrowMode(mode);
  for (const b of document.querySelectorAll("[data-arrow-mode]")) b.setAttribute("aria-pressed", String(b.dataset.arrowMode === mode));
}

/* ---- popovers ---- */

let openPop = null;

function closePop() {
  if (!openPop) return;
  openPop.el.hidden = true;
  openPop.button.setAttribute("aria-expanded", "false");
  openPop = null;
}

function showPop(button, el, build) {
  if (openPop?.el === el) return closePop();
  closePop();
  build();
  el.hidden = false;
  button.setAttribute("aria-expanded", "true");
  openPop = { el, button };
  const r = button.getBoundingClientRect();
  if (!store.mobile) {
    el.style.top = `${r.bottom + 8}px`;
    el.style.right = `${Math.max(8, window.innerWidth - r.right)}px`;
  } else {
    el.style.top = "";
    el.style.right = "";
  }
  el.querySelector("button, input")?.focus({ preventScroll: true });
}

function segmented() {
  const wrap = h("div", { className: "segmented", role: "group", "aria-label": "Arrows" });
  for (const [mode, label, key] of ARROW_MODES) {
    const b = h("button", { type: "button", "data-arrow-mode": mode, "aria-pressed": String(store.arrows === mode), title: `${label}  ${key}` }, h("span", { textContent: label }));
    b.addEventListener("click", () => setArrows(mode));
    wrap.append(b);
  }
  return wrap;
}

function toggleRow(label, key) {
  const b = h("button", { type: "button", className: "switch-row", role: "switch", "aria-checked": String(store.flags[key]) }, h("span", { textContent: label }), h("span", { className: "switch" }));
  b.addEventListener("click", () => {
    store.flags[key] = !store.flags[key];
    b.setAttribute("aria-checked", String(store.flags[key]));
    bus.emit("flags");
  });
  return b;
}

function buildArrows() {
  $("arrows-pop").replaceChildren(
    h("div", { className: "pop-title", textContent: "Arrows" }), segmented(),
    h("p", { className: "pop-hint", textContent: "Focus draws problems and the arrows of the selection. All draws every arrow, faint." }),
    h("div", { className: "pop-rule" }), h("div", { className: "pop-title", textContent: "Show" }),
    toggleRow("Test arrows", "test"), toggleRow("Planned arrows", "planned"), toggleRow("Budget meters", "meters"));
}

function item(name, label, run, kbd) {
  const b = h("button", { type: "button", className: "menu-item" }, icon(name, 18), h("span", { textContent: label }), kbd ? h("kbd", { textContent: kbd }) : "");
  b.addEventListener("click", () => {
    closePop();
    run();
  });
  return b;
}

async function exportSvg() {
  const r = await call("svg");
  if (!r.ok) return toast("could not export the drawing", "error");
  const url = URL.createObjectURL(new Blob([r.data], { type: "image/svg+xml" }));
  h("a", { href: url, download: "architecture.svg" }).click();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

function buildMenu() {
  const phone = store.mobile;
  const parts = [];
  if (phone) {
    const tools = h("div", { className: "tool-grid", role: "group", "aria-label": "Tools" });
    for (const [name, label, glyph] of [["select", "Select", "select"], ["hand", "Pan", "hand"], ["node", "Node", "node"], ["boundary", "Boundary", "boundary"], ["arrow", "Arrow", "arrow"]]) {
      const b = h("button", { type: "button", "aria-pressed": String(store.tool === name) }, icon(glyph, 20), h("span", { textContent: label }));
      b.addEventListener("click", () => {
        closePop();
        setTool(name);
      });
      tools.append(b);
    }
    if (store.state?.review) {
      parts.push(item("search", "Search", () => openPalette()), item("issues", "Issues", () => pane("nav", true, "issues")), item("outline", "Outline", () => pane("nav", true, "outline")));
      const undoItem = item("undo", "Undo", undo);
      undoItem.disabled = !store.history.canUndo;
      parts.push(undoItem, h("div", { className: "pop-rule" }));
    }
    parts.push(h("div", { className: "pop-title", textContent: "Tools" }), tools, h("div", { className: "pop-title", textContent: "Arrows" }), segmented(), h("div", { className: "pop-rule" }));
    parts.push(item(dark() ? "sun" : "moon", dark() ? "Light theme" : "Dark theme", toggleTheme));
    const redoItem = item("redo", "Redo", redo);
    redoItem.disabled = !store.history.canRedo;
    parts.push(redoItem);
  } else {
    parts.push(item("outline", "Outline and issues", () => pane("nav"), "["));
    parts.push(item("inspect", store.pinned ? "Let the inspector close" : "Keep the inspector open", pin, "]"));
  }
  parts.push(item("code", "Source", () => pane("source-pane"), "`"), item("download", "Export SVG", exportSvg), item("keyboard", "Keyboard shortcuts", showShortcuts, "?"));
  $("menu-pop").replaceChildren(...parts);
}

/* ---- chrome that follows the state ---- */

function renderChrome() {
  const { state } = store;
  const health = healthSummary(state);
  $("repo").textContent = state.contract_path;
  $("health").className = `health ${health.level}`;
  $("health-text").textContent = health.label;
  $("health-sub").textContent = health.sub ? `· ${health.sub}` : "";
  $("health").setAttribute("aria-label", `${[health.label, health.sub].filter(Boolean).join(", ")}. Show issues`);
  $("m-issues").querySelector(".badge-count")?.remove();
  if (health.count) $("m-issues").firstElementChild.append(h("span", { className: `badge-count ${health.level}`, textContent: String(health.count) }));
  for (const id of ["undo", "m-undo"]) $(id).disabled = !store.history.canUndo;
  $("redo").disabled = !store.history.canRedo;
  renderProblemBanner();
}

function renderProblemBanner() {
  if (store.down || !store.state) return;
  const { parse_error: parse, scan_error: scan } = store.state;
  const banner = $("banner");
  banner.hidden = !(parse || scan);
  document.body.classList.toggle("has-banner", !banner.hidden);
  if (banner.hidden) return;
  const open = h("button", { type: "button", className: "banner-btn", textContent: parse?.line > 0 ? `Open line ${parse.line}` : "Open source" });
  open.addEventListener("click", () => {
    pane("source-pane", true);
    if (parse?.line > 0) revealLine(parse.line);
  });
  banner.className = "banner bad";
  banner.replaceChildren(icon("alert", 18), h("span", { className: "banner-text" }, h("strong", { textContent: parse ? "The contract does not parse" : "The scan failed" }), h("span", { textContent: parse ? `${parse.line > 0 ? `Line ${parse.line}: ` : ""}${parse.message.replace(/^line \d+:\s*/i, "")}. Showing the last good drawing.` : String(scan) })), open);
}

function showDown(down) {
  store.down = down;
  const banner = $("banner");
  document.body.classList.toggle("server-down", down);
  if (!down) return renderProblemBanner();
  const retry = h("button", { type: "button", className: "banner-btn", textContent: "Retry" });
  retry.addEventListener("click", async () => {
    const found = await reconnect().catch(() => "unreachable");
    if (found === "ok") showDown(false);
    else if (found === "reload") location.reload();
    else toast(found === "refused" ? "the studio restarted: open its new address" : "still not reachable", "error");
  });
  banner.hidden = false;
  banner.className = "banner bad";
  document.body.classList.add("has-banner");
  banner.replaceChildren(icon("alert", 18), h("span", { className: "banner-text" }, h("strong", { textContent: "Studio stopped" }), h("span", {}, "Run ", h("code", { textContent: "driftwall studio" }), " again, then retry.")), retry);
}

const PANE_BUTTON = { nav: "toggle-nav" };

/** Shows or hides the outline or the source pane. */
function pane(id, force, tab) {
  if (store.mobile) {
    if (tab) showTab(tab);
    return toggleSheet(id === "nav" ? "nav" : "source", force);
  }
  const el = $(id);
  el.hidden = force === undefined ? !el.hidden : !force;
  if (PANE_BUTTON[id]) $(PANE_BUTTON[id])?.setAttribute("aria-pressed", String(!el.hidden));
  if (tab) showTab(tab);
}

function pin() {
  store.pinned = !store.pinned;
  bus.emit("pin");
}

function onState() {
  const review = store.state.review;
  store.diff = review ? classify(review.original_outline, store.state.outline) : null;
  renderChrome();
  renderBanner();
  measure();
  if (store.sel && !selectionExists(store.sel)) select(null);
  else if (store.extra.some((c) => !selectionExists(c))) select(store.sel);
  if (review) {
    if (!store.reviewOpened) {
      store.reviewOpened = true;
      if (store.mobile) showTab("changes");
      else pane("nav", true, "changes");
    }
    focusReview();
  }
  bus.emit("review-paint");
}

/* ---- palette actions ---- */

function actions() {
  const act = (title, sub, run, shortcut) => ({ kind: "action", title, sub, run, shortcut });
  const mode = (m, label, key) => act(`Arrows: ${label}`, "view", () => setArrows(m), key);
  return [
    act("Add node", "tool", () => setTool("node"), "N"),
    act("Add boundary", "tool", () => setTool("boundary"), "B"),
    act("Draw arrow", "tool", () => setTool("arrow"), "A"),
    mode("focus", "focus", "2"),
    mode("all", "show all", "1"),
    mode("none", "hide", "0"),
    act("Fit everything", "view", () => bus.emit("fit"), "F"),
    act(dark() ? "Switch to light theme" : "Switch to dark theme", "view", toggleTheme),
    act("Show issues", "panel", () => pane("nav", true, "issues")),
    act("Show outline", "panel", () => pane("nav", true, "outline"), "["),
    act("Show source", "panel", () => pane("source-pane", true), "`"),
    act("Export SVG", "file", exportSvg),
    act("Keyboard shortcuts", "help", showShortcuts, "?"),
  ];
}

/* ---- wiring ---- */

function initBars() {
  for (const slot of document.querySelectorAll(".ico-slot")) slot.replaceChildren(icon(slot.dataset.icon, Number(slot.dataset.size ?? 20)));
  $("search-kbd").textContent = `${MOD} K`;
  for (const name of Object.keys(TOOLS)) $(`tool-${name}`).addEventListener("click", () => setTool(name));
  $("fit").addEventListener("click", () => bus.emit("fit"));
  $("zoom-in").addEventListener("click", () => bus.emit("zoom-by", 1.4));
  $("zoom-out").addEventListener("click", () => bus.emit("zoom-by", 1 / 1.4));
  $("undo").addEventListener("click", undo);
  $("redo").addEventListener("click", redo);
  $("theme").addEventListener("click", toggleTheme);
  $("search-btn").addEventListener("click", () => openPalette());
  $("health").addEventListener("click", () => pane("nav", true, "issues"));
  $("arrows-btn").addEventListener("click", () => showPop($("arrows-btn"), $("arrows-pop"), buildArrows));
  $("menu-btn").addEventListener("click", () => showPop($("menu-btn"), $("menu-pop"), buildMenu));
  $("src-close").addEventListener("click", () => pane("source-pane", false));
  bus.on("close-source", () => pane("source-pane", false));
  bus.on("menu-close", closePop);
  window.addEventListener("pointerdown", (e) => {
    if (openPop && !e.target.closest(".popover, #arrows-btn, #menu-btn")) closePop();
  });
  window.addEventListener("resize", closePop);
  bus.on("view", (info) => {
    if (store.finished) return;
    $("zoom").textContent = `${Math.round(info.view.k * 100)}%`;
    $("zoom").title = `Level ${info.level}`;
  });
  bus.on("state", () => {
    $("undo").disabled = !store.history.canUndo;
    $("redo").disabled = !store.history.canRedo;
  });
  bus.on("tool", () => {
    if (store.mobile) closePop();
  });
  const saved = remember("dw-theme");
  if (saved === "light" || saved === "dark") document.documentElement.dataset.theme = saved;
  paintTheme();
  const mode = remember("dw-arrows");
  setArrows(["focus", "all", "none"].includes(mode) ? mode : "focus");
}

const typing = (target) => target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

function initKeys() {
  window.addEventListener("keyup", (e) => e.key === " " && bus.emit("space", false));
  window.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (e.key === "Escape" && openPop) {
      e.preventDefault();
      const { button } = openPop;
      closePop();
      button.focus();
      return;
    }
    if (mod && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (document.querySelector("dialog[open]")) return;
      return paletteOpen() ? closePalette() : openPalette();
    }
    if (mod && e.key.toLowerCase() === "s") {
      e.preventDefault();
      bus.emit("save-source");
      return;
    }
    if (typing(e.target) || document.querySelector("dialog[open]") || paletteOpen()) return;
    if (mod && e.key.toLowerCase() === "z") {
      e.preventDefault();
      (e.shiftKey ? redo : undo)();
    } else if (mod && e.key.toLowerCase() === "y") {
      e.preventDefault();
      redo();
    } else if (mod || e.altKey) return;
    else if (e.key === " " && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      bus.emit("space", true);
    } else if (e.key === "/" && !store.mobile) {
      e.preventDefault();
      openPalette();
    } else if (e.key === "?") showShortcuts();
    else if (e.key === "+" || e.key === "=") bus.emit("zoom-by", 1.4);
    else if (e.key === "-" || e.key === "_") bus.emit("zoom-by", 1 / 1.4);
    else if (e.key.toLowerCase() === "f") bus.emit("fit");
    else if (e.key === "1") setArrows("all");
    else if (e.key === "2") setArrows("focus");
    else if (e.key === "0") setArrows("none");
    else if (toolForKey(e.key)) setTool(toolForKey(e.key));
    else if (e.key === "Escape") {
      if (store.tool !== "select") setTool("select");
      else select(null);
    } else if (e.key === "Delete" || e.key === "Backspace") {
      if (allSelected().length) {
        e.preventDefault();
        bus.emit("delete-selection");
      }
    } else if (e.key === "[") pane("nav");
    else if (e.key === "]") pin();
    else if (e.key === "`") pane("source-pane");
  });
}

function skeleton() {
  const tiles = [[4, 8, 30, 36], [38, 8, 26, 22], [68, 8, 28, 22], [38, 34, 58, 20], [4, 48, 30, 18], [38, 58, 28, 30], [70, 58, 26, 30]];
  $("skeleton").replaceChildren(...tiles.map(([x, y, w, hh]) => h("div", { className: "sk-tile", style: `left:${x}%;top:${y}%;width:${w}%;height:${hh}%` })));
}

function ready() {
  document.body.classList.add("ready");
  const sk = $("skeleton");
  sk.classList.add("done");
  setTimeout(() => sk.remove(), 400);
}

async function boot() {
  skeleton();
  bus.on("state", onState);
  initMobile();
  initCanvas();
  initBars();
  initPalette(actions);
  initKeys();
  initNavigator();
  initInspector();
  initSource();
  initWidgets();
  setTool("select");
  store.sel = parseSel(new URLSearchParams(location.hash.slice(1)).get("sel") ?? "");
  const load = () =>
    loadState().catch((error) => {
      console.error(error);
      return false;
    });
  let ok = await load();
  if (store.building) $("skeleton").dataset.note = "Scanning the repository";
  while (store.building) {
    await new Promise((resolve) => setTimeout(resolve, 400));
    ok = await load();
  }
  if (!ok) {
    ready();
    if ((await call("version")).status === 0) return showDown(true);
    return toast("could not load the state: is the token in the address?", "error");
  }
  ready();
  if (!store.mobile && !store.state.review) pane("nav", true, "outline");
  let misses = 0;
  setInterval(() => {
    if (store.finished) return;
    poll().then(
      () => {
        if (misses >= 2) showDown(false);
        misses = 0;
      },
      () => {
        misses += 1;
        if (misses === 2) showDown(true);
      },
    );
  }, POLL_MS);
}

function initCanvas() {
  canvas.initCanvas($("canvas"));
}

boot();
