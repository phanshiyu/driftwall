// The inspector: the selected node, boundary or edge, as a docked panel (a sheet on a phone).

import { allSelected, applyEdit, bus, declaredEdge, nodeInfo, select, store } from "./api.js";
import { composeBudget, composeList, directiveOp, directiveValue, METERS, parseBudget, parseList } from "./directive.js";
import { edgeMembers } from "./edges.js";
import { groupIssues, layerChains } from "./fixes.js";
import { locateViolation, plural } from "./geom.js";
import { icon } from "./icons.js";
import { h } from "./items.js";
import { issueCard } from "./navigator.js";

const KINDS = [
  ["implemented", "Solid"],
  ["planned", "Planned"],
  ["test", "Test"],
  ["type", "Type"],
];

const send = (ops) => applyEdit(ops);
const open = new Map();

/** Splits `title: description` on the first colon. */
const split = (label, id) => {
  const at = (label ?? "").indexOf(": ");
  return at < 0 ? { title: label || id, text: "" } : { title: label.slice(0, at), text: label.slice(at + 2) };
};

/** Text that turns into an input on click. Enter saves, Esc cancels. */
function editable(value, placeholder, onSave, className = "") {
  const text = h("button", { type: "button", className: `editable ${className}${value ? "" : " empty"}`, textContent: value || placeholder, title: "Click to edit" });
  text.addEventListener("click", () => {
    const input = h("textarea", { className: `editing ${className}`, rows: 2, value, placeholder, spellcheck: false, "aria-label": placeholder });
    let done = false;
    const finish = (save) => {
      if (done) return;
      done = true;
      if (save && input.value.trim() !== value) {
        // why: a refused save leaves the field open and live, with what was typed, for another try.
        Promise.resolve(onSave(input.value.trim())).then((result) => {
          if (result?.ok !== false) return;
          done = false;
          input.focus();
        });
      } else input.replaceWith(text);
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        finish(true);
      } else if (e.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
    text.replaceWith(input);
    input.focus();
    input.select();
  });
  return text;
}

function section(title, children, { count, fold, key } = {}) {
  if (fold) {
    const el = h("details", { className: "pane-section fold" }, h("summary", {}, icon("chevron", 14), h("span", { textContent: title }), count !== undefined ? h("span", { className: "count", textContent: String(count) }) : ""), ...children);
    el.open = open.get(key) ?? false;
    el.addEventListener("toggle", () => open.set(key, el.open));
    return el;
  }
  return h("section", { className: "pane-section" }, h("h3", {}, h("span", { textContent: title }), count !== undefined ? h("span", { className: "count", textContent: String(count) }) : ""), ...children);
}

const goTo = (sel) => select(sel, { fly: true });

function row(id, note, sel, extra = "") {
  const b = h("button", { type: "button", className: "ref-row" }, h("span", { className: "ref-id", textContent: id }), extra, h("span", { className: "ref-note", textContent: note }));
  b.addEventListener("click", () => goTo(sel));
  return b;
}

function health(sel, own) {
  const { state, model } = store;
  const mine = state.lint.violations.filter((v) => {
    const at = locateViolation(model, state, v);
    return at && at.kind === sel.kind && (sel.kind === "edge" ? at.from === sel.from && at.to === sel.to : at.id === sel.id);
  });
  const errors = mine.filter((v) => v.severity === "error").length;
  const level = errors ? "bad" : mine.length ? "warn" : "ok";
  const label = errors ? plural(errors, "problem") : mine.length ? plural(mine.length, "warning") : "Clean";
  return { mine, chip: h("span", { className: `health ${level}`, title: own }, h("span", { className: "health-dot" }), label) };
}

function header(kind, id, decl, sel) {
  const { title, text } = split(decl.label, id);
  const { chip, mine } = health(sel, "Findings on this item");
  const save = (value) => {
    const label = value ? `${title}: ${value}` : decl.label ? title : "";
    if (label !== (decl.label ?? "")) return send([{ op: "set_label", id, ...(label ? { label } : {}) }]);
    return renderInspector();
  };
  return {
    mine,
    nodes: [
      h("div", { className: "ins-head" },
        h("div", { className: "ins-top" }, h("span", { className: "kind-chip", textContent: kind }), chip),
        h("h2", { className: "ins-title", textContent: title }),
        editable(text, "Add a description", save, "ins-desc")),
    ],
  };
}

function findings(mine) {
  if (!mine.length) return "";
  const issues = groupIssues(mine, store.state.outline);
  const errors = mine.some((v) => v.severity === "error");
  const warnings = mine.some((v) => v.severity !== "error");
  return section(errors && warnings ? "Issues" : errors ? "Problems" : "Warnings", issues.map(issueCard), { count: issues.length });
}

function uses(id) {
  const { outline, brief } = store.state;
  const count = (from, to) => brief.edges.find((e) => e.from === from && e.to === to)?.realised ?? 0;
  const line = (e, other) => {
    const n = count(e.from, e.to);
    const note = e.kind === "planned" && !n ? "planned" : n ? String(n) : "declared";
    return row(other, note, { kind: store.model.nodes.has(other) ? "node" : "container", id: other });
  };
  const out = outline.edges.filter((e) => e.from === id);
  const into = outline.edges.filter((e) => e.to === id);
  const none = () => h("p", { className: "muted small", textContent: "None" });
  return [
    section("Uses", out.length ? [h("div", { className: "refs" }, ...out.map((e) => line(e, e.to)))] : [none()], { count: out.length }),
    section("Used by", into.length ? [h("div", { className: "refs" }, ...into.map((e) => line(e, e.from)))] : [none()], { count: into.length }),
  ];
}

const adding = new Set();

function budgets(id) {
  const { outline } = store.state;
  const current = parseBudget(directiveValue(outline, "budget", id) ?? "");
  const brief = store.model.brief.get(id);
  const actualOf = (name) => brief?.budget?.[name.replace("-", "_")]?.actual ?? brief?.budget?.[name]?.actual ?? (name === "files" ? brief?.files : undefined);
  const shown = METERS.filter((name) => current[name] !== undefined || adding.has(`${id}:${name}`));
  const rows = shown.map((name) => {
    const actual = actualOf(name);
    const limit = current[name];
    const share = limit > 0 && actual !== undefined ? actual / limit : 0;
    const input = h("input", { type: "number", min: 0, inputMode: "numeric", value: limit ?? "", placeholder: "limit", "aria-label": `${name} limit`, className: "limit" });
    input.addEventListener("change", () => {
      const next = { ...current };
      if (input.value === "") delete next[name];
      else next[name] = Math.max(0, Math.floor(Number(input.value)));
      adding.delete(`${id}:${name}`);
      send([directiveOp("budget", id, composeBudget(next))]);
    });
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") input.blur();
    });
    const bar = h("span", { className: "meter", role: "img", "aria-label": limit ? `${actual ?? 0} of ${limit}` : "no limit" }, h("span", { className: `fill ${share > 1 ? "red" : share >= 0.85 ? "amber" : ""}`, style: `width:${Math.min(1, share) * 100}%` }));
    return h("div", { className: "budget-row" }, h("span", { className: "bname", textContent: name }), bar, h("span", { className: "bnum" }, h("span", { className: "actual", textContent: actual === undefined ? "\u2013" : String(actual) }), " / ", input));
  });
  const rest = METERS.filter((name) => !shown.includes(name));
  if (rest.length) {
    const pick = h("select", { className: "add-limit", "aria-label": "Add a limit" }, h("option", { value: "", textContent: rows.length ? "Add another limit\u2026" : "Add a limit\u2026" }), ...rest.map((name) => h("option", { value: name, textContent: name })));
    pick.addEventListener("change", () => {
      adding.add(`${id}:${pick.value}`);
      renderInspector();
      document.querySelector(`[aria-label="${pick.value} limit"]`)?.focus();
    });
    rows.push(pick);
  }
  return section("Budgets", rows);
}

