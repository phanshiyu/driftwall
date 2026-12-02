# Changelog

## 0.8.1 - 2026-12-02

### Fixed

- A tsconfig `paths` pattern or package `imports` key whose target has no file (a build output such as `crates/wasm/pkg/br_wasm.d.ts`) is skipped as `alias-target-missing` and a dependency on the node that owns the target, as a Vite alias is, instead of ending silently.

## 0.8.0 - 2026-12-02

- `driftwall init --suggest` measures the code against four built-in architectures (`layered`, `hexagonal`, `clean`, `feature-slices`) and ranks them by the lint findings and unplaced files each would leave; `driftwall init --style <id>` writes one as the contract, with only its own arrows, so the gap is the lint backlog. `lint::Repository` reads a repository once for any number of contracts.

### Added

- A dependency on a package with no entry file (`file:`, `link:`, `workspace:../dir`, or a workspace member whose `main` is a build output that is not in the repository) is a dependency on the node that owns the package directory, as a Vite alias to a build output is: `bridge --> wasm` is realised, not `stale-edge`, and an undeclared user of it is `undeclared-edge`. The site carries `via: "package-to-build-output"`. A relative import (TypeScript, JavaScript, Svelte, HTML, Python) of a path that `.gitignore` ignores, such as generated code, is the skipped reference `ignored-target` instead of `unresolved-import`, and a dependency on the node that owns the path (`via: "ignored-path"`); `lint --strict` no longer fails on it whether or not the build ran. `brief` and `neighbors` count each `via` as its own property.

### Changed

- `render --format svg` and the studio lay the siblings of a boundary out one rank per row (an arrow between siblings points down), move a row sideways towards the neighbours of its items, take a crossing of arrows to different targets to cost more, and spread count labels so none touches another.
- `render --format svg` and the studio route no arrow across the title text of a boundary it does not end on, and a count label moves along its arrow off a box it would sit on.
- `render --format svg` takes `--short-labels`: every label is cut before its first `:` before the layout, so long `id: description` labels no longer widen the boxes.
- A name with `::`, a `node:` builtin with a subpath or a scoped npm package with a subpath in a `%% packages` or `%% forbid-packages` line is a contract error (it never matched anything); DESIGN says a rule matches a package, never an item of it.

### Fixed

- `diff` does not report a `%% packages` or `%% forbid-packages` line whose names only changed order. Rust: a `pub mod` of a glob source counts as a name it defines. Python: `setup.cfg` `package_dir = other=x, =lib` on one line is read; `__all__` extended by a non-literal makes the names of a glob source unknown, as DESIGN says. DESIGN.md now states where a lone string is a list and that a crate-root module wins over a same-named dependency in 2015.
- `init` writes a label without control characters (a tab in a directory name is a space); the `ignored-tag-files` warning says `1 .arch file is not read`; `init --depth 0` and `init --suggest --force` are usage errors, as `render --depth 0` is; `studio --propose --focus X` is a usage error when neither the proposal nor the contract has `X`; the text of `lint` and `diff` escapes a line break, tab or backslash in a file name, as baseline keys are.
- `render --format svg` of a dense graph no longer takes minutes: with more than 600 arrows the router hurries (300 nodes and 3 000 arrows: 110 s, now under 2 s; 2 000 and 20 000: now about 20 s), at the price of routes that are good, not the cheapest. A Svelte file of thousands of `{#await import(..)}` blocks is read in linear time.
- Python: `from .sub import x` of a namespace directory (no `__init__.py`) is ignored, not an `unresolved-import`, as the absolute form is. Rust: a member whose workspace has no `[workspace.package]` table at all is edition 2015, as a workspace that sets no edition is. DESIGN.md says a path in a generic argument is followed (it always was).
- A `.arch` file that starts with a byte order mark is read, as the contract and the baseline are.
- A Svelte or HTML file of thousands of `<script>` or `<style>` elements, or of thousands of unclosed `{`, no longer takes quadratic time (10 000 elements: minutes, now well under a second), and a `%% order` chain of hundreds of boundaries no longer takes cubic time to parse (400 boundaries: 13 s, now instant).
- `driftwall studio` on a contract that does not exist says `No such file or directory (os error 2)`, as every other command does, not `entity not found`.
- A `%% map` glob with many `**` segments, a `tsconfig` `include` or workspace pattern with many `*`, and a `%% no-cycles` check on a long chain of nodes no longer take exponential or quadratic time (30 000 nodes: minutes, now under a second).
- A debt baseline written for a file whose name has a line break, a tab, a backslash or an edge space reads back as written (such keys are escaped); before, `lint --baseline` failed with exit 2 on the file `--write-baseline` had just written.
- `render --update` and `--check` name the marker's line when a depth is 0 or a focus is unknown, and say what a marker takes when an argument repeats or clashes; `studio` names a contract it cannot find; an error about a very long line (a contract, an `.arch` file, a baseline) cuts the echoed text instead of repeating megabytes.
- `init --style <id>` for a style that does not apply draws solid the arrows the code realises, so `lint` right after it has no `planned-realized`; `where <absolute path>` prints one leading slash; shell `builtin source`, `builtin .` and `command .` / `command source` are read as imports.
- Drawing: the count on a merged arrow is centred on the arrow, so it no longer sits on the box next to a short arrow; a closed tile's lines (the worst meter of a long node id) are cut with an ellipsis instead of running out of the tile; the worst meter of a tile is the highest exact ratio, not the highest rounded one. Studio page: the touch that stops a coasting map selects nothing.
- Python: `from . import sub` of a namespace directory is no longer an `unresolved-import`; a package directory beats a module file of the same name, as in CPython; `__all__ += [..]`, `.extend([..])` and `.append("x")` with literals extend `__all__`; a name re-exported by two `from .x import n` statements is followed to neither.
- Shell: `source -- ./b.sh` and `. -- ./b.sh` read `--` as the end of options, not as the path.
- Rust: `include_str!`, `include_bytes!` and `include!` with a computed path are a skipped reference (`dynamic-specifier`), not silent.
- Go: a `go.mod` that starts with a byte order mark still declares its module.
- `where src/a/../b/x.ts` reduces the path lexically instead of refusing it; a path that leaves the root is still refused.
- `init` draws the edge of a Vite alias to a build output that has no file (as `lint` counts it), so `lint` right after `init` is clean for an app that aliases a sibling package's ignored build output.
- `init --map` refuses a directory name a `%% map` glob cannot express (`,`, `[`, `]`, `{`, `}`, `*`, `?`) with a message naming the directory, before writing anything.
- Studio page: a finding keyed with `(test)`, a symbol, a dotted or a labelled arrow keeps its real ends, so "Allow it" adds the right arrow and the issue links to its arrow; a refused Accept refreshes the whole page state; Accept and Reject send one decision however fast they are tapped; text typed in the source while it is being applied is kept; a third finger lifting no longer ends a pinch; a long id in the phone outline is cut with an ellipsis.
- Studio server: a client that does not read its answer, or that sends its request a byte at a time, no longer stalls the others (the loop used to wait up to 30 s for the answer to be written, and the 30 s limit was per read, not per request; a slow request is now answered `408` after 30 s); an API request during the first scan gets `404` for a name the API lacks and `405` for a method it does not take, as after it.
- Studio page: on a short phone window the full sheet no longer reaches under the top row, a drag from the finger that long-pressed closes the menu instead of panning under it, and a label cut with an ellipsis (page or drawing) never cuts inside an emoji sequence or before a combining mark.
- `driftwall studio --propose` with a `--timeout` too large for the clock no longer panics: it waits with no end.
- The studio writes through a symlinked contract instead of replacing the link with a file.
- `init --suggest` and `init --style feature-slices` no longer fail with a `%% map` error when the feature directories are found in more than one place: each directory gets its own `%% map feature-*:` line.
- The editor's `set_directive` replaces and removes a module-form `%% map prefix-*:` line instead of failing with "bug in the editor" or doing nothing.
- The studio API answers `400` to a JSON array where it expects an object, and names `202` and `500` in the status line.
- TypeScript: a `tsconfig.json` `extends` array (TypeScript 5) is followed, a later entry overriding an earlier one, so `paths` and `baseUrl` inherited through it resolve.
- TypeScript re-exports: a glob finds the names `export declare ..`, destructuring exports (`export const { a, b: c } = o`) and nothing else define, and `export default function d` no longer counts as a named export `d`, so a caller is attributed to the defining file instead of the barrel.
- Rust: a file of `src/bin`, `tests`, `examples` or `benches` and `build.rs` is a crate root of its own, so `crate::` paths and `mod x;` in it resolve inside that crate, not into the library.
- Rust: `include_str!(r"..")` and the other embeds with a raw string literal are read like a plain one instead of being dropped.
- SARIF: a result's `artifactLocation.uri` is percent-encoded, so a file name with a space, `#`, `?` or `%` is a valid URI reference.
- A bare `%% each` comment is a contract error like any other malformed `%% each` line, not a plain comment.
- Numbers in a `%% budget` line, a baseline count and a `render` marker depth no longer accept a leading `+`.
- `render --format svg` no longer writes U+FFFE or U+FFFF from a label, which made the SVG invalid XML.
- `lint`: an `unmapped-file` hint in a contract with `%% map` lines suggests a `%% map` line for the file's directory, not a `.arch` tag.
- `brief` and `neighbors`: a pair with a node edge and a winning boundary edge shows the winner's status with its kind; one line importing two files counts two imports, as `lint` does.
- `render --update` and `--check` accept a byte order mark before a marker on line 1, and a marker in an indented code block is code, not a marker.
- The picture of a contract draws an id Mermaid cannot parse (`class`, `end-user`, `a--b`) under a safe id (`u1`, ...) with the original as its label.
- `diff` (and the review change list) reports a boundary with no nodes that is added or removed.
- `init --style X --format json` is a usage error: `--format` needs `--suggest`.
- The editor refuses a label of only whitespace like an empty one.
- Studio page: Retry on "Studio stopped" against a restarted server says so, with no page error; Esc cancels a drag (node, arrow, boundary, box selection); quick zoom steps add up; a rectangle with no node inside no longer writes an empty boundary and breaks the inspector; a refused description save keeps the field live; the menu's Delete acts on what the menu was opened on; a name cut with an ellipsis no longer ends in half an emoji; a new node named `End` or `Class` gets a safe id.
- Studio: a request answered `503 busy` is never served afterwards, so an edit reported as failed can no longer land later.
- Rust 2015: a crate-root module named like a dependency wins over the extern crate in every file of the crate, not only in the root file.

