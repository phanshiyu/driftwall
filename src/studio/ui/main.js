// The page: boots the panes, the toolbar, the keyboard and the poll of the server.

import { allSelected, bus, loadState, parseSel, poll, redo, select, selectionExists, store, toast, undo } from "./api.js";
import { initCanvas } from "./canvas.js";
import { searchItems } from "./geom.js";
import { initInspector } from "./inspector.js";
import { h } from "./items.js";
import { initMobile, measure, toggleSheet } from "./mobile.js";
import { initNavigator, showTab } from "./navigator.js";
import { classify, focusReview, renderBanner } from "./review.js";
import { initSource } from "./source.js";
import { setTool, showShortcuts, TOOLS, toolForKey } from "./tools.js";
import { initWidgets } from "./widgets.js";

const $ = (id) => document.getElementById(id);
const POLL_MS = 1500;

function renderToolbar() {
  const { state } = store;
  $("repo").textContent = state.contract_path;
  const { errors = 0, warnings = 0 } = state.lint.summary ?? {};
  const chip = (cls, text, title, go) => () => {
    const b = h("button", { type: "button", className: `badge ${cls}`, textContent: text, title });
    b.addEventListener("click", go);
    return b;
  };
  const makers = [];
  const issues = () => pane("nav", true, "issues");
  if (errors) makers.push(chip("bad", `${errors} error${errors === 1 ? "" : "s"}`, "Show the issues", issues));
  if (warnings) makers.push(chip("warn", `${warnings} warning${warnings === 1 ? "" : "s"}`, "Show the issues", issues));
  if (state.parse_error || state.scan_error) makers.push(chip("bad", state.parse_error ? "parse error" : "scan error", "Open the source", () => pane("source-pane", true)));
  $("m-repo").textContent = state.contract_path;
  $("badges").replaceChildren(...makers.map((m) => m()));
  $("m-badges").replaceChildren(...makers.map((m) => m()));
  $("undo").disabled = !store.history.canUndo;
  $("redo").disabled = !store.history.canRedo;
}

const PANE_BUTTON = { nav: "toggle-nav", "source-pane": "toggle-source" };

/** Shows or hides the outline or the source pane. */
function pane(id, force, tab) {
  if (store.mobile) {
    if (tab) showTab(tab);
    return toggleSheet(id === "nav" ? "nav" : "source", force);
  }
  const el = $(id);
  el.hidden = force === undefined ? !el.hidden : !force;
  $(PANE_BUTTON[id]).setAttribute("aria-pressed", String(!el.hidden));
  if (tab) showTab(tab);
}

function pin() {
  store.pinned = !store.pinned;
  $("toggle-inspector").setAttribute("aria-pressed", String(store.pinned));
  bus.emit("pin");
}

