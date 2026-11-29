// The tool in hand (select, hand, node, boundary, arrow) and the keyboard map.

import { bus, store } from "./api.js";
import { h } from "./items.js";

export const TOOLS = { select: "V", hand: "H", node: "N", boundary: "B", arrow: "A" };

const SHORTCUTS = [
  ["Tools", [["V", "Select"], ["H or hold Space", "Pan"], ["N", "Node: click to place one"], ["B", "Boundary: drag around nodes"], ["A", "Arrow: drag from one box to another"]]],
  ["Edit", [["Double-click", "Rename, or add a node on empty space"], ["Delete / Backspace", "Delete the selection"], ["Shift-click or drag a box", "Select several"], ["Drag a node onto a boundary", "Move it there"], ["Alt while dropping an arrow", "Planned arrow"], ["Cmd/Ctrl+Z, Shift+Cmd/Ctrl+Z", "Undo, redo"]]],
  ["View", [["/", "Search"], ["+  -", "Zoom"], ["F", "Fit everything"], ["Ctrl+wheel, pinch", "Zoom at the pointer"], ["[  ]  `", "Outline, inspector pin, source"], ["Esc", "Clear the selection or the tool"], ["?", "This list"]]],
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
  const close = h("button", { type: "button", textContent: "Close" });
  close.addEventListener("click", () => dialog.close());
  const groups = SHORTCUTS.flatMap(([title, rows]) => [
    h("h3", { className: "keys-title", textContent: title }),
    ...rows.map(([keys, what]) => h("div", { className: "keys-row" }, h("kbd", { textContent: keys }), h("span", { textContent: what }))),
  ]);
  dialog.replaceChildren(h("h2", { textContent: "Keyboard" }), ...groups, h("div", { className: "dialog-actions" }, close));
  dialog.showModal();
}
