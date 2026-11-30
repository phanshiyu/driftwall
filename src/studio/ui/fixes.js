// Issues and quick fixes. Pure: violations (as `lint --format json` words them) in, edit ops out.

import { composeBudget, composeList, directiveOp, directiveValue, parseBudget, parseList } from "./directive.js";

const TITLES = {
  "undeclared-edge": "Undeclared dependency",
  "denied-edge": "Forbidden dependency",
  "stale-edge": "Arrow no code uses",
  "planned-realized": "Planned arrow is now used",
  "test-only-edge": "Arrow only tests use",
  "redundant-edge": "Redundant arrow",
  "over-budget": "Over budget",
  "forbidden-package": "Package not allowed",
  "stale-package": "Package never used",
  "upward-edge": "Upward dependency",
  "unmapped-file": "File belongs to no node",
  "unknown-node": "Tag names an unknown node",
  "stale-map": "Map matches no file",
  "private-symbol": "Symbol is not public",
  "unresolved-import": "Import resolves to no file",
  "isolation-breach": "Isolated siblings depend on each other",
};

const EXPLAIN = {
  "undeclared-edge": "Code in one node imports another, and the contract has no arrow for it.",
  "stale-edge": "The contract declares this arrow, but no import in the code realises it.",
  "over-budget": "The node is past a limit its budget sets.",
  "forbidden-package": "The node uses a third-party package its package list does not allow.",
};

/** `from arrow to` of a key: the arrow is `-->`, `-.->` or either with a `|label|`. */
export const EDGE_KEY = /^(\S+)\s+(-[-.]*>(?:\|[^|]*\|)?)\s+(\S+)/;

const words = (kind) => kind.replace(/-/g, " ").replace(/^./, (c) => c.toUpperCase());

/** The plain-language title of a violation kind. */
export const titleOf = (kind) => TITLES[kind] ?? words(kind);

/** The key without its leading kind: the JSON prefixes it, the baseline form does not. */
const rest = (violation) => {
  const key = violation.key ?? "";
  return (key.startsWith(`${violation.kind} `) ? key.slice(violation.kind.length + 1) : key).trim();
};

/** `{ from, to }` of an edge key such as `undeclared-edge a --> b (test)` or `stale-edge a -.-> b`, or null. */
export function edgeOf(violation) {
  const m = EDGE_KEY.exec(rest(violation));
  return m ? { from: m[1], to: m[3] } : null;
}

const arrow = (from, to) => `${from} → ${to}`;