function chips(items, here) {
  return h("div", { className: "chips" }, ...items.map((t) => h("span", { className: `chip${t === here ? " here" : ""}`, textContent: t })));
}

function rules(id, kind, sel) {
  const { outline } = store.state;
  const parts = [];
  const orders = store.state.brief.rules?.order ?? [];
  const chain = [];
  for (let at = sel.kind === "node" ? store.model.nodes.get(id)?.parent : id; at; at = store.model.containers.get(at)?.parent ?? null) chain.push(at);
  for (const { layers, open } of layerChains(orders, store.state.brief.rules?.open_order)) {
    const mine = layers.find((l) => chain.includes(l));
    if (!mine) continue;
    parts.push(h("div", { className: "rule" }, h("span", { className: "rule-name" }, "Layers", open ? h("small", { textContent: "open" }) : ""),
      h("ol", { className: "layers" }, ...layers.map((l) => h("li", { className: l === mine ? "here" : "", textContent: l }))),
      h("span", { className: "rule-note", textContent: open ? "Open: a layer may use any layer below it without an arrow." : "Each use between layers needs an arrow, and none may point up." })));
  }
  for (const [name, label] of [["map", "Map"], ["packages", "Packages"], ["exports", "Exports"]]) {
    if (kind !== "node") break;
    const value = directiveValue(outline, name, id);
    const list = parseList(value ?? "");
    const edit = h("button", { type: "button", className: "text-btn", textContent: value === null ? "Add" : "Edit" });
    const line = h("div", { className: "rule flat" }, h("span", { className: "rule-name", textContent: label }), list.length ? chips(list) : h("span", { className: "muted small", textContent: value === null ? "not set" : "none" }), edit);
    edit.addEventListener("click", () => {
      const input = h("input", { type: "text", value: list.join(", "), spellcheck: false, "aria-label": `${label}, comma separated`, className: "wide" });
      let done = false;
      const finish = (save) => {
        if (done) return;
        done = true;
        if (save && input.value.trim() !== list.join(", ")) send([directiveOp(name, id, composeList(parseList(input.value)))]);
        renderInspector();
      };
      input.addEventListener("keydown", (e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(true);
        if (e.key === "Escape") finish(false);
      });
      input.addEventListener("blur", () => finish(true));
      line.replaceChildren(h("span", { className: "rule-name", textContent: label }), input);
      input.focus();
    });
    parts.push(line);
  }
  return parts.length ? section("Rules", parts) : "";
}

