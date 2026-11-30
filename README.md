<p align="center"><img src="assets/logo.svg" width="128" alt="driftwall logo"></p>

# driftwall

driftwall stops architecture drift. You draw your architecture as a small diagram. driftwall reads
your code and fails the build when the code depends on something the diagram does not allow.

> Status: early (0.x). Published on npm; the contract format may still change between minor versions.

## The idea

Architecture drifts when code starts using parts it was never meant to use. People do it by
accident, and AI coding agents do it faster. Nobody notices until the design is gone.

With driftwall you write the design down once, in a file called `architecture.mmd`. That file is
your **contract**. It is a small [Mermaid](https://mermaid.js.org/) diagram:

- Each box is a **component** (the diagram calls it a node): one part of your code with one job,
  such as `ui`, `api` or `db`.
- Each arrow is an **edge**: a dependency you allow. `ui --> api` means "`ui` may import from
  `api`".
- No arrow means no permission.

driftwall reads the imports in your code, works out which component each file belongs to, and
compares the two. Any import the diagram does not allow is an error, with the file and line. Run it
in CI or a pre-commit hook and the architecture stays what you drew.

## A small example

A project with three components. The contract allows `ui` to use `api`, and `api` to use `db`.
Nothing allows `ui` to use `db` directly.

```text
flowchart LR
  ui["ui: screens"]
  api["api: request handlers"]
  db["db: storage"]
  ui --> api
  api --> db
  %% map ui: src/ui/
  %% map api: src/api/
  %% map db: src/db/
```

The three `%% map` lines say which folder belongs to which component. They are Mermaid comments,
so the diagram still renders anywhere.

Now `src/ui/screen.ts` imports from `db`:

```ts
import { post } from "../api/handler";
import { save } from "../db/store";
```

```sh
driftwall lint .
```

```text
src/ui/screen.ts:2: error[undeclared-edge]: `ui` imports `db` (src/db/store.ts) but architecture.mmd declares no edge ui --> db
  hint: remove the import, or ask the user to approve adding the edge to the contract
driftwall: 1 error, 0 warnings
```

The exit code is 1, so CI fails. Remove the import (or, if the design really changed, add
`ui --> db` to the contract on purpose) and it passes:

```text
driftwall: clean
```

## Install

With npm:

```sh
npm install --global driftwall
```

Or run it once without installing: `npx driftwall lint .`

The npm package downloads the matching binary in a `postinstall` script. pnpm runs no install
scripts unless told to, so allow it (`pnpm.onlyBuiltDependencies: ["driftwall"]` in `package.json`, or
`allowBuilds` in newer pnpm). A pnpm `minimumReleaseAge` setting also holds back a release published
in the last hours; exclude `driftwall` from it if you want a new version at once.

Prebuilt binaries for macOS and Linux (x86_64 and arm64) are on the
[releases page](https://github.com/phanshiyu/driftwall/releases), along with a shell installer.
To build from source you need Rust 1.90 or newer:

```sh
cargo install --git https://github.com/phanshiyu/driftwall
```

Windows is untested. See [docs/RELEASING.md](docs/RELEASING.md) for how releases are made.

## Quick start

Inside an existing repository:

```sh
driftwall init . --map
driftwall lint . --strict
```

`init` reads your code and writes a first `architecture.mmd`, with `%% map` lines that tie folders
to components. The draft lints clean at once because it declares every dependency the code already
has. That is a snapshot, not a design. Open the file, then:

1. Merge or rename components until each one has a single job.
2. Delete arrows you do not want. Lint will now report the code that breaks them.
3. Fix that code, or leave it as visible debt.

Add `driftwall lint .` to CI or a pre-commit hook. Exit codes: `0` clean, `1` violations, `2` the
tool itself failed (bad diagram syntax, unreadable file, bad arguments).

### Pick an architecture

Rather than start from what the code does, start from the architecture you want. `init --suggest`
measures how far your code is from each built-in style (`layered`, `hexagonal`, `clean`,
`feature-slices`) and writes nothing:

```sh
driftwall init --suggest .
driftwall init --style layered .
driftwall lint .
```

`--style` writes that style as the contract: its own allowed arrows and `%% map` lines for the
folders it recognises. What the code does that the style does not allow is not declared, so `lint`
reports it, and that list is your migration backlog.

### Adopting on a repo with existing debt

A contract that leaves existing debt undeclared makes `lint` fail until it is all fixed. Record the
debt once, then fail CI only on new debt:

```sh
driftwall lint . --write-baseline driftwall-baseline.txt
driftwall lint . --baseline driftwall-baseline.txt --strict
```

The baseline counts findings per key, so debt cannot grow inside an entry that is already recorded.
Fixing debt never fails; with `--strict`, an entry that has room to spare is a `stale-baseline`
warning until you shrink the file by writing it again. `driftwall diff --base main --baseline
driftwall-baseline.txt --exit-code` lets a reviewer see, and CI require approval for, debt added.
See [Debt baseline](docs/DESIGN.md#debt-baseline).

## Languages

driftwall reads imports in TypeScript, JavaScript, Python, Rust, Swift, Go, shell, Svelte and HTML
files that have a `<script>` element. Other files are not read. The exact file extensions are in
[Source languages by file](docs/DESIGN.md#source-languages-by-file).

## Commands

| Command | What it does |
| --- | --- |
| `driftwall lint [PATH]` | Check the code against the contract. Flags: `--contract FILE`, `--format text\|json\|sarif`, `--strict` (warnings fail too), `--baseline FILE`, `--write-baseline FILE`. |
| `driftwall init [PATH]` | Write a first contract for an existing repository. Flags: `--depth N`, `--contract FILE`, `--map`, `--no-tags`, `--force`. With `--suggest` it ranks the built-in architectures; `--style ID` writes one. |
| `driftwall where FILE` | Show which component owns a file, and why. Flags: `--root DIR`, `--contract FILE`, `--format text\|json`. |
| `driftwall brief [PATH]` | Print the whole architecture and its current state. Made for agents. Flags: `--contract FILE`, `--format text\|json`. |
| `driftwall neighbors NODE [PATH]` | Print one component with every edge in or out, and the file and line of each import. Flags: `--contract FILE`, `--format text\|json`, `--files`, `--all-sites`. |
| `driftwall diff --base REF [PATH]` | Show how the contract changed since a git ref, so a human can review it. Flags: `--contract FILE`, `--format text\|json`, `--exit-code` (exit 1 on any change), `--baseline FILE` (also report debt added). |
| `driftwall render [PATH]` | Print a generated Mermaid picture of the contract, from the contract alone. Flags: `--contract FILE`, `--format mermaid|svg` (`svg` is driftwall's own drawing: layers as horizontal bands, every id and arrow kind, and with `--built` edge status, budget bars and finding counts), `--depth N` (boundaries at depth N as one box each), `--focus BOUNDARY` (one boundary in full, the rest as boxes), `--short-labels` (labels cut at the first `:`), `--built` (read the repository's ownership: a part that owns no file is dashed and marked `(no files)`, an arrow to it is dotted), `--update FILE.md` and `--check FILE.md` (keep `<!-- driftwall render -->` blocks of a Markdown file current; `--check` exits 1 when one is stale). |
| `driftwall studio [PATH]` | Edit the contract in a local browser editor (127.0.0.1, behind a random token; writes only the contract). Flags: `--contract FILE`, `--port N`, `--no-open`, and for agents `--propose FILE\|-` (review a proposed contract: exits 0 when you accept, 1 when you reject or do not decide within `--timeout SECS`, one JSON line on stdout), `--message TEXT`, `--focus ID\|A->B`. |

To keep an overview in your docs that cannot drift, put a block in a Markdown file and let CI check
it ([Contract picture](docs/DESIGN.md#contract-picture)):

```md
<!-- driftwall render --depth 1 -->
<!-- driftwall render end -->
```

```sh
driftwall render --update docs/architecture.md   # fills every block with a ```mermaid picture
driftwall render --check docs/architecture.md    # in CI: exits 1 naming each stale block
```

Run `driftwall <command> --help` for the details. Output for the example above:

```sh
driftwall where src/ui/screen.ts
```

```text
src/ui/screen.ts: ui (via architecture.mmd:7 (map src/ui/))
```

```sh
driftwall brief .
```

```text
driftwall: 3 nodes, 2 edges (2 implemented, 0 planned), 1 error, 0 warnings
nodes:
  api: src/api/ (1 file)
  db: src/db/ (1 file)
  ui: src/ui/ (1 file)
edges:
  api --> db (1 import) uses: save
  ui --> api (1 import) uses: post
  ui --> db (1 import) UNDECLARED uses: save
blind spots: none
```

```sh
driftwall neighbors api .
```

```text
node: api
label: api: request handlers
dirs: src/api/
files: 1
outgoing:
  api --> db (1 import) uses: save
    src/api/handler.ts:1
incoming:
  ui --> api (1 import) uses: post
    src/ui/screen.ts:1
blind spots: none
```

## What you can write in a contract

Every line is a Mermaid edge or a Mermaid comment, so the file still renders as a diagram. Full
syntax and behaviour are in [docs/DESIGN.md](docs/DESIGN.md).

| Write | Meaning | Reference |
| --- | --- | --- |
| `a --> b` | `a` may depend on `b`. An arrow with no import behind it is a warning. | [Contract format](docs/DESIGN.md#contract-format) |
| `a -.-> b` | Planned dependency, allowed until built. | [Contract format](docs/DESIGN.md#contract-format) |
| `features --> core` | An end may be a subgraph: every node in `features` may depend on every node in `core`. Works with every arrow here. | [Boundary edges](docs/DESIGN.md#boundary-edges) |
| `a -->\|test\| b` | `a` may use `b` from test code only. | [Test edges](docs/DESIGN.md#test-edges) |
| `a -->\|type\| b` | `a` may use `b`'s types, not its runtime code. | [Type edges](docs/DESIGN.md#type-edges) |
| `%% map ui: src/ui/` | Map files to a component, with no extra files. (`.arch` tag files still work.) | [Contract map](docs/DESIGN.md#contract-map--map) |
| `%% exports api: post` | Only these names of `api` may be imported from outside. | [Symbols and public surfaces](docs/DESIGN.md#symbols-and-public-surfaces) |
| `%% order: entry > engine > shared` | Layers, top to bottom. Imports may not point upward, even with no arrow drawn. | [Layer order](docs/DESIGN.md#layer-order) |
| `%% order open: app > features > core` | Open layers: each layer may use any layer below with no arrow. An arrow from a layer to a lower one limits that pair of layers to the arrows you draw. | [Open order](docs/DESIGN.md#open-order) |
| `%% deny ui: core` | In an open chain, `ui` may never use `core`, though the chain allows it. An import is `denied-edge`, and an arrow for the pair is an error. | [Denial](docs/DESIGN.md#denial) |
| `%% isolated: features` | The children of `features` (feature boundaries nested inside it, or nodes in it) may not depend on each other, and no arrow can allow it. Subgraphs may nest. | [Isolated boundaries](docs/DESIGN.md#isolated-boundaries), [Nested boundaries](docs/DESIGN.md#nested-boundaries) |
| `%% each features: controller --> service` | The same arrows inside every feature of `features`, written once: each child boundary `billing` gets `billing-controller --> billing-service`, skipped where it lacks a part. An end may also be a declared id: `view --> ui` lets only the view of each feature use `ui`. A role no feature has is an error. | [Edge templates](docs/DESIGN.md#edge-templates) |
| `%% each features: packages service: serde`, `forbid-packages view: sqlx`, `deny view: request` | Package rules and denials for the part of every feature, one line each: `billing-service` and `search-service` get the allow-list, each view the deny-list, each view may not use `request`. A part a feature lacks is skipped, a role no feature has is an error, and each expansion is checked like the written rule. | [Edge templates](docs/DESIGN.md#edge-templates) |
| `%% each features: map src/features/{child}/` | The map lines of every feature, written once: each child boundary `billing` gets `%% map billing-*: src/features/billing/`, so `src/features/billing/service/` is the node `billing-service`. The nodes stay drawn in each feature's subgraph. A new folder with no subgraph stays an unmapped file, and the finding says to draw it. | [Edge templates](docs/DESIGN.md#edge-templates) |
| `%% no-cycles` | The declared arrows may not form a cycle. | [No cycles](docs/DESIGN.md#no-cycles) |
| `%% budget lint: fan-out 5, files 20, interface 8` | Warn when a component grows past a limit (`fan-out`, `files`, `lines`, `interface`: how many of its symbols other components use). | [Budgets](docs/DESIGN.md#budgets) |
| `%% tests: isolated` | Production code may not import test files. | [Test isolation](docs/DESIGN.md#test-isolation) |
| `%% facade ui-lib` | Callers of a re-exporting module depend on it, not on what it re-exports. Pair it with `%% exports ui-lib: ...`: without a surface every re-exported name is public, and `facade-without-exports` warns. | [Re-exports](docs/DESIGN.md#re-exports) |
| `%% packages db: sqlx` | A component may use only these outside packages. | [Package rules](docs/DESIGN.md#package-rules) |
| `%% forbid-packages domain: subprocess, askama` | A component may never use these packages. Write a name as the code imports it: `subprocess` for Python, `askama` or `serde_json` for a Rust crate. | [Package rules](docs/DESIGN.md#package-rules) |

Every kind of finding, with its severity, is listed in
[Rules (violation kinds)](docs/DESIGN.md#rules-violation-kinds). `lint` prints `text`, `json`
(stable, for agents) or `sarif` (for code scanning).

## driftwall studio

`driftwall studio` opens a local visual editor of the contract: a map that zooms like a map (layers
and boundaries, then nodes, then a node's files, interface and packages), the lint findings, the
source, and every edit written back as a minimal change to `architecture.mmd`. Drag from a node to
another to add an edge, double click to rename, Cmd/Ctrl+Z to undo. It serves `127.0.0.1` only,
behind a random token, and writes nothing but the contract. It prints the URL, the contract path
and how to stop on stderr, and the page opens while the first scan of a large repository runs.
It works on a phone too: pinch and drag the map, tap a node for its summary, pull the sheet up for the
full form. The server listens on `127.0.0.1` only, so a phone reaches it through a port forward.

![The contract of this repository, zoomed out](docs/studio-overview.png)

![Inside the `lint` node](docs/studio-street.png)

## Use it with AI coding agents

Agents drift fastest, so give them the contract up front and check their work:

- `driftwall brief` prints the architecture in one call, and `driftwall neighbors NODE` zooms in
  on one component.
- `driftwall lint . --format json` gives machine-readable findings with file and line.
- [integrations/claude-code](integrations/claude-code) holds a Claude Code skill and hooks. One
  injects the contract at session start. One blocks the agent from finishing while lint fails.
- **Edit visually / let agents propose.** `driftwall studio` opens a local editor of the contract.
  An agent that wants a contract change runs `driftwall studio --propose new.mmd --message "why"`
  instead of editing the file: you see the change on the drawing, edit it, and accept or reject it,
  and the command prints one JSON line with the decision. The opt-in hook
  `contract-review.sh` makes that the only way to change the contract.

## This repository follows its own contract

driftwall was designed diagram first, and this repository is checked against the diagram below on
every commit. The pre-commit gate and CI both run `driftwall lint .`, and a test fails if the
diagram stops matching [`architecture.mmd`](architecture.mmd).

<!-- architecture:start -->
```mermaid
%% driftwall architecture contract.
%% Solid arrow  (-->)  = implemented dependency, enforced.
%% Dotted arrow (-.->) = planned dependency, tolerated until built.
flowchart LR

  subgraph engine["Engine"]
    drawing["drawing: layout and SVG of a contract"]
    studio["studio: local editor server, review mode"]
    studio-ui["studio-ui: the editor in the browser"]
    init["init: baseline generator"]
    styles["styles: the built-in architectures and how well each fits"]
    lint["lint: reconcile code graph vs diagram"]
    views["views: brief, neighbors, where, diff"]
  end

  subgraph entry["Entry"]
    cli["cli: args, exit codes"]
  end

  subgraph output["Output"]
    report["report: text, json, sarif"]
  end

  subgraph shared["Shared"]
    code["code: what was read from the repository: imports, owners, files"]
    contract["contract: what the contract says: nodes, edges, rules, maps"]
    results["results: what the commands answer: findings, views, baselines"]
  end

  subgraph sources["Sources"]
    subgraph reading["Reading code"]
      subgraph languages["Languages"]
        go["go: imports, go.mod modules, packages"]
        python["python: imports, roots, stdlib"]
        rust["rust: use paths, modules, Cargo"]
        shell["shell: source and script references"]
        swift["swift: imports, SwiftPM targets"]
        web["web: TS, JS, Svelte, HTML; tsconfig, vite, workspaces"]
      end
      imports["imports: collect a repo's imports, one language at a time"]
      syntax["syntax: tree-sitter specs, statements, shared resolution"]
    end
    diagram["diagram: parse + render contract"]
    markup["markup: HTML and Svelte script scanner"]
    ownership["ownership: walk, maps, ignores"]
  end

  tests["tests: end-to-end, through the binary and the library"]

  cli --> code
  cli --> contract
  cli --> diagram
  cli --> drawing
  cli --> studio
  cli --> init
  cli --> styles
  cli --> lint
  cli --> report
  cli --> results
  cli --> views
  code --> contract
  diagram --> contract
  drawing --> contract
  studio --> contract
  studio --> diagram
  studio --> drawing
  studio --> lint
  studio --> results
  studio --> studio-ui
  studio --> views
  diagram --> results
  imports --> code
  imports --> syntax
  init --> code
  init --> contract
  init --> diagram
  init --> imports
  init --> ownership
  init --> results
  lint --> code
  lint --> contract
  lint --> diagram
  lint --> imports
  lint --> ownership
  lint --> results
  ownership --> code
  ownership --> contract
  ownership --> markup
  report --> code
  report --> contract
  report --> results
  results --> code
  results --> contract
  styles --> contract
  styles --> diagram
  styles --> lint
  styles --> ownership
  styles --> results
  syntax --> code
  tests -->|test| code
  tests -->|test| contract
  tests -->|test| diagram
  tests -->|test| drawing
  tests -->|test| studio
  tests -->|test| imports
  tests -->|test| init
  tests -->|test| styles
  tests -->|test| lint
  tests -->|test| ownership
  tests -->|test| report
  tests -->|test| results
  tests -->|test| views
  views --> code
  views --> contract
  views --> diagram
  views --> lint
  views --> ownership
  views --> results
  web --> markup
  imports --> languages
  languages --> code
  languages -->|test| imports
  languages --> syntax

  %% exports imports: Facades, FileImports, ImportsError, collect_with_assets, collect_with_facades, swift_targets

  %% order: entry > output > engine > sources > shared
  %% isolated: languages
  %% no-cycles
  %% no-cycles: boundaries
  %% tests: isolated
  %% facade imports
  %% budget cli: fan-out 11, files 15, lines 1950
  %% budget code: files 8, lines 1100, interface 26
  %% budget contract: files 8, lines 2300, interface 33
  %% budget diagram: fan-out 2, files 30, lines 12500, interface 10
  %% budget drawing: fan-out 1, files 14, lines 4500, interface 10
  %% budget go: fan-out 2, files 10, lines 1600, interface 6
  %% budget imports: fan-out 8, files 30, lines 5800, interface 6
  %% budget init: fan-out 6, files 23, lines 5700, interface 5
  %% budget lint: fan-out 6, files 30, lines 7400, interface 10
  %% budget markup: lines 700, interface 3
  %% budget ownership: fan-out 3, files 18, lines 5800, interface 12
  %% budget python: fan-out 2, files 17, lines 3800, interface 8
  %% budget report: fan-out 3, files 17, lines 5300, interface 22
  %% budget results: fan-out 2, files 14, lines 3000, interface 44
  %% budget rust: fan-out 2, files 24, lines 4300, interface 11
  %% budget shell: fan-out 2, files 8, lines 1100, interface 4
  %% budget studio: fan-out 7, files 14, lines 3500, interface 3
  %% budget studio-ui: files 28, lines 6200
  %% budget styles: fan-out 5, files 6, lines 1500, interface 4
  %% budget swift: fan-out 2, files 10, lines 1400, interface 8
  %% budget syntax: files 12, lines 900, interface 30
  %% budget views: fan-out 6, files 13, lines 2300, interface 11
  %% budget web: fan-out 3, files 37, lines 8200, interface 18

  %% packages cli: anyhow, clap, tempfile
  %% packages diagram: serde, thiserror
  %% packages imports: rayon, thiserror, tree_sitter
  %% packages drawing: serde
  %% packages studio: getrandom, serde, serde_json, thiserror
  %% packages studio-ui:
  %% packages go: tree_sitter, tree_sitter_go
  %% packages init: serde, serde_json, thiserror, toml
  %% packages lint: thiserror
  %% packages markup:
  %% packages contract: serde, thiserror
  %% packages code: serde
  %% packages results: serde, thiserror
  %% packages ownership: ignore, thiserror
  %% packages python: jsonc_parser, serde_json, toml, tree_sitter, tree_sitter_python
  %% packages report: serde, serde_json, thiserror
  %% packages rust: rayon, serde, toml, tree_sitter, tree_sitter_rust
  %% packages shell: tree_sitter, tree_sitter_bash
  %% packages swift: tree_sitter, tree_sitter_swift
  %% packages styles: thiserror
  %% packages syntax: tree_sitter
  %% packages views: thiserror
  %% packages web: jsonc_parser, serde, serde_json, tree_sitter, tree_sitter_javascript, tree_sitter_typescript

  %% map cli: src/cli/, src/lib.rs
  %% map lint: src/lint/
  %% map init: src/init/
  %% map styles: src/styles/
  %% map diagram: src/diagram/
  %% map ownership: src/ownership/
  %% map imports: src/reading/imports/
  %% map tests: tests/
  %% map views: src/views/
  %% map web: src/reading/languages/web/
  %% map drawing: src/drawing/
  %% map studio-ui: src/studio/ui/
  %% map studio: src/studio/
  %% map go: src/reading/languages/go/
  %% map python: src/reading/languages/python/
  %% map rust: src/reading/languages/rust/
  %% map swift: src/reading/languages/swift/
  %% map shell: src/reading/languages/shell/
  %% map syntax: src/reading/syntax/
  %% map markup: src/markup/
  %% map code: src/code/
  %% map contract: src/contract/
  %% map results: src/results/
  %% map report: src/report/
```
<!-- architecture:end -->

## Learn more

- [docs/DESIGN.md](docs/DESIGN.md): the full specification and rule reference.
- [docs/dogfood/README.md](docs/dogfood/README.md): driftwall used on nine real repositories.
- [docs/RELEASING.md](docs/RELEASING.md): how releases are built.
- [CHANGELOG.md](CHANGELOG.md): what changed.

## License

[MIT](LICENSE).