function onState() {
  const review = store.state.review;
  store.diff = review ? classify(review.original_outline, store.state.outline) : null;
  renderToolbar();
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

function menu(show) {
  const el = $("menu-pop");
  el.hidden = show === undefined ? !el.hidden : !show;
  for (const id of ["menu-btn", "m-menu"]) $(id).setAttribute("aria-expanded", String(!el.hidden));
  // why: on a phone, focusing the search opens the keyboard; it opens on a tap on the field instead.
  if (!el.hidden && show !== undefined && !store.mobile) $("search").focus();
}

function initToolbar() {
  const flags = store.flags;
  for (const name of ["test", "planned", "meters", "all"]) {
    const button = $(`flag-${name}`);
    button.setAttribute("aria-pressed", String(flags[name]));
    button.addEventListener("click", () => {
      flags[name] = !flags[name];
      button.setAttribute("aria-pressed", String(flags[name]));
      bus.emit("flags");
    });
  }
  for (const name of Object.keys(TOOLS)) $(`tool-${name}`).addEventListener("click", () => setTool(name));
  $("fit").addEventListener("click", () => bus.emit("fit"));
  $("zoom-in").addEventListener("click", () => bus.emit("zoom-by", 1.4));
  $("zoom-out").addEventListener("click", () => bus.emit("zoom-by", 1 / 1.4));
  $("undo").addEventListener("click", undo);
  $("redo").addEventListener("click", redo);
  $("toggle-nav").addEventListener("click", () => {
    if (store.mobile) menu(false);
    pane("nav");
  });
  $("toggle-inspector").addEventListener("click", pin);
  $("toggle-source").addEventListener("click", () => {
    if (store.mobile) menu(false);
    pane("source-pane");
  });
  $("show-keys").addEventListener("click", () => {
    menu(false);
    showShortcuts();
  });
  $("menu-btn").addEventListener("click", () => menu());
  $("m-menu").addEventListener("click", () => menu());
  bus.on("menu-close", () => menu(false));
  window.addEventListener("pointerdown", (e) => {
    if (!$("menu-pop").hidden && !e.target.closest("#menu-pop, #menu-btn, #m-menu")) menu(false);
  });
  bus.on("view", (info) => {
    if (store.finished) return;
    $("zoom").textContent = `${Math.round(info.view.k * 100)}%`;
    $("zoom").title = `Level ${info.level}`;
  });
  bus.on("state", () => {
    $("undo").disabled = !store.history.canUndo;
    $("redo").disabled = !store.history.canRedo;
  });
}

function initSearch() {
  const input = $("search");
  const list = $("search-results");
  let results = [];
  let at = 0;
  const close = () => {
    list.hidden = true;
    input.setAttribute("aria-expanded", "false");
  };
  const go = (item) => {
    close();
    input.value = "";
    input.blur();
    menu(false);
    select({ kind: item.type, id: item.id }, { fly: true });
  };
  const mark = () => [...list.children].forEach((c, i) => c.setAttribute("aria-selected", String(i === at)));
  const paint = () => {
    results = searchItems(store.model.search, input.value);
    at = 0;
    list.replaceChildren(
      ...results.map((r, i) => {
        const row = h("button", { type: "button", role: "option", className: "result", id: `result-${i}` }, h("strong", { textContent: r.id }), h("span", { className: "muted", textContent: r.label && r.label !== r.id ? r.label : r.type === "node" ? "node" : "boundary" }));
        row.addEventListener("pointerdown", (e) => {
          e.preventDefault();
          go(r);
        });
        return row;
      }),
    );
    list.hidden = !input.value || !results.length;
    input.setAttribute("aria-expanded", String(!list.hidden));
    mark();
  };
  input.addEventListener("input", paint);
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      at = (at + (e.key === "ArrowDown" ? 1 : -1) + results.length) % Math.max(1, results.length);
      mark();
    }
    if (e.key === "Enter" && results[at]) go(results[at]);
    if (e.key === "Escape") {
      input.value = "";
      close();
      input.blur();
      menu(false);
    }
  });
}

const typing = (target) => target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

function initKeys() {
  window.addEventListener("keyup", (e) => e.key === " " && bus.emit("space", false));
  window.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === "s") {
      e.preventDefault();
      bus.emit("save-source");
      return;
    }
    if (typing(e.target) || document.querySelector("dialog[open]")) return;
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
    } else if (e.key === "/") {
      e.preventDefault();
      menu(true);
    } else if (e.key === "?") showShortcuts();
    else if (e.key === "+" || e.key === "=") bus.emit("zoom-by", 1.4);
    else if (e.key === "-" || e.key === "_") bus.emit("zoom-by", 1 / 1.4);
    else if (e.key.toLowerCase() === "f") bus.emit("fit");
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

async function boot() {
  bus.on("state", onState);
  initMobile();
  initCanvas($("canvas"));
  initToolbar();
  initSearch();
  initKeys();
  initNavigator();
  initInspector();
  initSource();
  initWidgets();
  setTool("select");
  store.sel = parseSel(new URLSearchParams(location.hash.slice(1)).get("sel") ?? "");
  const ok = await loadState().catch((error) => {
    console.error(error);
    return false;
  });
  if (!ok) return toast("could not load the state: is the token in the address?", "error");
  document.body.classList.add("ready");
  setInterval(() => {
    poll().catch(() => {
      if (store.finished) return;
      store.finished = true;
      toast("the studio has stopped", "error");
    });
  }, POLL_MS);
}

boot();