function lazy(id, key, title, fill) {
  const body = h("div", { className: "lazy" }, h("span", { className: "muted small", textContent: "Loading…" }));
  const el = section(title, [body], { fold: true, key: `${key}:${title}` });
  const load = () => {
    if (body.dataset.loaded) return;
    body.dataset.loaded = "1";
    nodeInfo(id).then((info) => {
      const items = info ? fill(info) : [];
      el.querySelector("summary").append(h("span", { className: "count", textContent: String(items.length) }));
      body.replaceChildren(...(items.length ? items : [h("span", { className: "muted small", textContent: "None" })]));
    });
  };
  el.addEventListener("toggle", () => el.open && load());
  if (el.open) load();
  return el;
}

function nodeView(id) {
  const { model } = store;
  const decl = model.decl.get(id);
  const head = header("Node", id, decl, { kind: "node", id });
  const brief = model.brief.get(id);
  const layer = brief?.layer;
  return [
    ...head.nodes,
    h("p", { className: "ins-meta", textContent: `${plural(model.nodes.get(id).files, "file")}${layer ? ` · layer ${layer.rank} of ${layer.of} in ${layer.boundary}` : ""}` }),
    findings(head.mine),
    ...uses(id),
    budgets(id),
    rules(id, "node", { kind: "node", id }),
    lazy(id, id, "Files", (info) => info.files.map((f) => h("code", { className: "path", textContent: f }))),
    lazy(id, id, "Packages", (info) => (brief?.packages ?? info.node?.packages ?? []).map((p) => h("div", { className: "pkg" }, h("code", { textContent: p.name }), h("span", { className: "muted small", textContent: p.kind === "third-party" ? `${p.count}` : p.kind })))),
    placement(id, decl),
  ];
}