## 0.7.0 - 2026-11-30

- `driftwall studio` page: a map that zooms like a map. Layers and boundaries are tiles with a header and a miniature of their contents, named when there is room; zooming opens them into frames, then node cards, then a node's files, interface and packages. Arrows show for the selection and for problems, curves between tiles and routed lines between cards; focusing a boundary shows only the arrows that cross its border. Text never leaves its box, and an item too small for its name gets a label beside it. Plain wheel pans and ctrl or pinch zooms; fit and fly use the canvas left free by the panels. Canvas first, like a whiteboard: a floating toolbar (select, pan, node, boundary, arrow), double-click to add a node named inline, drag a rectangle to make a boundary, drag between boxes to connect, a toast with Undo after every change, no save button, `?` for the keyboard map, light and dark.
- `driftwall studio` health: a pill says "Clean" or counts problems and warnings, and the Issues list explains each finding with one-click fixes that are ordinary undoable edits (allow an undeclared arrow, mark an unrealised one planned or remove it, raise a budget to its actual, allow a package). A command palette (⌘K) finds nodes, boundaries, arrows and actions. The inspector lists what an element uses and what uses it, its budgets as meters, and its layer rules in words. The page opens at once and shows a skeleton while the first scan runs.
- `driftwall studio` on a phone: a full-screen map with one-finger pan, two-finger pinch about the midpoint, tap to select, long-press for the menu and double-tap to add a node; a top row, a bottom bar and bottom sheets (outline, inspector with a peek, source) that keep clear of the safe areas, 44 px targets and 16 px fields. The view moves in one animation frame per move and the text is redrawn only when the gesture settles.
- `driftwall studio` review mode in the page: the proposal's message, a summary of its changes and what it does to lint ("clears 2 problems · adds 0"), a change list that flies to each change, added elements in green, changed in amber, removed ones listed, and Accept and Reject with a note for the agent.
- `driftwall studio`: a local editor of the contract. It serves on 127.0.0.1 behind a random token and a `Host` check, writes only the contract and does so atomically, and offers `/api/state` (outline, lint and brief JSON, the drawing with what the code says, the source), `/api/node/<id>`, `/api/layout`, `/api/edit` (the ops of contract editing, with a version check) and `/api/svg`. A page that polls `/api/version` follows edits of the contract and of the code.
- `driftwall studio --propose FILE|-` is a review mode for AI agents: the user sees the proposed contract against the one on disk, can edit it, and accepts or rejects it. The command prints one JSON line (`accepted`, `rejected` or `timeout`, with the note and the changes) and exits 0 when accepted, 1 otherwise, 2 on a tool error. `--message`, `--focus` and `--timeout` go with it.
- Claude Code integration: the skill tells agents to propose contract changes with `driftwall studio --propose`, and the opt-in `contract-review.sh` PreToolUse hook refuses a direct edit of the contract.
- `lint::observe_source` and `lint::parse_contract` scan and parse contract text the caller already holds.
- Go: `.go` files are read. An import of a package of a module that a `go.mod` of the repository declares (also through a local `replace`, and a relative `./x` path) is an edge to every non-test `.go` file of the package directory, at the line of its own spec in a grouped `import (..)`. `import "C"` is ignored.
- Go: an import of nothing in the repository is a package use: `stdlib` when the first path element has no `.` (named by it, so `net/http` is `net`), else `third-party`, named by the longest `require`d module of the file's `go.mod` that prefixes the path, or the path itself.
- Go: the members used through an import (`store.Open()`, `store.Client`) are its symbols, under the alias or the last path element (the one before a `v2` suffix); a dot import uses the whole package and a blank import none. `*_test.go` files are test code.
- Go: build constraints, `vendor/` rules, `internal/` visibility and the go tool's skipping of `testdata/` and `_` directories are not followed.
- A source file that is not valid UTF-8 no longer stops `lint`, `init` and `brief` with `cannot read`: invalid bytes are replaced and its imports are read.
- `.go` files are no longer counted as `not read` in the `lint` note and `brief`.
- `render --format svg` draws the contract with driftwall's own deterministic layout instead of Mermaid: `%% order` layers as horizontal bands, orthogonal arrows that cross no node, every id and label the parser accepts, and each arrow kind by its stroke; `--built` adds edge status and import counts, budget bars and finding counts, and `--depth N` collapses boundaries. `--format mermaid` stays the default.
- Rust: a 2015-edition crate (no `edition` in `[package]`, `edition = "2015"`, or `edition.workspace = true` inheriting either) reads a `use` path and a leading `::` from the crate root: `use a::Thing;` and `::a::f()` are `crate::a::Thing` and `crate::a::f()`, unless the first name is a dependency, a library crate of the repository (a binary using its own library) or `std`. Re-exports follow the same reading.

