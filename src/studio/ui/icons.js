// One inline icon set: 20 px grid, 1.5 px stroke, `currentColor`.

const PATHS = {
  select: "M5 3.5l10 5-4.2 1.4L9.4 14 5 3.5z",
  hand: "M7 10V5.2a1.2 1.2 0 012.4 0V9m0-4.3V3.8a1.2 1.2 0 012.4 0V9m0-4a1.2 1.2 0 012.4 0v4.5m0-2.3a1.2 1.2 0 012.4 0V12c0 3-2 5-5 5H9.6c-1.6 0-2.6-.8-3.5-2l-2-3a1.2 1.2 0 011.9-1.4L7 12.3V10",
  node: "M5.5 6.5h9a1 1 0 011 1v5a1 1 0 01-1 1h-9a1 1 0 01-1-1v-5a1 1 0 011-1z",
  boundary: "M5 3.5h10A1.5 1.5 0 0116.5 5v10a1.5 1.5 0 01-1.5 1.5H5A1.5 1.5 0 013.5 15V5A1.5 1.5 0 015 3.5z",
  arrow: "M4 10h11m-4-4l4 4-4 4",
  undo: "M7.5 4.5L4 8l3.5 3.5M4 8h7a4.5 4.5 0 010 9H8",
  redo: "M12.5 4.5L16 8l-3.5 3.5M16 8H9a4.5 4.5 0 000 9h3",
  search: "M9 15.5a6.5 6.5 0 100-13 6.5 6.5 0 000 13zM14 14l3.5 3.5",
  issues: "M10 3l7.5 13h-15L10 3zM10 8.5v3.2M10 14v.01",
  outline: "M4 5h12M4 10h8M4 15h10",
  inspect: "M10 17.5a7.5 7.5 0 100-15 7.5 7.5 0 000 15zM10 9v4.5M10 6.5v.01",
  more: "M4.5 10h.01M10 10h.01M15.5 10h.01",
  fit: "M4 7.5V4h3.5M12.5 4H16v3.5M16 12.5V16h-3.5M7.5 16H4v-3.5",
  plus: "M10 4.5v11M4.5 10h11",
  minus: "M4.5 10h11",
  check: "M4.5 10.5l3.5 3.5 7.5-8",
  x: "M5 5l10 10M15 5L5 15",
  sun: "M10 13.5a3.5 3.5 0 100-7 3.5 3.5 0 000 7zM10 2.5v1.5M10 16v1.5M2.5 10H4M16 10h1.5M4.7 4.7l1 1M14.3 14.3l1 1M4.7 15.3l1-1M14.3 5.7l1-1",
  moon: "M16.5 11.5A6.5 6.5 0 018.5 3.5a6.5 6.5 0 108 8z",
  keyboard: "M3.5 5.5h13a1 1 0 011 1v7a1 1 0 01-1 1h-13a1 1 0 01-1-1v-7a1 1 0 011-1zM5.5 8.5h.01M8.5 8.5h.01M11.5 8.5h.01M14.5 8.5h.01M6.5 11.5h7",
  map: "M3.5 5.5l4-1.5 5 1.5 4-1.5v10.5l-4 1.5-5-1.5-4 1.5V5.5zM7.5 4v10.5M12.5 5.5V16",
  code: "M7.5 6L3.5 10l4 4M12.5 6l4 4-4 4",
  chevron: "M7.5 5l5 5-5 5",
  arrows: "M3.5 6.5h8m-3-3l3 3-3 3M16.5 13.5h-8m3-3l-3 3 3 3",
  alert: "M10 6v5M10 14v.01M10 17.5a7.5 7.5 0 100-15 7.5 7.5 0 000 15z",
  download: "M10 3.5v9m-3.5-3.5L10 12.5 13.5 9M4 16h12",
  retry: "M16 10a6 6 0 11-2-4.5M16 3.5v3.5h-3.5",
  pin: "M7 3.5h6l-1 4 2.5 3H5.5L8 7.5l-1-4zM10 10.5v6",
};

const DASHED = new Set(["boundary"]);

/** The icon `name` as an `<svg>` element. */
export function icon(name, size = 20) {
  const el = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  el.setAttribute("viewBox", "0 0 20 20");
  el.setAttribute("width", size);
  el.setAttribute("height", size);
  el.setAttribute("fill", "none");
  el.setAttribute("stroke", "currentColor");
  el.setAttribute("stroke-width", "1.5");
  el.setAttribute("stroke-linecap", "round");
  el.setAttribute("stroke-linejoin", "round");
  el.setAttribute("aria-hidden", "true");
  el.setAttribute("focusable", "false");
  el.classList.add("ico");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", PATHS[name] ?? PATHS.more);
  if (DASHED.has(name)) path.setAttribute("stroke-dasharray", "3 2.2");
  el.append(path);
  return el;
}

export const ICON_NAMES = Object.keys(PATHS);