function placement(id, decl) {
  const model = store.model;
  const banned = new Set();
  const walk = (b) => {
    banned.add(b);
    for (const c of model.atlas.containers) if (c.parent === b) walk(c.id);
  };
  if (model.containers.has(id)) walk(id);
  const parent = h("select", { "aria-label": "Boundary" }, h("option", { value: "", textContent: "(top level)" }), ...model.atlas.containers.filter((c) => !banned.has(c.id)).map((c) => h("option", { value: c.id, textContent: c.id })));
  parent.value = decl.parent ?? "";
  parent.addEventListener("change", () => send([{ op: "move_node", id, ...(parent.value ? { parent: parent.value } : {}) }]));
  return model.nodes.has(id) ? section("Placement", [h("label", { className: "field" }, h("span", { className: "field-name", textContent: "Boundary" }), parent)], { fold: true, key: "placement" }) : "";
}

function containerView(id) {
  const { model } = store;
  const decl = model.decl.get(id);
  const head = header("Boundary", id, decl, { kind: "container", id });
  const kids = [...model.nodes.values(), ...model.containers.values()].filter((c) => c.parent === id);
  // why: a boundary with no node is in the outline but not on the map, so it has no summary.
  const summary = model.containers.get(id)?.summary ?? { nodes: 0 };
  return [
    ...head.nodes,
    h("p", { className: "ins-meta", textContent: `${plural(summary.nodes, "node")} inside` }),
    findings(head.mine),
    section("Contains", [h("div", { className: "refs" }, ...kids.map((c) => row(c.id, model.nodes.has(c.id) ? "node" : "boundary", { kind: model.nodes.has(c.id) ? "node" : "container", id: c.id })))], { count: kids.length }),
    rules(id, "container", { kind: "container", id }),
  ];
}

function edgeView(sel) {
  const { state, model } = store;
  const level = store.level ?? 0;
  const declared = declaredEdge(sel.from, sel.to);
  const drawn = model.atlas.levels[level]?.edges.find((e) => e.from === sel.from && e.to === sel.to);
  const members = drawn ? edgeMembers(model, level, drawn) : declared ? [declared] : [];
  const brief = state.brief.edges.find((e) => e.from === sel.from && e.to === sel.to) ?? state.brief.boundary_edges?.find((e) => e.from === sel.from && e.to === sel.to);
  const status = drawn?.status ?? brief?.status ?? "declared";
  const segments = h("div", { className: "segmented", role: "group", "aria-label": "Edge kind" });
  for (const [kind, label] of KINDS) {
    const b = h("button", { type: "button", textContent: label, disabled: !declared });
    b.setAttribute("aria-pressed", String(declared?.kind === kind));
    b.addEventListener("click", () => send([{ op: "set_edge_kind", from: sel.from, to: sel.to, kind }]));
    segments.append(b);
  }
  const sites = brief?.sites ?? [];
  const remove = h("button", { type: "button", className: "fix danger", textContent: "Delete arrow", disabled: !declared });
  remove.addEventListener("click", () => bus.emit("delete-selection"));
  const { mine, chip } = health(sel, "Findings on this arrow");
  return [
    h("div", { className: "ins-head" },
      h("div", { className: "ins-top" }, h("span", { className: "kind-chip", textContent: "Arrow" }), chip),
      h("h2", { className: "ins-title", textContent: `${sel.from} → ${sel.to}` }),
      h("p", { className: "ins-meta" }, h("span", { className: `status s-${status}`, textContent: status }), ` · ${declared?.kind ?? drawn?.kind ?? "mixed"}`)),
    findings(mine),
    declared ? section("Kind", [segments]) : h("p", { className: "muted small", textContent: `This arrow merges ${plural(members.length, "declared edge")}; zoom in or pick one below to edit it.` }),
    members.length && !declared ? section("Edges", [h("div", { className: "refs" }, ...members.map((m) => row(`${m.from} → ${m.to}`, m.kind, { kind: "edge", from: m.from, to: m.to })))]) : "",
    section("Sites", sites.length ? sites.slice(0, 40).map((s) => h("code", { className: "path", textContent: `${s.file}:${s.line}${s.test_only ? " (test)" : ""}` })) : [h("span", { className: "muted small", textContent: "No import site realises this arrow" })], { fold: true, count: sites.length, key: "sites" }),
    brief?.symbols?.length ? section("Symbols", [h("div", { className: "chips" }, ...brief.symbols.slice(0, 30).map((s) => h("code", { className: "chip", textContent: s })))], { fold: true, count: brief.symbols.length, key: "symbols" }) : "",
    h("div", { className: "pane-actions" }, remove),
  ];
}