## 0.6.1 - 2026-11-26

- A shell `case` pattern that joins several quoted strings and globs (`*"a"*"b"*)`) is valid shell that tree-sitter-bash reads as an error; it no longer makes the file `unparsed`, since a pattern cannot hide an import. Other errors in the file still do.

## 0.6.0 - 2026-11-26

- Rust: a leading `::` (`use ::a_lib::A;`, `::a_lib::a()`, also in macro arguments) is read as an extern-crate path like `a_lib::A`, and never as `crate::` or a module of the file.
- Rust: a renamed Cargo dependency (`alpha = { path = "../a-lib", package = "a-lib" }`, also in `[dev-dependencies]`, `[build-dependencies]` and target tables) is the member crate it renames, for the files of that manifest only.
- Rust: `self::name` resolves through the file's own `use` bindings, so `use crate::a as z; pub use self::z::A;` and `pub type X = self::z::A;` are followed like `pub use z::A;`.
- Re-exports: a module re-exported as a whole (`pub use crate::a;`, `pub use crate::a as inner;`, and Python `from app.a import impl` in an `__init__.py`) is followed, so a path through it lands on the module's file. Facades stop it like any re-export.
- Rust: a glob of a module that re-exports other files (`use crate::c::*;`) is attributed to those files, each as a whole, and `pub mod r { pub use ..; }` inline re-exports are followed.
- Rust: an item annotated `#[test]`, `#[tokio::test]` or any attribute whose path ends in `test` is test code, without `#[cfg(test)]`.
- A directory is skipped as a nested repository only when its `.git` is a real one (a file starting with `gitdir:`, or a directory holding `HEAD`); an empty `.git` file or directory no longer hides its files.
- `where` says `not read (inside a nested repository)` (JSON kind `nested-repository`) for a path in a skipped nested repository, instead of naming an owner.
- A workspace package whose entry is a build output (`"main": "dist/index.js"`, `types`, `exports`) no longer loses its imports silently. The entry is mapped through the member's tsconfig `outDir` and `rootDir` (after `extends`, also `tsconfig.build.json`) to its sources, `.d.ts` to `.ts` included; when nothing is found the import is a skipped reference `workspace-entry-missing` with a message, so it shows in `brief` blind spots. Dependencies written `file:../a`, `link:../a`, `workspace:@x/a@*`, `workspace:../a` and `npm:@x/a@*` (under any key) resolve to the package they point at, or are skipped with a reason.
- TypeScript `import { A } from '../a'; export { A }` (also `export { A as B }`, `import D from '../a'; export default D`, `import * as ns from '../a'; export { ns }` and `export * as ns from '../a'`) is followed like `export { A } from '../a'`, including `%% facade`. `export const B = A` and `export type U = typeof A` stay unread.
- References that were dropped without a trace are now blind spots: `import.meta.glob(..)`, `require.resolve(..)`, `createRequire(..)(..)`, and a variable set to `require` or to `createRequire(..)` (as `dynamic-specifier` with a message). `/// <reference path="..." />` is followed as a type-only import. Svelte markup is read for `import(` in `{ .. }` expressions (`{#await import('./a')}`, `on:click={() => import('./b.js')}`).
- A source file the parser cannot fully read (a conflict marker, an unterminated template, or valid code the grammar does not cover) is a blind spot, `unparsed`, one per file in every language: the `lint` note says `N files not fully parsed (imports after where the parser stopped may be missing)` and `brief` lists the first error of each. The imports that were recovered are kept.
- New warning `undrawable-id`: a node or boundary id Mermaid cannot parse (`class`, `style`, `graph`, `click`, `call`, `href`, `interpolate`, `linkStyle`, `classDef`, `end-user`, `graph-x`, `a--b`, ...), one per id. `init` never writes such an id (`src-class` for `src/class`).
- New warning `undrawable-label`: an edge label Mermaid cannot parse (empty, or with `(`, `)`, `[`, `]`, `{`, `}` or a stray `"`), an empty node or subgraph label, or a `%%{` comment that is not a closed directive. `render` never writes one: an empty label is drawn as the id.
- `render --update` and `--check` skip `<!-- driftwall render -->` markers inside a fenced code block (` ``` ` or `~~~`), so a README that documents the syntax is not rewritten.
- A baseline file that starts with a UTF-8 byte order mark is read, as the contract already is.
- `bare-comment` also flags a bare `%%` on a CRLF line: Mermaid turns `\r\n` into `\n` before it strips comments, so such a line breaks the diagram too.
- `init` folds a declarations-only entry file (`mod.rs`, `__init__.py`) in a directory it splits into layers (modules or directory nodes), instead of giving it a node.
- Python dynamic imports are followed under the names the file binds: `from importlib import import_module [as im]`, `import importlib as il`, and `runpy.run_module(..)` in each spelling resolve like `importlib.import_module(..)`. A `def import_module` of the file's own is not mistaken for it. `runpy.run_path(..)` is reported as a skipped `dynamic-specifier` reference, because its path is relative to the working directory at run time.

## 0.5.1 - 2026-11-26

- New warning `bare-comment`: a line before the `flowchart` header that is exactly `%%`. Mermaid
  removes a comment only when text follows `%%`, so GitHub and other renderers cannot draw such a
  contract even though it lints fine. Use a blank line or `%% <text>`.

## 0.5.0 - 2026-11-26

- driftwall no longer walks into a directory below the root that holds its own `.git`: a nested
  repository, a submodule, or a git worktree such as an agent's checkout under `.claude/worktrees/`.
  Those files are another checkout, so a lint run while worktrees existed also reported findings
  from every copy. Git does not walk into them either.
- The Claude Code hooks find the contract at `architecture.mmd`, `docs/architecture.mmd` or the
  path in `DRIFTWALL_CONTRACT`, find `driftwall` in the project's `node_modules/.bin` as well as on
  PATH, and say on stderr when a contract exists but no binary does, instead of exiting silently.
- README: the npm install notes cover pnpm, which blocks the `postinstall` download unless allowed.
- `mod.rs` is an entry file that can be folded, and a declarations-only entry file that no rule
  covers is folded under every mechanism instead of being `unmapped-file`. A Rust feature module
  whose `mod.rs` only declares `mod controller; mod service;` no longer has to be mapped to one of
  its parts. Under `node: *` and `%% map <prefix>*: <dir>/`, a declarations-only `mod.rs` folds
  like `__init__.py` (it used to derive a node named after its directory, such as
  `billing-billing`, which the contract rarely declares). Under a plain `node: <id>` tag or a
  `%% map` line of a single node, a declarations-only `__init__.py`, `lib.rs`, `main.rs` or
  `mod.rs` that no rule covers is folded: no owner, no node, no `unmapped-file`, and an import of
  it makes no edge. A file a rule covers keeps its owner, and one with a `use`, an item or an
  inline `mod x { }` is still `unmapped-file`. `where` answers
  `folded, no node (no rule covers it)` for it. See "Module nodes" in `docs/DESIGN.md`.
- Map lines per feature in `%% each`: `%% each features: map src/features/{child}/` writes the
  module-form `%% map billing-*: src/features/billing/` for every child boundary, so the folder
  `src/features/billing/service/` is owned by `billing-service` without repeating a map line per
  part and feature. The pattern is a directory ending in `/` with `{child}` in it (several may be
  listed); another placeholder, no `{child}` or a wildcard is a contract error. The nodes are still
  drawn in each feature's subgraph. An expansion is an ordinary module map with the usual checks
  and specificity, so a written map line beside it wins where it is more specific. Findings point
  at the `%% each` line and name the child: `unknown-node` for a part folder with no declared node
  and `stale-map` for a child with no folder. A new feature folder with no subgraph stays
  `unmapped-file`, and its hint now says to draw the subgraph or ask to approve it. `render`
  writes the template, `where` names the `%% each` line (JSON `map.each`), and `diff` reports the
  line as a rule change and the files it moves. See "Edge templates" in `docs/DESIGN.md`.

## 0.4.0 - 2026-11-25

- A type alias is followed like a re-export. `pub type Review = crate::store::Review;` used to
  count as a definition in its own file, so a caller of the alias depended on the aliasing module
  and never on `store`, and any rule could be bypassed by aliasing across it. An alias whose body
  is exactly a reference to a type another repository file defines is now read into the re-export
  table: chains, `%% facade`, the symbol recorded for `%% exports` and the `interface` budget all
  see the defining file, and the alias statement keeps its own edge. Rust: a top-level `type`
  of any visibility, with generics, whose path names an item of another repository file (not
  `std`, a third-party crate or a local item). TypeScript: `type X = Y` or `export type X = Y`,
  with generics, where `Y` is an imported name, or `import('./y').Y`; a union, intersection,
  object, mapped or conditional type defines a new type and is not followed. Swift `typealias`
  and Python aliases are not followed. A repository that relied on an alias to hide an edge now
  reports it. See "Type aliases" in "Re-exports" in `docs/DESIGN.md`.
- New warning `facade-without-exports`: a node named by `%% facade` with no `%% exports` line.
  A facade makes callers depend on the facade, and with no stated surface every name it
  re-exports is public. One finding per facade node, with no source location and the facade line
  in the message; the baseline key is the node. `--strict` fails on it, and `lint` text, JSON and
  SARIF carry it like every kind.

- Package rules and denials per role in `%% each`: `%% each features: packages service: serde,
  tokio`, `%% each features: forbid-packages view: sqlx` and `%% each features: deny view:
  request`. Each expands for every feature that has the role (`billing-service`, `search-service`)
  into an ordinary `%% packages`, `%% forbid-packages` or `%% deny` rule, so "the service may not
  use `maud`" is one line and no feature is forgotten. A keyword followed by `<end>:` is the rule
  form, so a role called `deny` in an arrow still parses. A role that no feature has, a name listed
  by a written line and the template, a denied pair twice, a denial against a declared edge and a
  denial that removes nothing are contract errors at the `%% each` line, naming the feature. `brief`
  shows the expanded rules, JSON `rules.each` gains `form` for these lines, and `diff` reports the
  template lines. See "Edge templates" in `docs/DESIGN.md`.

- `driftwall render --built` shows what is built, not only the design. It reads the repository's
  ownership as `lint` does: a part that owns no source file gets ` (no files)` in its label and a
  dashed border, an arrow with such an end is dotted (a template arrow for a feature that is not
  split yet, `view --> ui` before its view owns a file), and the open arrows use the
  ownership-aware narrowing of `lint`. With `--depth`, a box is empty when none of its parts owns a
  file. The flag works in Markdown markers (`<!-- driftwall render --focus billing --built -->`) and
  is repeated in the header; such a block goes stale when code changes ownership, so `render
  --check` on it needs the repository, not only the contract. Without the flag `render` is
  unchanged. See "Contract picture" in `docs/DESIGN.md`.

- Test code is no longer held to a node's `%% exports` surface: `private-symbol` applies to
  production imports only, as package rules already do. A test that an edge allows may drive a
  node's internals, which is what a test is for; production callers stay held to the surface.

## 0.3.0 - 2026-11-25

- `%% deny <from>: <to>[, <to>...]` takes a pair out of an open chain. In `%% order open`, every
  downward pair of layers is allowed and an arrow narrows a pair; there was no way to say that
  layer `ui` may not use layer `core` at all. A denial covers every node of `from` (a node, or a
  boundary at any depth) against every node of `to`, and an import on a covered pair is the error
  `denied-edge`, of any kind of site and with no other finding for it. Contract errors, exit 2,
  at the line of the denial: an unknown id, a malformed line, the same pair twice, a declared edge
  that covers a covered pair, and a denial that no open chain makes necessary. `brief` and
  `neighbors` show the denials in `rules:` (JSON `rules.deny`) and mark a denied pair `DENIED`
  (JSON status `denied`), `diff` reports added and removed denials, and a baseline holds
  `denied-edge` like `undeclared-edge`. See "Denial" in `docs/DESIGN.md`.

- One finding per site for `isolation-breach` and `upward-edge`. Such a site no longer also reports
  `undeclared-edge`: declaring the arrow is a contract error under `%% isolated` and `%% order`, so
  that hint pointed at a fix that cannot work, and a feature-module repo reported 93 errors for 55
  sites. The hints now name only fixes that work, and an upward test-only site says to ask for the
  test edge `a -->|test| b`, which makes it clean. A site that is both keeps both findings. Edge
  status is unchanged: such a pair is still `undeclared` in `brief` and `neighbors`. A baseline
  recorded with 0.2.0 may report `stale-baseline` for `undeclared-edge` entries those sites used to
  need; rewrite it with `driftwall lint --write-baseline`.

- `%% each` arrows may have a fixed end: `%% each features: view --> ui, service -->|type| api-client,
  shell --> controller`. An end that is a declared node or boundary is kept for every feature, the
  other end is the role; so "only the view of a feature may use `ui`" is one arrow, and it narrows an
  open chain's layer pair for that feature, once its role node owns a file: a template arrow
  narrows one feature at a time, so a repo mid-migration switches it on as each feature is split
  and a written edge still narrows the whole pair. A name that resolves as a role in some child is a role, as in 0.2.0, and is a fixed end only
  when no child has it. Two fixed ends and a fixed end that is the boundary or lies inside a child
  are contract errors. See
  "Edge templates" in `docs/DESIGN.md`.

- `driftwall render [PATH] [--contract FILE] [--depth N | --focus BOUNDARY]` prints a generated
  Mermaid picture of the contract (no code needed): every boundary, node and edge, the open chains as
  `==>|open|` arrows (only where narrowing and `%% deny` leave the allowance, reduced so a skipped layer shows a skip arrow), `--depth N` to draw boundaries at depth N as one box with merged edges, and
  `--focus B` to draw one boundary in full with the outside as boxes, including what it inherits:
  every declared edge that covers a pair with exactly one end inside `B` (written on `B`, on a
  boundary around it, or by a template) is drawn from `B` or its node, and the `==>|open|` arrows
  between `B` and every layer below and above the layer that holds it, after narrowing and `%% deny`
  (not reduced: a focus picture names each layer `B` may use, not only the next one).
  A contract with a `%% order` line is drawn `flowchart TB` with invisible `U ~~~ L` links between
  consecutive layers that no arrow joins, so the layers stack in order instead of ranking by edges;
  without one it stays `LR`. `--short-labels` cuts every label to the text before its first `:`, in
  the Markdown markers too (`<!-- driftwall render --depth 1 --short-labels -->`).
  `render --update FILE.md` fills
  the `<!-- driftwall render -->` blocks of a Markdown file and `render --check FILE.md` exits 1
  naming each stale block, so a documented overview cannot drift. A boundary label the contract
  writes is now kept, and written back by the contract writer. See "Contract picture" in
  `docs/DESIGN.md`.

## 0.2.0 - 2026-11-25

- Interface budget: `%% budget store: interface 5` limits how many distinct symbols of a node code
  outside it uses in production code, so a node stays deep behind a narrow interface. Re-exports are
  followed to the defining file (a `%% facade` file is the definer), test-only sites and imports
  inside the node do not count, and an import that names no symbol (a namespace, wildcard,
  side-effect or module import) counts once per target file as `<file> (whole module)`. Going over is
  the existing `over-budget` warning. `brief` and `neighbors` show `interface 9/5 over` and the JSON
  `budget.interface`; `neighbors` also lists the entries with their users in an `interface:` block
  (JSON `interface`) for a node with the limit, or with `--all-sites`.
- Debt baseline: `driftwall lint --write-baseline FILE` records today's findings as `<kind> <count>
  <key>` lines, and `--baseline FILE` then fails only on new debt. Keys hold no line numbers, a key
  with more findings than recorded reports all of them ("the baseline allows N, found M"), and fixing
  debt never fails. An entry with room to spare is the warning `stale-baseline`, so `--strict` makes
  the file shrink. Suppressed findings are counted in the text summary, in a JSON `baseline` object,
  and emitted in SARIF with `suppressions`. `driftwall diff --base REF --baseline FILE` reports
  debt added, which `--exit-code` fails on. See "Debt baseline" in `docs/DESIGN.md`.
- Grouped findings: the `lint` text output prints findings that share a key (the debt baseline's
  `<kind> <key>`) once, as a header with `in N places`, one `at file:line (target)` line per site and
  the hint once, instead of N near-identical errors. A lone finding prints as before, test-only sites
  stay a group of their own, and the baseline's "allows N, found M" shows once. The summary still
  counts findings and gains ` (K groups)` when something grouped. JSON and SARIF stay per site;
  JSON violations gain `"key": "<kind> <key>"` so a consumer can group the same way. See "Grouped
  findings" in `docs/DESIGN.md`.
- `diff --base REF` reports ownership moves: every source file whose owning node differs between
  REF and the working tree is listed under `moved between nodes:` as `file: old -> new`, with the
  cause `(mapping changed)` (a `%% map` or `.arch` edit), `(renamed from <path>)` (git rename
  detection) or both, and `(none)` for no owner. Moving code into the importing node, or editing
  a glob so a file changes owner, no longer hides an `undeclared-edge`. Added and deleted files
  are not moves. The owner at REF is computed by scanning the tree at REF like a lint would. JSON
  `moved`. `--exit-code` fails on a move, and there is no flag to allow one: a human approves it in
  review.
- `diff` now reports rule directive changes (`%% order`, `order open`, `isolated`, `each`,
  `budget`, `tests`, `packages`, `forbid-packages`, `facade`, `no-cycles`) as lines added and removed
  under `rules changed:`, and a node changing boundary (or a boundary changing nesting) as `node X
  moved from boundary A to B`. JSON `rules_added`, `rules_removed` and `boundary_moves`.
  `--exit-code` fails on these too. See "Diff beyond the contract" in `docs/DESIGN.md`.
- Edge status: every edge now has one named status (`ok`, `open`, `undeclared`, `stale`, `planned`,
  `planned-realized`, `test-only`), computed by one function that `lint` and `brief` share. `brief`
  and `neighbors` JSON gain `"status"` on every edge and boundary edge (additive: `kind` is
  unchanged, and `kind: null` still means undeclared), and their text ends an edge with `STALE`,
  `PLANNED-REALIZED` or `TEST-ONLY` where `UNDECLARED` stood, so it tells the story of `lint`.
  Lines of `ok` edges are unchanged. `lint` output is unchanged. See "Edge status" in
  `docs/DESIGN.md`.
- `diff --format json`: each `moved` entry gains `cause` (`mapping-changed`, `renamed` or
  `renamed-and-mapping-changed`). `renamed_from` and `mapping_changed` are unchanged.
- `where --format json`: gains `owned_by` (`tag` or `map`), absent when the file has no owner, so
  agents need not infer it from which keys are present. `node`, `arch_file` and `map` are unchanged.

## 0.1.1 - 2026-11-25

- Published to npm: `npm install --global driftwall`. This is the first release published by CI
  through npm trusted publishing; the README install section now leads with npm and the release
  binaries.

## 0.1.0 - 2026-11-24

- Edge templates: `%% each features: controller --> service, controller -.-> view` declares the same
  internal arrows for every child boundary of `features`, so a feature-module layout no longer
  repeats them or falls back on `billing --> billing`. Role `r` of child `billing` is the node
  `billing-r` inside it; a part a feature lacks is skipped, a role no feature has is a contract
  error with the line, and every arrow form of an edge works (`-.->`, `|test|`, `|type|`,
  `|type, test|`). An expansion lints like a declared edge: one `stale-edge` per template arrow (only
  when no child realises it, pointing at the `%% each` line), `redundant-edge` for an explicit edge
  it covers, never an `isolation-breach` arrow, and no narrowing of an `%% order open` pair. `brief`
  and `neighbors` show `via each features: controller --> service, line N` (JSON `via`) and the
  template in `rules:` (`rules.each`); `render` writes the template back.
- Open layer order: `%% order open: app > features > shared > core` marks a chain in which every
  layer may depend on any layer below it with no arrow, so seven layers need no layer-to-layer
  arrows. Upward imports stay `upward-edge`, and imports inside one layer still need arrows. Any
  declared edge of any kind (solid, dotted, `test`, `type`, boundary) from inside an upper layer to
  inside a lower one narrows that pair of layers to the declared edges; `undeclared-edge` then says
  that narrowing arrows exist and the pair is not among them. A plain `%% order:` is unchanged. The
  implicit allowance is ignored by `%% no-cycles`, is never stale, and does not make an arrow
  `redundant-edge`. `brief` and `neighbors` show `via order open: <chain>, line N` (JSON `via`) and
  `rules.open_order`.
- Nested boundaries: a `subgraph` may contain `subgraph`s, to any depth. A boundary's members are the
  nodes inside it at any depth, and every rule uses them: `features --> shared` covers the nodes of
  every feature inside `features`, `%% order` lists an outer boundary as one layer (listing a
  boundary with one nested in it, in one chain, is a contract error), and `%% no-cycles: boundaries`
  checks every boundary at every level. A boundary edge between nested ends is allowed. `render`
  writes the nesting back. An `end` closes the innermost `subgraph`; an unclosed one is reported at
  the innermost.
- Isolation: `%% isolated: <boundary>[, <boundary>]` keeps the children of a boundary (each child
  boundary, and each node written directly in it) from depending on each other. An import from one
  child to another is the error `isolation-breach`, test and type-only sites included, and no arrow
  can allow it: a declared edge between two children, node or boundary edge of any kind, is a
  contract error with its line. An isolated boundary with fewer than two children is the warning
  `stale-isolation`. `brief` shows `isolated: features (a, b, c)` in `rules:` (JSON `rules.isolated`).

- Boundary edges: an edge endpoint may be a `subgraph` id, so `features --> core` allows every node
  of `features` to depend on every node of `core` (and `a --> sub`, `sub --> a`, `sub --> sub` work
  too, with every arrow and label: dotted, `|test|`, `|type|`, `|type, test|`). `features --> features`
  lets the members depend on each other. Lint allows a dependency when any covering edge allows its
  site, and `undeclared-edge` stays as it was for a pair nothing covers. A boundary edge is stale
  only when none of its pairs is realised, and `planned-realized` and `test-only-edge` follow the
  same rule over all pairs. A node edge that a boundary edge of a kind at least as wide already
  covers is the new warning `redundant-edge`. `%% order` rejects a boundary edge that points up, and
  `%% no-cycles` expands boundary edges to node pairs and names their lines. `brief` and
  `neighbors` show `via features --> core, line 31` for each pair and list the boundary edges
  (JSON `via`, `boundary_edges`), and `diff` reports them (`added_boundary_edges` and friends).
  `init` still writes node edges. An edge to a boundary with no node is a contract error.

- Facades: `%% facade <node>[, <node>]` marks a node that deliberately presents other nodes' items
  as its own. An importer outside it that imports a name through a re-export in one of its files
  depends on that file, and the walk does not go past it; the facade's own re-exports keep their
  edges to the definitions, and inside the node nothing changes. `exports` is judged at the facade
  node. A facade node that re-exports nothing is the new warning `stale-facade`; an unknown node
  or a node listed twice is a contract error with its line. `brief` shows `facade: ...` in its
  `rules:` block and JSON `rules.facades`.
- Lint marks findings at test sites: the text puts `(test code)` after the kind
  (`src/a.test.ts:3: error[undeclared-edge] (test code): ...`), JSON has `"test_only": true`, and a
  SARIF result has `"properties": {"testOnly": true}`, each only on a finding at a site written in
  test code (`undeclared-edge`, `private-symbol`, `upward-edge`). Other findings are unchanged.
- A dotted edge `a -.-> b` is no longer `planned-realized` when only test code uses it. It is the
  warning `test-only-edge` instead: the app does not use the dependency yet, and the message says to
  declare `-.->|test|` or `-->|test|` if tests alone should use it. One production site still makes
  it `planned-realized`; a dotted `|test|` edge realised by tests is unchanged.
- Re-exports: an import of a name through a module that re-exports it is attributed to the file
  that defines the name, so `use crate::ui::Tone;` with `pub use tone::Tone;` in `ui/mod.rs` is a
  dependency on `ui/tone.rs`, and that file can be its own node. Rust `pub use` (also `pub(crate)`,
  groups, `as`), TypeScript and JavaScript `export { X } from`, `export type`, `export *`, and
  Python `from .x import Y` in an `__init__.py` are followed, through chains, with cycle protection.
  A glob is followed only when exactly one source can define the name. Module imports, `*`, names
  defined in the module itself and names nothing explains stay on the module file, and the
  re-exporting module keeps its own edge. `exports` and `private-symbol` are judged at the
  definition, under its name. See "Re-exports" in DESIGN.md.
- `brief` and `init`: summary lines count in the singular when there is one (`1 error`, `1 edge`, `1 .arch file`), as `lint` does.
- README: rewritten in plain language (the idea, a worked example with real output, quick start, a contract cheat sheet linked to DESIGN.md). `tests/readme.rs` now fails when a README command or flag is not in the CLI, or a link or DESIGN.md anchor is missing.

- Layer order: a contract may have several `%% order` lines, each an independent chain, for repos
  with separate stacks. A boundary may be in several chains only if they agree on every pair they
  share; a contradiction is a contract error naming both lines. Upward-edge checks apply per
  chain, one finding per site. JSON `rules.order` is now a list of chains (it was one list).
- Release: the npm package is published through npm trusted publishing (an OIDC id-token from
  `.github/workflows/publish-npm.yml`), so no `NPM_TOKEN` secret is needed. `tests/release.rs` pins
  it, and the hand fix for dist 0.34's `uses: $/` path in the generated `release.yml`.
- Test isolation: `%% tests: isolated` makes a production import site of a test file the error
  `production-imports-test`, on any pair and inside one node, by the same test classification
  that decides `test_only` (see "Import kind"). `brief` shows `tests: isolated` in its `rules:`
  block (JSON `rules.tests_isolated`).
- Budgets: `%% budget <node>: fan-out <n>, files <n>, lines <n>` (any subset) limits a node, and
  exceeding a limit is the new warning `over-budget`, at the budget line, naming the measure, the
  limit and the actual value. Fan-out counts the distinct nodes the node depends on in production
  code, files and lines are the source files the node owns. `brief` and `neighbors` show
  `budget: fan-out 3/5, files 21/20 over` per node (JSON `budget`).
- No cycles: `%% no-cycles` makes the declared edges, test edges excluded, a DAG over nodes, and
  `%% no-cycles: boundaries` does the same for the boundary graph. A declared cycle is a contract
  error at the directive's line that lists the cycle with its edge lines. `brief` shows both lines
  in its `rules:` block (JSON `rules.no_cycles`, `rules.no_cycles_boundaries`).
- Layer order: `%% order: entry > engine > shared` lists boundaries from the top to the
  foundations, and an import from a node in a lower listed boundary to one in a higher boundary is
  the new error `upward-edge`, whatever arrows the contract draws. A declared arrow that points
  upward is a contract error at its line (a `-->|test|` edge may point up, and exempts its
  test-only sites). Nodes in one boundary or outside the listed ones are unconstrained. `brief`
  and `neighbors` show each node's layer and the order (JSON `layer`, `rules.order`).
- Type edges: `a -->|type| b` (and the planned `a -.->|type| b`) allow the dependency from
  type-only import sites (TypeScript `import type`, type-position `import()`, JSDoc types, Python
  `if TYPE_CHECKING:`) and nothing else. A runtime import on a pair with only a type edge is an
  `undeclared-edge` error that says only type-only imports are allowed; a type edge no type-only
  import realises is `stale-edge`; a dotted one a type-only import realises is `planned-realized`.
  The label `type, test` allows type-only or test-only sites. Rust, Swift and shell have no
  type-only imports. There is no warning for a solid edge realised only by type imports: `brief` and
  `neighbors` mark it `could be -->|type|` (JSON `type_candidate`). `brief`, `neighbors` and `diff`
  show the kinds (`type`, `planned-type`, `type-test`, `planned-type-test` in JSON).
- Package visibility: `brief` and `neighbors` list the packages each node's files use (name, kind,
  number of uses and how many are in test code), third party first, as `packages: lit
  (third-party, 4), node:fs (stdlib, 2)` in text and `packages` (`kind`, `name`, `count`, `tests`)
  in JSON, absent for a node that uses none. `where <file>` lists the package uses of a source file
  (`  package lit (third-party) line 3`, JSON `packages`). `init` drafts a `%% observed packages
  <node>: ..` comment per node with third-party packages in production code: a plain comment, a
  starting point that is never enforced until written as a `%% packages` rule.

- Package rules: `%% packages <node>: <name>, ...` is an allow-list of third-party packages and
  `%% forbid-packages <node>: <name>, ...` a deny-list of any package, the standard library
  included (`node:child_process`, `subprocess`, `lit`). A use that is not allowed, or is denied, is
  the error `forbidden-package` at the import line. A trailing `*` makes a prefix (`@scope/*`,
  `serde*`, `node:*`), several lines per node add up, the deny-list wins, an allow-list leaves the
  standard library alone, and `%% packages config:` (no name) allows no third-party package. Test
  code is exempt from both. An allow entry no non-test code uses is the warning `stale-package`.
  An unknown node, a malformed or contradictory line is a contract error with its line number.

- Package uses: every import of code outside the repository is recorded per file as a package use
  (`FileImports::packages`: name, kind `third-party` or `stdlib`, location, `test_only`), the data
  the coming package rules read. TypeScript, JavaScript, Svelte and HTML: a Node builtin is stdlib
  named `node:<module>` (`fs/promises` is `node:fs`), any other bare specifier is third-party named
  by its package (`@scope/pkg`, `pkg`); workspace packages, aliases and virtual modules are no
  package. Python: a module no import root resolves and no first-party name matches, stdlib by an
  embedded `sys.stdlib_module_names` of Python 3.13. Rust: `std`, `core`, `alloc` and the crates the
  nearest `Cargo.toml` lists. Swift: an `import` of a module no `Package.swift` target declares,
  stdlib when it is an Apple system framework on a documented list. Skipped references are unchanged:
  `undeclared-package` (TypeScript, JavaScript, Python namespace directories) is also a third-party
  use, and no other reason is a package.

- Contract map specificity: a glob that matches files by pattern now beats the subtree glob of
  its directory (`ui/src/components/*.test.tsx` over `ui/src/components/`, `src/*.ts` over `src/`),
  then a longer literal prefix wins (`src/a*.ts` over `src/*.ts`), then a longer literal suffix
  (`src/*.test.ts` over `src/*.ts`). Depth still comes first, and true ties stay contract errors.
- Ids are one namespace: a node and a `subgraph` with the same id is a contract error at the line of
  the second declaration (it was accepted silently). Two subgraphs with one id already were.
- A Vite alias to a build output (`mrc-wasm` to `engine/wasm/pkg`, no file in the repository) inside
  a directory a node owns now counts as a dependency on that node: an edge site of kind runtime with
  `via: "alias-to-build-output"` in JSON, so a solid edge is realised, a planned edge is
  `planned-realized`, and an undeclared one is `undeclared-edge`. It also stays listed as the
  skipped `alias-target-missing` reference. `brief` and `neighbors` count it as `alias-to-build-output`.
- Test edges: `a -->|test| b` (and the planned `a -.->|test| b`) allow the dependency from
  test-only import sites and nothing else. A production import on a pair with only a test edge is
  an `undeclared-edge` error that says only test imports are allowed; a test edge no test import
  realises is `stale-edge`; a solid edge realised only by test code is the new warning
  `test-only-edge` (declare it `-->|test|`). `init` writes an edge only tests use as `-->|test|`
  and leaves it out of the layer order. `brief`, `neighbors` and `diff` show the kind (`test`,
  `planned-test` in JSON); `a -- test --> b` is a contract error and other labels stay ignored.
- `init` drafts read as an architecture: nodes are grouped into `subgraph` boundaries by code unit
  and directory, labelled `id: description` where a Rust `//!` doc, a Python docstring, a JSDoc
  file block or a manifest description states one (else the path), written from entry points to
  foundations, with a `%% cycles: a <-> b` comment per dependency cycle (tests-only cycles named
  apart) and a summary comment. Presentation only: the nodes, tags and edges are unchanged and
  `lint` stays clean on a fresh baseline.
- Contract map: a `%% map <node>: <glob>, <glob>` line in the contract maps files to nodes, so a
  hand-designed diagram (even `docs/architecture.mmd`) needs no `.arch` files. The most specific
  glob wins and an equal tie is a contract error, `%% map <prefix>*: <dir>/` is the module form,
  a glob that matches nothing is the warning `stale-map`, and `.arch` files are not read once the
  contract has map lines (the warning `ignored-tag-files` lists them). `where` names the contract
  line and glob, `brief` and `neighbors` show the globs, and `init --map` writes the mapping as
  map lines instead of `.arch` files.
- Rust: `#[path = "b/impl.rs"] mod a;` places module `a` at that file (relative to the declaring
  file, with the inline-module and non-mod-rs rules), so `crate::a::..` resolves to it instead of
  producing a false edge to the crate root file. A `#[cfg(test)] #[path = ..] mod` makes its file
  test code.
- Rust: an inline module that has `use super::*;` (typically `#[cfg(test)] mod tests`) sees the
  names its parent binds, so `depgraph::build(..)` after `use crate::depgraph;` is recorded there
  (test-only inside `cfg(test)`). `use super::name;` re-imports the parent's binding.
- Initial proof of concept: contract parser, ownership tags, TypeScript, JavaScript, Python and
  Rust import extraction, `lint`, `init` and `where`.
- `brief`, `neighbors` and `diff`: a deterministic map of the architecture for agents, and a
  deterministic diff of contract changes for reviewers.
- Module nodes: `node: *` in a `.arch` file makes every module in that directory its own node, and
  `init` writes it when the source root directly holds two or more modules.
- Public surfaces: a `%% exports node: Name, Name` line in the contract declares what a node
  exposes, and the new `private-symbol` rule fails imports of anything else. `brief` and
  `neighbors` list the symbols each edge uses, and `diff` reports surface changes.
- Rust module bindings (`use crate::gitlab;`, `as gl`, `self` in a group) use no symbol; only a
  glob uses `*`, and `*` is always `private-symbol` for a node with a surface.
- An import is located at the line its statement starts on, not at its specifier.
- Every resolved import records its `kind` (`runtime`, `typeonly`, `embed`) and `test_only`. Rust
  `include_str!`, `include_bytes!` and `include!` of a source file are `embed` imports that use no
  symbol, and surfaces do not restrict them.
- Skipped references: undeclared packages, computed specifiers and embeds of non-source files are
  listed in `FileImports.skipped` instead of being dropped. A malformed `package.json` is ignored.
- TypeScript and JavaScript resolution: workspace packages imported by name (`exports`, `module`,
  `main`, `types`), tsconfig `references`, package `imports` (`#internal/*`), `.d.ts` probing,
  bundler query suffixes (`?raw`, `?url`), and every ancestor `package.json` for declared packages.
- `init` v3: every unit (crate, directory with a `package.json`, `tsconfig.json` or `jsconfig.json`,
  Python package) has its source directory split into module nodes, other units get prefixed ids
  (`node: ui-*`), the root group is tagged `scope: here` so new directories are `unmapped-file`,
  `__main__.py` and leading underscores are valid module names, and `dist/` and `@generated` files
  are excluded as `generated`. `init` counts asset imports like `lint`.
- Asset imports: a relative import of an existing non-source file (`./data.json`, `./style.css`) is a
  dependency on the node that owns it, with the new import kind `asset`. A relative import of a
  missing file of any extension is now `unresolved-import`. The import kind `typeonly` is now
  serialized as `type-only`.
- Svelte and HTML sources: `.svelte` files are read through their `<script>` elements (TypeScript
  with `lang="ts"`, else JavaScript) with the lines of the component. An `.html` or `.htm` file is
  source only when it holds a `<script` element; its inline scripts, `<script src>` and
  `<link rel="modulepreload">` are imports, root-absolute paths resolve against the Vite root and
  remote URLs are ignored. An existing `.svelte` file wins over `x.svelte.ts`, and an
  extensionless specifier finds a component after every TypeScript and JavaScript extension.
- Blind spots: the scan keeps a census of what it cannot see, the code files in a language it does
  not read (by extension, with lines), the files only `.driftwallignore` hides, excluded files, skipped
  references and unresolved imports, each attributed to its node. `brief` ends with a `blind spots`
  block and node lines carry their counts, `neighbors` lists a node's items (and its files with
  `--files`), `lint` and `init` print one `note:` line (and `lint --format json` gains `blind_spots`),
  and none of it changes an exit code. Edges show `(type-only)`, `(test-only)`, `(embed)`, `(asset)`
  or per-kind counts, imports of a module itself list `module` in `uses:`, and `neighbors --all-sites`
  prints every site. `where` accepts `--contract`, fails with `no such file` for a missing path and
  says what a non-source file is.
- Swift and shell sources. `.swift` files are read for `import` declarations, resolved through the
  targets of `Package.swift` (`.target`, `.executableTarget`, `.testTarget`, `.macro`, `.plugin`,
  default `Sources/<name>` and `Tests/<name>`) to the entry file of the module, and `init` makes one
  node per Swift target, named after it. `.sh`, `.bash` and `.zsh` files are read for `source` and
  `.` commands with literal paths, script-relative paths (`$(dirname "$0")`, `${BASH_SOURCE%/*}`,
  `ROOT="$(cd ... && pwd)"` variables) and globs; any other path is skipped as
  `dynamic-specifier`. Files with no extension whose first line is a `#!` shebang naming `sh`,
  `bash`, `zsh`, `dash` or Python are source too. `.githooks/` and `integrations/` are ignored by
  the repository's own `.driftwallignore`.
- `init` grouping: only the primary unit's source directory, Rust crates and Python packages get one
  node per module. Every other JavaScript unit (including one declared only by a `tsconfig.json`) is
  split by subdirectory, with the loose files of its source directory as one `scope: here` node. The
  root files are one `root` node when the root also has source directories. A test file (`*.test.*`,
  `*.spec.*`, `test_*.py`, `*_test.py`, `*_test.rs`, `*_tests.rs`) joins the module it tests, or else the
  node of its directory, and never makes a node of its own.
- Python namespace directories: a miss below a top-level directory with no `__init__.py` (for
  example `from vendorkit.core.x import Y` when `vendorkit/` is an installed package that the
  repository only extends) is no longer an `unresolved-import`. It is skipped as `undeclared-package`
  with a message; directories with an `__init__.py` keep the warning.
- `init` layer split: a node of 35 or more source files with at least one child directory holding 8 or
  more of them (and at most 4 such children) is cut one level further: one node per large child
  directory (`components-settings`, `components-ui`), the rest stays in the parent node.
- `init` fresh-baseline invariant: an asset owned by a name that only an asset derives (`app.css`
  beside `App.svelte`, `src/index.css`, a directory of fonts) is declared as a node, so `lint` right
  after `init` has no `undeclared-owner` skipped reference.
- Python file loaders: `importlib.machinery.SourceFileLoader(name, "<path>")` and
  `importlib.util.spec_from_file_location(name, "<path>")` with a literal path naming a repository
  file are runtime imports of that file; any other path is skipped as `dynamic-specifier`.
- The not-read census also counts `cmd` and `bat` files (`ps1` already was). The `init` and `lint`
  notes agree on a fresh baseline: the only skipped references `lint` alone could add,
  `undeclared-owner`, no longer arise from `init`'s own tags.
- Excluded files (vendored, minified, generated) are import targets: an import of one resolves to
  it, is a runtime import with symbols and an edge to the node that owns it (`Ownership::excluded_owners`),
  and is no longer a false `unresolved-import`. They are still never parsed or unmapped. `init`
  declares the same edges.
- Vite `resolve.alias` (object and array forms, literal paths) is applied after `tsconfig` `paths`.
  An alias whose target has no file in the repository (a build output) is skipped as the new
  `alias-target-missing`, naming the alias, the target and the node whose directory holds it, instead
  of `undeclared-package`.
- Rust: a file pulled in by `#[cfg(test)] mod x;` (and the modules it declares) and any `tests.rs`
  are test code. A destructured `require` or `await import` records the names it takes. JSDoc
  `import('x').T` types in `/**` comments are type-only imports. `unreachable-module` only names
  Python modules and packages.
- Vite config paths: `path.resolve('lit')` and `path.join('lit')` with a literal first argument are
  relative to the config directory, and `process.cwd()` is the config directory, so
  `alias: { w: path.resolve('wasm/pkg/w.js') }` is `alias-target-missing` instead of
  `undeclared-package`.
- `init` labels name paths that exist: the node of orphan tests is labelled with its directory
  (`src`, not `src/src`) and a node only an asset names with the asset's path (`src/index.css`).
- HTML `<link>` elements with a `rel` of `stylesheet`, `preload`, `prefetch`, `icon`,
  `apple-touch-icon` or `manifest` are asset references to their `href`, resolved like a script `src`.
- Vite virtual modules (`virtual:pwa-register`, a `\0` prefix) are ignored instead of being skipped
  as `undeclared-package`.
- TypeScript types: `let x: import("./a").T`, a field typed `import("./a").T` and `typeof import("./a")`
  are `type-only` imports using `T` (the first member) or `*`, not runtime `*`.
- Python `unreachable-module` also matches a dotted module nested below directories that hold no Python
  (`from controllers.generic.carry_ctl import X` with `vendorkit/controllers/generic/carry_ctl.py`): it is
  no longer a silent drop.
- `brief` lists the skipped references the `note:` line points to, grouped by reason with file:line, specifier
  and message (text capped at 20 with `+N more, see --format json`; JSON `blind_spots.skipped_references` is
  complete). A node that owns only assets or excluded files shows them (`app: src/app.css (0 source files,
  1 asset)`); `NodeSummary` JSON gains `assets`, `neighbors` gains an `assets:` line and JSON `asset_files`.
- Rust `include_str!`, `include_bytes!` and `include!` of a non-source file that a tag covers (`static/ui.css`,
  icons, fonts) are `embed` edges to its owner, as a TypeScript `?raw` import is; `embed-non-source` remains
  for a missing file, a path that leaves the repository and a file no tag covers.
- Folded entry files: an `__init__.py` with no statement but a docstring, and a `lib.rs` or `main.rs` with only
  comments, attributes and `mod` declarations, make no node of their own under `node: *` unless a module has
  their name (`src-mybot-mybot`, a trivial `lib` node). They are known files, in no owner map; `where` says
  `folded, no node`, and `init` tagless of this repository reproduces exactly the nodes of its contract.
- `init` reads the imports again when a Rust embed of an asset was skipped before the tags were known, so its
  note counts the same skipped references as `lint` on the baseline it writes.
- File references: `new URL('<literal>', import.meta.url)` in TypeScript, JavaScript, Svelte and HTML scripts is a dependency on the file it names, relative to the importing file: a source file is a `runtime` import that uses no symbol, any other file an `asset`. A directory, a missing file or a path outside the repository is the new skipped reason `file-reference-missing` (never a finding), and a non-literal first argument is `dynamic-specifier`.
- `brief` caps the skipped-reference list per reason (5 each, then `+N more, see --format json` under that reason) instead of 20 across all reasons, so a rare reason such as `alias-target-missing` is never hidden behind a common one.
- `init` no longer lets a module id such as `engine` (from `src/engine/`) share a name family with the ids of another directory (`engine-core-*` of a crate in `engine/`): the plain `node: *` of `src/` is then written as `node: src-*` (`src-engine`). Repositories without such a collision keep their ids.
- `where` names the owner of an excluded or ignored file (`excluded (generated), owned by route-table (via src/.arch)`; JSON `node` and `arch_file` carry it), says `tag file` for an `.arch` file and `contract` for the contract (JSON kinds `tag-file`, `contract`), and none of them is an asset any more.
- Excluded files are counted apart from assets: a node line reads `0 source files, 1 excluded`, `NodeSummary` JSON gains `excluded` (and `assets` counts assets only), `neighbors` gains an `excluded:` line and JSON `excluded_files` (`asset_files` lists assets only). The JSON `dirs` of a node is documented as paths: a directory, or the file of a one-file module.