/** The limit a budget message names: `{ node, metric, actual, limit }`, or null. */
export function budgetOf(violation) {
  const m = /node `([^`]+)` is over its budget: (\S+) (\d+) exceeds the limit (\d+)/.exec(violation.message ?? "");
  return m ? { node: m[1], metric: m[2], actual: Number(m[3]), limit: Number(m[4]) } : null;
}

const fix = (id, label, ops, say, extra = {}) => ({ id, label, ops, say, ...extra });

/**
 * The fixes for one violation: `{ id, label, ops, say }`. `ops` are `/api/edit` ops, empty for a
 * choice that changes nothing. `outline` is the state's outline, for the directives to rewrite.
 */
export function fixesFor(violation, outline) {
  const edge = edgeOf(violation);
  switch (violation.kind) {
    case "undeclared-edge": {
      if (!edge) return [];
      return [
        fix("allow", "Allow it", [{ op: "add_edge", from: edge.from, to: edge.to, kind: "implemented" }], `Allowed ${arrow(edge.from, edge.to)}`),
        fix("debt", "Keep as debt", [], "", { note: "Nothing changes: the arrow stays flagged until the code or the contract does." }),
      ];
    }
    case "stale-edge": {
      if (!edge) return [];
      return [
        fix("planned", "Mark planned", [{ op: "set_edge_kind", from: edge.from, to: edge.to, kind: "planned" }], `Marked ${arrow(edge.from, edge.to)} planned`),
        fix("remove", "Remove arrow", [{ op: "delete_edge", from: edge.from, to: edge.to }], `Removed ${arrow(edge.from, edge.to)}`, { danger: true }),
      ];
    }
    case "planned-realized": {
      if (!edge) return [];
      return [fix("solid", "Make it solid", [{ op: "set_edge_kind", from: edge.from, to: edge.to, kind: "implemented" }], `${arrow(edge.from, edge.to)} is now solid`)];
    }
    case "over-budget": {
      const b = budgetOf(violation);
      if (!b) return [];
      const next = { ...parseBudget(directiveValue(outline, "budget", b.node) ?? ""), [b.metric]: b.actual };
      return [fix("raise", `Raise to ${b.actual}`, [directiveOp("budget", b.node, composeBudget(next))], `Raised ${b.node} ${b.metric} to ${b.actual}`)];
    }
    case "forbidden-package": {
      const [node, pkg] = rest(violation).split(/\s+/);
      // why: a `%% forbid-packages` line names the package on purpose; listing it elsewhere would not lift it.
      if (!node || !pkg || /forbids it/.test(violation.message ?? "")) return [];
      const list = parseList(directiveValue(outline, "packages", node) ?? "");
      if (list.includes(pkg)) return [];
      return [fix("allow-package", "Allow package", [directiveOp("packages", node, composeList([...list, pkg]))], `Allowed ${pkg} in ${node}`)];
    }
    case "stale-package": {
      const [node, pkg] = rest(violation).split(/\s+/);
      if (!node || !pkg) return [];
      const list = parseList(directiveValue(outline, "packages", node) ?? "");
      if (!list.includes(pkg)) return [];
      return [fix("drop-package", "Remove from list", [directiveOp("packages", node, composeList(list.filter((p) => p !== pkg)))], `Removed ${pkg} from ${node}`)];
    }
    default:
      return [];
  }
}

/** What the issue is about, in a few words: `a → b`, `node · metric`, `node · package`, or the file. */
export function subjectOf(violation) {
  const edge = edgeOf(violation);
  if (edge) return arrow(edge.from, edge.to);
  const b = budgetOf(violation);
  if (b) return `${b.node} · ${b.metric} ${b.actual} / ${b.limit}`;
  if (violation.kind === "forbidden-package" || violation.kind === "stale-package") return rest(violation).split(/\s+/).join(" · ");
  return violation.at?.file ?? "";
}

/**
 * Issues for a list: violations that share a kind and key (one per import site) become one entry
 * with their evidence; errors come first, the linter's order otherwise.
 */
export function groupIssues(violations, outline) {
  const byKey = new Map();
  for (const v of violations) {
    const key = `${v.kind}|${v.key || v.message}`;
    if (!byKey.has(key)) {
      byKey.set(key, { id: key, kind: v.kind, severity: v.severity, title: titleOf(v.kind), subject: subjectOf(v), explain: EXPLAIN[v.kind] ?? v.message, hint: v.hint ?? "", violation: v, evidence: [] });
    }
    const issue = byKey.get(key);
    if (v.severity === "error") issue.severity = "error";
    if (v.at) issue.evidence.push({ file: v.at.file, line: v.at.line });
  }
  const list = [...byKey.values()];
  for (const issue of list) issue.fixes = fixesFor(issue.violation, outline);
  return list.sort((a, b) => (a.severity === b.severity ? 0 : a.severity === "error" ? -1 : 1));
}

/**
 * The health pill and the badges: `{ level, label, sub, count }`. Problems lead and warnings
 * trail quieter; with no problems the warnings stand alone in amber. `count` is what a badge
 * shows, in the same colour as the pill.
 */
export function healthSummary(state) {
  if (state.parse_error) return { level: "bad", label: "Parse error", sub: "", count: 1 };
  if (state.scan_error) return { level: "bad", label: "Scan error", sub: "", count: 1 };
  const { errors = 0, warnings = 0 } = state.lint?.summary ?? {};
  const n = (count, one) => `${count} ${one}${count === 1 ? "" : "s"}`;
  if (errors) return { level: "bad", label: n(errors, "problem"), sub: warnings ? n(warnings, "warning") : "", count: errors };
  if (warnings) return { level: "warn", label: n(warnings, "warning"), sub: "", count: warnings };
  return { level: "ok", label: "Clean", sub: "", count: 0 };
}

/**
 * The order chains that put `chain` members in layers, one entry per distinct chain and mode.
 * `open` chains come from `rules.open_order`; the same list written both ways stays two entries.
 */
export function layerChains(order = [], openOrder = []) {
  const left = new Map();
  for (const chain of openOrder) left.set(chain.join(">"), (left.get(chain.join(">")) ?? 0) + 1);
  const seen = new Set();
  const out = [];
  for (const layers of order) {
    const key = layers.join(">");
    const open = (left.get(key) ?? 0) > 0;
    if (open) left.set(key, left.get(key) - 1);
    if (seen.has(`${open}:${key}`)) continue;
    seen.add(`${open}:${key}`);
    out.push({ layers, open });
  }
  return out;
}
