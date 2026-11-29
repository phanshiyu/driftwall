// Directive values: composing and parsing the text after `%% <kind> <subject>:`.

export const METERS = ["fan-out", "files", "lines", "interface"];

/** `fan-out 2, files 10` as `{ "fan-out": 2, files: 10 }`; unknown or malformed parts are skipped. */
export function parseBudget(value) {
  const budget = {};
  for (const part of String(value ?? "").split(",")) {
    const [name, number, ...rest] = part.trim().split(/\s+/);
    if (rest.length || !METERS.includes(name) || !/^\d+$/.test(number ?? "")) continue;
    budget[name] = Number(number);
  }
  return budget;
}

/** The budget value in the canonical order of METERS; meters that are not set are left out. */
export function composeBudget(budget) {
  return METERS.filter((name) => Number.isInteger(budget[name]) && budget[name] >= 0)
    .map((name) => `${name} ${budget[name]}`)
    .join(", ");
}

/** `a, b ,c` as `["a", "b", "c"]`. */
export function parseList(value) {
  return String(value ?? "")
    .split(",")
    .map((part) => part.trim())
    .filter(Boolean);
}

export function composeList(list) {
  return list.map((part) => part.trim()).filter(Boolean).join(", ");
}

/** The value of the directive line `kind subject` in an outline, or null when there is none. */
export function directiveValue(outline, kind, subject) {
  const line = outline.directives.find((d) => d.kind === kind && d.subject === subject);
  if (!line) return null;
  const at = line.text.indexOf(":");
  return at < 0 ? "" : line.text.slice(at + 1).trim();
}

/** The `set_directive` op for a value; an empty value removes the line, except for `packages`. */
export function directiveOp(kind, subject, value) {
  const keep = kind === "packages" || value !== "";
  return keep ? { op: "set_directive", kind, subject, value } : { op: "set_directive", kind, subject };
}

/** A short line saying what a request of ops did, for the toast after a change. */
export function describeOps(ops) {
  const one = (op) => {
    switch (op.op) {
      case "add_edge": return `added arrow ${op.from} \u2192 ${op.to}`;
      case "delete_edge": return `deleted arrow ${op.from} \u2192 ${op.to}`;
      case "set_edge_kind": return `arrow ${op.from} \u2192 ${op.to} is now ${op.kind}`;
      case "add_node": return `added node ${op.id}`;
      case "delete_node": return `deleted node ${op.id}`;
      case "add_boundary": return `added boundary ${op.id}`;
      case "delete_boundary": return `deleted boundary ${op.id}`;
      case "set_label": return `renamed ${op.id}`;
      case "rename_id": return `renamed ${op.from} to ${op.to}`;
      case "move_node": return op.parent ? `moved ${op.id} into ${op.parent}` : `moved ${op.id} to the top level`;
      case "set_directive": return `updated ${op.kind} of ${op.subject}`;
      default: return "edited the source";
    }
  };
  if (ops.length === 1) return one(ops[0]);
  const heads = ops.filter((op) => op.op !== "move_node" && op.op !== "set_label" && op.op !== "rename_id");
  return heads.length === 1 && ops.length <= 3 ? `${one(heads[0])} (${ops.length} changes)` : `${ops.length} changes`;
}
