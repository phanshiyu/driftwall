---
name: driftwall
description: Use when a change adds, moves or removes modules, directories or cross-module dependencies, or when the user discusses architecture. Keeps the code and architecture.mmd in agreement.
---

architecture.mmd is the contract. Hooks load it at session start and run `driftwall lint` before
you can stop. This skill covers only the judgment calls.

1. **Triage.** If the change stays inside one node and adds no import across nodes, just
   implement it. `driftwall where <file>` names a file's node.
2. **Discuss in architecture terms.** Otherwise present the relevant nodes and edges from the
   diagram and agree the plan with the user by naming them. No code-level detail yet.
3. **Propose the contract change, then wait.** State the exact nodes and edges to add or remove
   and get the user's explicit approval before editing architecture.mmd. Use a dotted arrow
   for a dependency you are about to build.
4. **Implement.** Tag every new directory with a `.arch` file (`node: <id>`). Make solid any
   dotted edge your code now realises.
5. **When lint fails on an undeclared edge, do not edit the diagram to silence it.** Return to
   step 2 with the user.

## Proposing a contract change for the user to review

When the user has agreed the plan in step 3, do not edit architecture.mmd. Show them the change:

1. Write the whole proposed contract to a new file, for example `new.mmd` (outside the repository
   or git-ignored).
2. Run `driftwall studio --propose new.mmd --message "why this change"` in the background: it
   blocks until the user decides. Add `--focus a->b` to point at the edge that matters.
3. It prints `studio: <url>` on stderr and opens the browser. If you cannot tell that a browser
   opened, give the user the URL.
4. When it ends, read the one JSON line on stdout. `decision` is `accepted` (exit 0: the contract
   file is already written, with the user's edits if `edited` is true; `changes` is what they
   approved), `rejected` (exit 1: change nothing, and read `note`) or `timeout` (exit 1: ask the
   user again). A `note` is the user's own words; follow it.
5. Delete `new.mmd`, then continue with step 4 above.
