// The tool in hand (select, hand, node, boundary, arrow) and the keyboard map.

import { bus, store } from "./api.js";
import { icon } from "./icons.js";
import { h } from "./items.js";

export const TOOLS = { select: "V", hand: "H", node: "N", boundary: "B", arrow: "A" };

const MOD = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? "") ? "\u2318" : "Ctrl";

const SHORTCUTS = [
  ["Find", [[[MOD, "K"], "Command palette"], [["/"], "Search"], [["F"], "Fit everything"], [["+"], "Zoom in"], [["-"], "Zoom out"]]],
  ["Arrows", [[["1"], "Show all arrows"], [["2"], "Focus: problems and the selection"], [["0"], "Hide arrows"]]],
  ["Tools", [[["V"], "Select"], [["H"], "Pan (or hold Space)"], [["N"], "Node: click to place one"], [["B"], "Boundary: drag around nodes"], [["A"], "Arrow: drag between boxes"]]],
  ["Edit", [[[MOD, "Z"], "Undo"], [["Shift", MOD, "Z"], "Redo"], [["Del"], "Delete the selection"], [["Shift", "click"], "Select several"], [["Alt"], "Planned arrow while dropping one"], [["Esc"], "Clear the selection or the tool"]]],
  ["Panes", [[["["], "Outline"], [["]"], "Keep the inspector open"], [["`"], "Source"], [["?"], "This sheet"]]],
];

/** The tool a key picks, or null. */
export function toolForKey(key) {
  const found = Object.entries(TOOLS).find(([, letter]) => letter.toLowerCase() === key.toLowerCase());
  return found ? found[0] : null;
}

export function setTool(tool) {
  store.tool = tool;
  for (const name of Object.keys(TOOLS)) document.getElementById(`tool-${name}`)?.setAttribute("aria-pressed", String(name === tool));
  bus.emit("tool", tool);
}

/** The shortcut overlay. */
export function showShortcuts() {
  const dialog = document.getElementById("dialog");
  dialog.className = "keys";
  const close = h("button", { type: "button", className: "tbtn", "aria-label": "Close" });
  close.append(icon("x", 18));
  close.addEventListener("click", () => dialog.close());
  const groups = SHORTCUTS.map(([title, rows]) =>
    h("section", { className: "keys-group" }, h("h3", { className: "keys-title", textContent: title }),
      ...rows.map(([keys, what]) => h("div", { className: "keys-row" }, h("span", { textContent: what }), h("span", { className: "keys-keys" }, ...keys.map((k) => h("kbd", { textContent: k })))))));
  dialog.replaceChildren(h("div", { className: "dialog-head" }, h("h2", { textContent: "Keyboard shortcuts", tabIndex: -1, autofocus: true }), close), h("div", { className: "keys-grid" }, ...groups));
  dialog.showModal();
  dialog.addEventListener("close", () => (dialog.className = ""), { once: true });
}