function overview() {
  const { state } = store;
  return [
    h("div", { className: "ins-head" }, h("h2", { className: "ins-title", textContent: "Nothing selected" }), h("p", { className: "ins-meta", textContent: "Select a node, boundary or arrow to see how it connects." })),
    section("Contract", [h("code", { className: "path", textContent: state.contract_path }), h("p", { className: "muted small", textContent: `${plural(state.outline.nodes.length, "node")} · ${plural(state.outline.boundaries.length, "boundary", "boundaries")} · ${plural(state.outline.edges.length, "arrow")}` })]),
  ];
}

function multiView(chosen) {
  const count = (kind) => chosen.filter((c) => c.kind === kind).length;
  const remove = h("button", { type: "button", className: "fix danger", textContent: `Delete ${chosen.length}` });
  remove.addEventListener("click", () => bus.emit("delete-selection"));
  return [
    h("div", { className: "ins-head" }, h("h2", { className: "ins-title", textContent: `${chosen.length} selected` }), h("p", { className: "ins-meta", textContent: `${plural(count("node"), "node")} · ${plural(count("container"), "boundary", "boundaries")} · ${plural(count("edge"), "arrow")}` })),
    section("Selection", [h("div", { className: "refs" }, ...chosen.slice(0, 40).map((c) => row(c.kind === "edge" ? `${c.from} → ${c.to}` : c.id, c.kind === "container" ? "boundary" : c.kind, c)))]),
    h("div", { className: "pane-actions" }, remove),
  ];
}

export function renderInspector() {
  const body = document.getElementById("inspector-body");
  // why: after a review decision the page is replaced by the done screen while events still arrive.
  if (!store.state || !body) return;
  const chosen = allSelected();
  const { sel } = store;
  const parts = chosen.length > 1 ? multiView(chosen) : !sel ? overview() : sel.kind === "node" ? nodeView(sel.id) : sel.kind === "container" ? containerView(sel.id) : edgeView(sel);
  const top = body.scrollTop;
  body.replaceChildren(...parts.filter(Boolean));
  if (body.dataset.sel === JSON.stringify(sel)) body.scrollTop = top;
  body.dataset.sel = JSON.stringify(sel);
  const el = document.getElementById("inspector");
  if (!store.mobile) el.hidden = !sel && !store.pinned;
  el.classList.toggle("pinned", store.pinned);
  document.getElementById("pin").setAttribute("aria-pressed", String(store.pinned));
  bus.emit("inspector", !el.hidden);
}

export function initInspector() {
  bus.on("state", renderInspector);
  bus.on("selection", renderInspector);
  bus.on("level", renderInspector);
  bus.on("pin", renderInspector);
  document.getElementById("pin").addEventListener("click", () => {
    store.pinned = !store.pinned;
    renderInspector();
  });
  document.getElementById("inspector-close").addEventListener("click", () => {
    store.pinned = false;
    select(null);
    renderInspector();
  });
}
