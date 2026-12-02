# driftwall design

driftwall enforces that `architecture.mmd` is the source of truth for a codebase. It extracts the
real import graph, compares it with the diagram, and reports every disagreement with a file and
line an agent can act on.

## Contract format

`architecture.mmd` is a strict subset of Mermaid `flowchart`. Anything outside the subset is a
hard error with a line number. Silently ignoring syntax would let a typo become a missing edge.

Mermaid removes a comment line only when text follows `%%` (its pattern needs one character after
it), and a stray `%%` before the `flowchart` header then fails to parse, so GitHub and other
renderers cannot draw the file. A line before the header that is exactly `%%`, with nothing after
it (not even spaces; a `\r\n` line end counts as nothing, since Mermaid turns it into `\n` first), still parses but is a `bare-comment` warning, one per line, keyed by
the line number. Use a blank line or `%% <text>`; after the header a bare `%%` draws fine.

Mermaid also rejects some things the grammar here accepts, checked against Mermaid 11. They parse
and lint, and are warnings so that a contract GitHub cannot draw is not left unnoticed:

- **`undrawable-id`**, one per node or boundary id Mermaid cannot parse, keyed by the id and located
  at the line that declares it: the words `class`, `style`, `graph`, `click`, `call`, `href`,
  `interpolate`, `linkStyle`, `classDef`, `end`, `subgraph` and `flowchart`; an id that starts with
  `end-`, `graph-`, `style-`, `class-`, `subgraph-`, `flowchart-`, `interpolate-`, `linkStyle-` or
  `classDef-` (but not `click-`, `call-` or `href-`); and an id with `--` in it. The check is case
  sensitive: `End`, `endx`, `a-end`, `default`, `styles` and `end_user` are fine. A boundary also
  cannot be `default` or `default-<x>`. (`end`, `flowchart` and `subgraph` are still contract errors as
  node ids, at the line that declares them.) `init` never writes such an id.
- **`undrawable-label`**, one per line, keyed by the line number and located at it: an edge label
  that is empty (`a -->|| b`) or, outside a leading `"quoted text"`, has a `"`, a parenthesis, a
  square bracket or a curly brace (`|uses (x)|`, `|x[1]|`, `|{x}|`, `|say "hi"|`); a node label or
  `subgraph` label that is empty (`a[""]`); and a comment line that starts with `%%{`, which Mermaid
  reads as a directive and fails on unless it is `%%{name ...}%%` closed on the same line. A
  `%%{` line is flagged wherever it stands, although Mermaid only fails on some after the header.
  `render` never writes any of these: an empty label is drawn as the id, and the edge labels it
  writes are `type` and `test` only.

```
%% Comment lines start with %% and must be on their own line (no trailing comments).
%% Direction is LR, RL, TB or BT and must be the first statement.
flowchart LR
  subgraph shared["Shared"]
    model["model: ids, edges"]
  end
  %% node: id["label"] or a bare id. Boundaries group nodes and may nest, see "Nested boundaries".
  %% An edge may name one.
  %% Planned edge, tolerated until built:
  lint -.-> model
  %% Implemented edge, must be backed by code:
  cli --> lint
  %% Optional label, ignored by the linter (except `test`, see below):
  cli -->|label| report
  %% Test-only edge: allows only test imports, see "Test edges":
  lint -->|test| model
  %% Type edge: allows only type-only imports, see "Type edges":
  cli -->|type| report
  %% Boundary edge: an endpoint may be a subgraph id, see "Boundary edges":
  entry --> shared
```

- Node ids match `[A-Za-z][A-Za-z0-9_-]*`. Labels are display only.
- Ids are one namespace, as in Mermaid, where a node and a subgraph with one id are the same
  thing. A node id and a boundary (subgraph) id must therefore differ, whichever is declared
  first, and two subgraphs cannot share an id either (as two nodes cannot). Each is a contract
  error at the line of the second declaration, naming the first: `line 3: `shared` is already
  declared as a boundary on line 2` (or `as a node`).
- Edge endpoints must be declared nodes or boundaries (`subgraph` ids), see "Boundary edges". Chained
  edges (`a --> b --> c`) and `&` fan-out are errors.
- `-->` is `EdgeKind::Implemented`. `-.->` is `EdgeKind::Planned`. With the label `test`
  (`-->|test|`, `-.->|test|`) they are `EdgeKind::Test` and `EdgeKind::PlannedTest`, see "Test edges".
- With the label `type` (`-->|type|`, `-.->|type|`) they are `EdgeKind::Type` and
  `EdgeKind::PlannedType`, see "Type edges". The label `type, test` (either order, spaces around the
  comma optional) is both: `EdgeKind::TypeTest` and `EdgeKind::PlannedTypeTest`. Each word is matched
  after trimming spaces and exactly, and a label is meaningful only when every comma-separated word
  is `type` or `test`; a word twice (`type, type`) is a contract error, not a plain label.
- Any other label is display only and ignored, as before (`Test`, `tests` and `type, helper` are
  plain labels). The Mermaid form with the text inside the
  arrow (`a -- test --> b`) is not supported and stays a contract error like any syntax outside the
  subset: there is one spelling of a label, so there is one spelling of a test or type edge.
- A pair of nodes has at most one edge, whatever the kinds: `a --> b` with `a -->|test| b` is
  the existing duplicate-edge error. A solid edge already allows test imports, so the test edge would
  be redundant, and a test edge beside a solid one would be contradictory; an error says it clearly
  and a warning would let the contract mean two things.
- Edges between nodes in different boundaries are normal. A boundary may carry an edge, which is
  shorthand for the node edges between its members, see "Boundary edges".
- A comment whose first word is `exports` is the surface directive (see "Symbols and public
  surfaces"), and one whose first word is `map` is the mapping directive (see "Contract map").
  The comments whose first word is `order:` or `order open:` (see "Layer order"), `isolated:` (see
  "Isolated boundaries"), `each` (see "Edge templates"), `deny` (see "Denial"), `no-cycles` or `no-cycles:` (see "No cycles"), `budget` (see "Budgets") `tests:` (see "Test isolation") or `facade` (see "Re-exports") are the rule directives
  of "Contract rules". The colon must follow the word directly, so a comment such as `%% tests -->
  ...` stays plain. The comments whose first word is `packages` or `forbid-packages` are package rules (see
  "Package rules"). Every other comment is plain.

### Test edges

A test edge, `a -->|test| b`, allows the dependency of `a` on `b` from test code only. Without
it a contract cannot allow a parity test or a fixture to cross a boundary without also permitting
production code to do so. It uses the `test_only` flag of every import site (see "Import kind").

- A test-only site on the pair is allowed, like on a solid edge.
- A site that is not test-only, on a pair whose only edge is a test edge, is an `undeclared-edge`
  error. No new kind: the production dependency really is undeclared, so the finding and its hint
  (remove the import, or ask to approve the edge) are those of any undeclared edge, and tools that
  know the rule keep working. The message differs: "... but architecture.mmd declares only a test
  edge a -->|test| b, which allows test imports only". Each production site is one finding.
- A solid test edge with no site at all is `stale-edge`, exactly like a solid edge (the message
  names the arrow `-->|test|`). Production sites do not realise it: a test edge with production
  sites only is stale as well as each site being an error.
- A solid edge whose every site is test-only is `test-only-edge`, a warning: "edge a --> b is
  realised only by test code; declare it `-->|test|`". A solid edge with no site is stale instead.
  `--strict` fails on it like on any warning. driftwall's own contract has no such edge.
- A dotted test edge, `a -.->|test| b`, is the planned form: tolerated while no code uses it,
  allowing test sites only. When test sites realise it, it is `planned-realized` ("promote it to
  `-->|test|`"). Production sites on it are `undeclared-edge` like above.
- A dotted edge with no label, `a -.-> b`, is realised only by production code. A site written in
  test code does not realise it: the app does not use the dependency, a test does. When every site
  of the pair is test-only the finding is not `planned-realized` (which would say "make it solid")
  but `test-only-edge`, a warning: "planned edge a -.-> b is used only by test code; the app does
  not use it yet; declare it `-.->|test|` or `-->|test|` if that is intended". The hint says the
  same. Test sites on the dotted edge are still allowed, as on any dotted edge, and one production
  site makes it `planned-realized` as before. A dotted boundary edge is judged the same way over all the pairs it covers: only test sites under it is `test-only-edge`, one production site under it is `planned-realized`. A planned `|test|` edge, and a planned `|type|` edge,
  keep their rules above and below.

`brief` and `neighbors` draw a test edge `a -->|test| b` and a dotted one `a -.->|test| b`. The
`brief` summary line counts `implemented`, `planned` and, only when there is one, `test` edges (a
dotted test edge counts as planned). In JSON the edge `kind` is `implemented`, `planned`, `test` or
`planned-test`, the same names `diff` uses: its text writes a changed or listed test edge as
`a -->|test| b (test)`, and a change between kinds is a change, like planned to implemented. An
edge code uses on a pair with only a test edge keeps the declared kind in `brief`; each
production site shows as one `undeclared-edge` finding in `lint`.

### Type edges

A type edge, `a -->|type| b` (planned: `a -.->|type| b`), allows the dependency of `a` on `b` through
type-only import sites only: a node may use another's types and not its runtime code. It uses the
`kind` of every import site (see "Import kind") and mirrors "Test edges", and the findings are the
same ones with the same hints.

- A site of kind `type-only` on the pair is allowed. That is what the import kind rules classify:
  TypeScript and JavaScript `import type`, `export type ... from`, all-`type` specifier lists,
  imports in declaration files, `import("x")` in a type position, JSDoc type imports, and Python
  imports inside `if TYPE_CHECKING:` (or `if typing.TYPE_CHECKING:`), which the import kind rules
  already classify as type-only. Rust and Swift have no type-only import, so a type edge between
  nodes written in them is never realised: every site is a finding and the edge is stale. The same
  holds for shell, embeds and assets: their sites are `runtime`, `embed` or `asset`, not `type-only`.
- Any other site on a pair whose only edge is a type edge (kind `runtime`, `embed` or `asset`) is an
  `undeclared-edge` error, one finding per site, with no new kind. The message says it plainly: "...
  but architecture.mmd declares only a type edge a -->|type| b, which allows type-only imports
  only".
- A solid type edge with no type-only site is `stale-edge` (the message names the arrow
  `-->|type|`): runtime sites do not realise it, so a type edge with runtime sites only is stale as
  well as each site being an error. A dotted type edge is tolerated without sites; when a type-only
  site realises it, it is `planned-realized` ("promote it to `-->|type|`").
- `type` and `test` are independent restrictions on the site, and the label `type, test` allows the
  union: a site is allowed when it is type-only or test-only. In practice, production code may
  import the target's types, and test code may import anything from it. `-->|type|` alone does not
  let tests import runtime code (`a.test.ts` importing `b` at runtime is an `undeclared-edge`), and
  `-->|test|` alone does not let production import types. A site that is test-only and type-only is
  allowed on all three labels. `type, test` is stale when no site is type-only or test-only, and a
  `test-only-edge` warning never applies to it. The intersection ("type-only and test-only") is not
  a label: it adds nothing a `test` edge does not allow in practice.
- A solid edge realised only by type imports is not a warning: whether it should be `-->|type|` is a
  design choice, so driftwall stays quiet (the warning would force every design). `brief` and
  `neighbors` mark such an edge instead, see below. `--strict` is unaffected.

`brief` and `neighbors` draw a type edge `a -->|type| b`, `a -.->|type| b` and `a -->|type, test| b`.
The `brief` summary line counts `implemented`, `planned` and, only when there is one, `test` and
`type` edges: a dotted type or test edge counts as planned, and a `type, test` edge as `type`. In
JSON the edge `kind` is `type`, `planned-type`, `type-test` or `planned-type-test` besides the four
existing names, and `diff` writes them the same way (`a -->|type| b (type)`). An edge declared
`-->` (solid, unrestricted) whose every site is type-only, and which has at least one site, is marked
`could be -->|type|` after its annotations in `brief` and `neighbors` text, and has
`"type_candidate": true` in JSON (absent otherwise), so a designer can choose to tighten it.

### Nested boundaries

A `subgraph` may contain another `subgraph`, to any depth, each closed by its own `end`:

```
flowchart LR
  subgraph features["Features"]
    subgraph billing["Billing"]
      billing-controller
      billing-service
    end
    subgraph search["Search"]
      search-service
    end
    features-shell
  end
```

- Membership is transitive. A node belongs to the boundary it is written in and to every boundary
  around that one: `billing-service` is a member of `billing` and of `features`. The members of a
  boundary are the nodes declared between its `subgraph` line and its `end`, at any depth. A boundary
  with no node at any depth has no members (an edge to it is a contract error, see "Boundary edges").
- Ids are one namespace across nodes and boundaries at every level: the id rules of "Contract
  format" apply to a boundary however deep it sits, and a boundary cannot reuse the id of one that
  contains it or of one beside it.
- Every rule that names a boundary uses its members: boundary edges, `%% order`, `%% no-cycles:
  boundaries`, `%% isolated` and the `via` and `redundant-edge` findings. Each section says how
  nesting enters it.
- Malformed nesting is a contract error at its line: an `end` with no open `subgraph` (`line 9:
  `end` without an open subgraph`), and a `subgraph` still open at the end of the file, reported at the
  line of the innermost one that is open (`line 3: subgraph `billing` is never closed with `end``).
  What `end` closes is the innermost open `subgraph`, as in Mermaid.
- Only the innermost boundary of a node is kept as its `boundary`; the ones around it are its outer
  boundaries. `render` writes the nesting back, so a contract round-trips. A boundary label is stored
  when it differs from the id, so `render` writes it back and `driftwall render` draws it, and a boundary with no node at any depth
  is not rendered, as before.
- Mermaid draws nested subgraphs, so the diagram still renders (checked with `mermaid-cli` in headless
  Chrome: three levels, boundary edges between inner and outer boundaries, one cluster per boundary).
- `init` drafts have one level and no nesting.

### Boundary edges

An edge endpoint may be a boundary (a `subgraph` id) as well as a node: `a --> b`, `a --> sub`,
`sub --> a` and `sub --> sub` are all edges, with every arrow and label of the other edges (`-->`,
`-.->`, `|test|`, `|type|`, `|type, test|`). A node and a boundary never share an id, so an endpoint
is never ambiguous. Mermaid draws these edges between the subgraph boxes, so the diagram still
renders (checked with Mermaid 12, including a boundary to itself and a node to its own boundary).

A boundary edge is shorthand: it declares an edge of its own kind for every pair it covers.

- Covered pairs. A side is the node itself, or every node of the boundary. The edge `S --> T` covers
  every ordered pair `(x, y)` with `x` in the side `S`, `y` in the side `T`, and `x` different from
  `y`: an import inside one node is never an edge, so no pair has the same node on both sides.
- Members. The members of a boundary are the nodes declared inside it at any depth (see "Nested
  boundaries"). A node is written in exactly one boundary and is a member of it and of every boundary
  around it. A node in no boundary is reachable only as a node endpoint. An edge from or to an inner
  boundary covers only the nodes of that inner boundary: `billing --> shared` says nothing about
  `search`, while `features --> shared` covers `billing` and `search` too.
- Nested ends. The two ends of a boundary edge may be the same boundary, or one may contain the other
  (`features --> billing`, `billing --> features`, `features --> features`). That is allowed and means
  what the covered pairs say: `features --> billing` is every member of `features` using every member of
  `billing`, other than a node using itself, including the members of `billing` using each other. The
  exception is `%% isolated`, which refuses such an arrow when it covers a pair between two children
  of the isolated boundary, see "Isolated boundaries".
- A boundary to itself, `features --> features`, means the members may depend on each other: it
  covers every ordered pair of distinct members. Without it, imports between two nodes of one
  boundary need node edges like any others: a boundary is a grouping and grants nothing by itself.
  A node to its own boundary, `a --> features` with `a` in `features`, covers `a` to every other
  member, and `features --> a` every other member to `a`.
- A boundary endpoint with no nodes is a contract error: the edge would cover nothing, and a typo
  must not become a silent no-op. An edge that covers no pair for another reason (a boundary with
  one node to itself) is legal and, being unrealised, stale like any edge.
- A pair of endpoints has at most one edge, as for nodes: `features --> core` twice, or with two
  different arrows, is the duplicate-edge error naming both lines. Edges with different endpoints
  may overlap freely: `features --> core` beside `a --> core` (with `a` in `features`), or beside a
  node edge between two of the nodes it covers.
- A node edge is identified by its two nodes, and a boundary edge also keeps its line, because
  findings and `brief` name it.

Lint treats the covered pairs as declared, with these rules.

- Allowed. A dependency from `x` to `y` is allowed when some edge covers `(x, y)`, node edge or
  boundary edge, and the kind of that edge allows the site, by the rules of "Test edges" and "Type
  edges": each covering edge is judged alone, and a site is allowed when any covering edge allows it.
  Nothing covers the pair: `undeclared-edge` exactly as before. Some edge covers it and none allows
  the site: `undeclared-edge` with the restricted-edge message of "Test edges" or "Type edges", which
  names the winning cover (below), `features -->|test| core` (line 31) when it is a boundary edge.
- Precedence. When several edges cover one pair, the most permissive wins, in this fixed order:
  unrestricted (`-->`, `-.->`), then `type, test`, then `type`, then `test`; at equal restriction a
  solid edge before a dotted one, a node edge before a boundary edge, then the lower contract line.
  The winner is the edge that `brief` and `neighbors` name for the pair (`via`, below) and that the
  restricted-edge message names. It never changes whether a site is allowed (any covering edge that
  allows it is enough), and never changes staleness (each edge is judged alone, below). A solid node
  edge beside a `-->|test|` boundary edge on one pair: the solid edge wins.
- Stale. A boundary edge is stale (`stale-edge`) only when none of the pairs it covers is realised
  by a site the edge allows (the test of its kind in "Test edges" and "Type edges", over all its
  pairs). One realised pair is enough, so a boundary edge is not stale because some members do not
  use it. The other findings on an edge follow its kind in the same way, over all pairs: a dotted
  boundary edge is `planned-realized` once any covered pair is realised by a site it allows (the same
  meaning as for a node edge of that kind, so a test-only site realises a dotted unrestricted edge
  here as it does there), and a solid unrestricted one is `test-only-edge` when every site on its
  pairs is test-only. The messages name the boundary arrow (`edge features --> core is declared but
  no import realises it`).
- Redundant. A node edge `a --> b` that a boundary edge covers, with a kind at least as wide, is the
  warning `redundant-edge`, without a source location like `stale-edge`, naming the covering edge
  and its line: "edge a --> b is redundant: features --> core (line 31) already covers it". At least
  as wide means the boundary edge allows every site the node edge does (unrestricted covers any
  kind, `type, test` covers `type`, `test` and itself, any kind covers itself), and it is solid
  unless the node edge is dotted (a dotted boundary edge does not require the dependency to be
  built, so a solid node edge under it is not redundant). A narrower cover is not redundant: a solid
  node edge beside a `-->|test|` boundary edge is needed. It is a warning because the contract still
  means one thing, only longer than needed; `--strict` fails on it. The edge named is the first wide
  enough one in the precedence order. A boundary edge covered by another boundary edge is not
  reported.
- Layer order and no-cycles treat a boundary edge as its pairs, see "Layer order" and "No cycles".
- `init` is unchanged: it writes node edges only.

`brief` and `neighbors` show, for each realised pair, the edge that allows it. A pair a node edge
declares has nothing extra. A pair a boundary edge allows is annotated `via features --> core, line
31` after its import count, and a pair no edge allows stays `UNDECLARED`. In JSON an edge has `via`
(`{"edge": "features --> core", "line": 31}`, absent for a node edge or an undeclared pair) and its
`kind` is the winning edge's. The `brief` summary line counts a boundary edge once, as itself, and not the pairs it allows.
`brief` lists the boundary edges in a `boundary edges:` block before
the `rules:` block, one per line with the arrow, the line, how many pairs it covers and how many of
them code realises (`features --> core (line 31): 6 of 24 pairs realised`); in JSON they are
`boundary_edges` (`from`, `to`, `kind`, `status`, `line`, `covers`, `realised`), absent when there are none.
`diff` treats a boundary edge like a node edge, keyed by its two endpoints: added, removed and
changed kind, in the same text forms as node edges (`a --> b` becomes `features --> core`), in JSON as
`added_boundary_edges`, `removed_boundary_edges` and `changed_boundary_edges` with the endpoints as
strings.

### Edge status

Every edge has one status, a function of what the contract declares for the pair and of what code
does on it. `lint` reports the status as a finding, and `brief` and `neighbors` print and serialise
the same status, from the same function (`edge_status` in the `results` module), so the two views
cannot disagree.

The declaration is one of: no edge (`none`), a pair a `%% deny` line covers (`denied`, see
"Denial"; it comes before every other, as a contract refuses an edge on such a pair), an edge of a kind (see "Test edges" and "Type edges"
for the kinds), or a pair an `%% order open` chain allows without an edge (`open`, see "Open
order"). Code does one of: nothing (`unseen`), or has sites on the pair. Of the sites three facts
matter: whether one is allowed by the kind (`allowed`), whether one is not test-only (`production`),
and, implied by both, that there is one. `allowed` and `production` are independent: a `|type|` edge
allows a production type-only site, a `|test|` edge a test-only one, and a runtime production site
on a `|test|` edge is production but not allowed. An unrestricted edge allows every site, so there
`production` implies `allowed`.

| Declaration | Observation | Status | Finding | Severity |
| --- | --- | --- | --- | --- |
| none | any site (an open chain that narrows the pair counts as none) | `undeclared` | `undeclared-edge`, once per site, except a site that is an `upward-edge` or an `isolation-breach`, which has only that finding | error |
| a `%% deny` covers the pair | any site | `denied` | `denied-edge`, once per site | error |
| open chain allows | any site | `open` | none | |
| solid, unlabelled `-->` | unseen | `stale` | `stale-edge` | warning |
| solid, unlabelled | sites, none production | `test-only` | `test-only-edge` | warning |
| solid, unlabelled | a production site | `ok` | none | |
| solid `|test|`, `|type|`, `|type, test|` | no allowed site (unseen, or only sites the kind does not allow) | `stale` | `stale-edge` | warning |
| solid `|test|`, `|type|`, `|type, test|` | an allowed site | `ok` | none | |
| dotted, unlabelled `-.->` | unseen | `planned` | none | |
| dotted, unlabelled | sites, none production | `test-only` | `test-only-edge` (with the dotted hint) | warning |
| dotted, unlabelled | a production site | `planned-realized` | `planned-realized` | warning |
| dotted `|test|`, `|type|`, `|type, test|` | an allowed site | `planned-realized` | `planned-realized` | warning |
| dotted `|test|`, `|type|`, `|type, test|` | no allowed site | `planned` | none | |

"Declared, but only sites its kind does not allow" is not a status of its own. On a solid
restricted edge it is `stale` (the table above: a disallowed site does not realise the edge), on a
dotted one `planned`. What is distinct is the finding about each such site: an `undeclared-edge`
error whose message names the restricted edge. That finding is about a site, not about the edge, so
an edge can have it and any status. Only a pair with no edge at all has the status `undeclared`. The
status is about the declaration only: a pair whose sites are `upward-edge` or `isolation-breach`
findings (which have no `undeclared-edge`, see "Layer order" and "Isolated boundaries") is still
`undeclared` in `brief` and `neighbors`.

A boundary edge has one status over all the pairs it covers, from the union of their sites (stale
only when no covered pair is realised, see "Boundary edges"); the expansions of one `%% each` arrow
share one status, judged together (see "Edge templates"). In `brief` and `neighbors` a pair that
a boundary edge allows has the status of that boundary edge, as it is the boundary edge that `lint`
judges, not the pair.

The finding kind of each status, and the exit code that follows, are those of "Rules"; `ok`,
`open` and `planned` have no finding. In `brief` and `neighbors` text the line of an edge ends,
where `UNDECLARED` stands, with a marker for each status that has a finding: `UNDECLARED`, `DENIED`, `STALE`,
`PLANNED-REALIZED`, `TEST-ONLY`. `ok`, `open` and `planned` have none. JSON edges (and boundary
edges) gain `"status"`, one of `ok`, `open`, `undeclared`, `denied`, `stale`, `planned`, `planned-realized`,
`test-only`. It is additive: `kind` is unchanged and `null` still means undeclared.

### Contract rules

Rules that are not about one pair of nodes are directives, one `%%` line each, parsed with the
contract and stored in `Contract::rules`. Each is checked deterministically from data driftwall
already has. A directive that is malformed, names something undeclared, or is given twice (one
`%% order`, one `%% tests`, one `%% no-cycles`, one `%% no-cycles: boundaries`, one `%% budget` per
node, a node once in `%% facade`, a boundary once in `%% isolated`, a `(from, to)` once in `%% deny`) is a contract error with its line, like any other syntax outside the subset: silently
ignoring one would let a typo become a missing rule. `render` writes them back, after the edges.
`brief` and `neighbors` show them, see below.

#### Layer order

`%% order: <boundary> > <boundary> > ...` lists boundaries (`subgraph` ids) from the top, the
entry points, to the bottom, the foundations. A node may depend on nodes in its own boundary, in
a lower listed boundary, or in none: it may not depend on a node in a higher listed boundary, so a
contract need not draw every arrow to forbid the wrong direction.

- Every id must be a declared `subgraph` (a node id, an undeclared id, an id listed twice in one
  line, and fewer than two ids are contract errors).
- Several chains. A contract may have several `%% order` lines, each an independent chain: a repo
  with a Node CLI stack and a Rust engine stack, or a Node program and a browser page, orders each
  stack on its own line and says nothing about how the stacks relate. A boundary may be listed in
  more than one chain only if the chains agree: for every two boundaries two chains both list, both
  put the same one above. A chain that puts them the other way is a contract error at its line
  naming the earlier line: `line 14: malformed `%% order` line: contradicts the `%% order` on line 12: `b`
  is below `a` there but above it here`. Only boundaries two chains share are compared: chains are not merged, so
  `a > b` and `b > c` say nothing about `a` and `c`.
- Nesting. A listed boundary stands for all its members at any depth (see "Nested boundaries"): a node
  is in the listed boundary that contains it, directly or through inner boundaries, and `%% order:
  app > features > shared` orders every node inside `features` as one layer. Inner boundaries are
  not ordered by their outer boundary's place; they are ordered only if a chain lists them. A chain may
  not list a boundary together with one nested in it (`features > billing` with `billing` inside
  `features`, or the reverse order): the node's layer would be ambiguous, so it is a contract error at
  the directive: `line 12: malformed `%% order` line: `features` contains `billing`, and a chain may
  not list both`. To order the
  inner boundaries of one boundary, list them in a chain without the outer one; two chains may list a
  boundary and one nested in it, because chains are independent (a node takes its layer, in each
  chain, from the boundary that chain lists).
- Nodes in the same listed boundary, and nodes in no listed boundary (declared outside every `subgraph`,
  or in an unlisted one) are unconstrained by this rule, in both directions. So are two nodes whose
  boundaries no one chain lists together: the check applies per chain, and a pair is constrained
  only by a chain that lists both of its boundaries.
- Every import site that crosses from a node in a lower listed boundary to a node in a higher
  one in some chain is an `upward-edge` error at the site, whatever the contract declares: an arrow
  does not excuse it. One finding per site (when chains agree, every chain listing both boundaries
  says the same, and the message names the first such chain's line). A site that is an `upward-edge` is
  never also an `undeclared-edge`, whatever the pair declares: the arrow that finding asks for is a
  contract error (below), so it would point at a fix that cannot work. The hint names fixes that work:
  remove the import, or ask the user to approve changing the `%% order` line. The message names the
  two nodes and boundaries.
- A declared arrow that points upward in some chain (dotted ones too) is a contract error at its
  line, naming the order line: the contract contradicts itself, so there is no lint to run. A boundary
  edge (see "Boundary edges") is judged on every pair it covers: if any pair goes from a lower listed
  boundary to a higher one in some chain, the edge is that error, naming its own endpoints (`edge
  `core` to `features` points upward: `core` is below `features` ...`). So `core --> features` is an
  error when a chain puts `features` above `core`, `features --> core` is fine, and a boundary edge
  inside one boundary, or between boundaries no chain lists together, is allowed. The exception is a
  `-->|test|` or `-.->|test|` edge, see below. A type edge (`|type|`, `|type, test|`) is not an
  exception: a type-only import is a dependency, and the layer order forbids it too.
- Test sites. A site that is test-only (see "Import kind") is exempt only when the pair has a test
  edge `a -->|test| b` (or `-.->|test|`), declared on the pair or covering it as a boundary edge: the
  designer then approved test code
  reaching up explicitly, one pair at a time, and the arrow is not a contract error. Without
  that edge, test code is held to the order like production code (a test of a low layer that
  drives it from the entry point must say so with a test edge). The exemption is for sites the
  edge allows: a production site on the same pair is not allowed by the edge, so it is an `upward-edge`
  (and only that, see above). A test-only `upward-edge` is the one whose fix can be an arrow, so its hint
  says: remove the import, or ask the user to approve the test edge `a -->|test| b` (the real node
  ids); with that edge declared the site is clean.

##### Open order

`%% order open: app > features > shared > core > domain` is a chain in open mode. It lists boundaries
exactly like `%% order:` and is its own directive: the word `open` sits before the colon, so a plain
`%% order:` keeps its meaning byte for byte and cannot be confused with a boundary list (`open`
after the colon would be read as a boundary id, and a boundary may be named `open`). Several chains,
the agreement check and the upward rules above apply to open chains as to plain ones, and open and
plain lines may be mixed in one contract. The reason for the mode: with seven layers that may each
use any layer below, a plain chain still needs every allowed downward dependency drawn, up to 21
layer-to-layer arrows. In an open chain they are implicit and arrows only narrow.

- Nesting. As in every chain, a node is in the boundary the chain lists around it, at any depth (see
  "Nested boundaries"): with `features` listed, a node of `features/orders` is in `features`, both for
  the allowance and for narrowing, and "inside `U`" below means any depth.
- Implicit allowance. A dependency from a node in boundary `U` to a node in a lower boundary `L` of
  the same open chain, with no arrow of any kind between them, is allowed as if a solid unlabelled
  edge covered the pair. It allows production, test, runtime and type-only sites alike. Upward stays
  forbidden: `upward-edge`, as in every chain. Two nodes of one boundary are not affected: they still
  need node edges or a boundary self-edge (`features --> features`), because the allowance is
  between layers.
- Narrowing. If the contract declares any edge from inside `U` to inside `L`, then `U`'s access to
  `L` is limited to the declared edges and the allowance no longer applies to that pair of layers.
  "Any edge" is any node edge between a node of `U` and a node of `L`, and any boundary edge one of
  whose covered pairs goes from a node of `U` to a node of `L` (`U --> L`, `a --> L`, `U --> b`),
  whatever its arrow. Membership is read with the member lookup of boundary edges. A written edge
  narrows the whole pair of layers. An edge that a `%% each` expansion produces for child `C`
  narrows less, see "Template expansions" below. Only the pair of layers `(U, L)` is narrowed: `U` to another lower layer `M` has its own allowance, and a layer
  that declares no edge towards a lower layer keeps the whole allowance towards it.
  Example, chain `app > features > shared > core`. With no arrow at all, `features` may use `shared`
  and `core`. After `a1 --> c1`, with `a1` in `features` and `c1` in `core`: `a1` importing `c1` is
  allowed (the edge), a `features` node importing another `core` node `c2` is `undeclared-edge`, and
  every `features` import of a `shared` node is still allowed, since no edge runs from `features` to
  `shared`. `app` is unaffected.
- Template expansions. The expansion of an `%% each` arrow for child `C` narrows only the node pairs
  with an end inside `C`, the end on the role side of the arrow: importers in `C` for `view -->
  ui`, imports into `C` for `shell --> controller`, either role end for a role-to-role arrow. So
  `billing-view --> ui` narrows billing's access to `ui` and not orders'. An expansion whose role
  node (for a role-to-role arrow, either role node) owns no file does not narrow at all: a feature
  not split yet, whose `<feature>-view` is declared and owns nothing, keeps the open allowance
  until the node owns a file, and from then billing's other nodes importing `ui` are
  `undeclared-edge` while `billing-view` is allowed. This is the only place narrowing reads the
  code. Contract-only readers, the dead-denial error of "Denial" and `render`'s open arrows, treat
  every expansion as owning files (the design as drawn) but keep the scope to `C`. Everything else
  about an expansion is as for any declared edge: allowing sites, staleness, status, isolation,
  order and cycles. Nodes of `U` outside every child of the template's boundary are not narrowed by
  its expansions.
- Kinds. A `-->|type|`, `-->|test|`, `-.->` or `-->|type, test|` edge narrows like a solid one,
  because any declared arrow narrows: a designer who wrote down how `features` reaches `core` has
  stated the whole list. So `a1 -->|test| c1` makes a production import `a1` to `c1` an
  `undeclared-edge` with the restricted-edge message of "Test edges", and `a1` importing `c2` is
  `undeclared-edge` too. The allowance itself is solid and unrestricted: while it applies it allows
  any site, test or production, runtime or type-only.
- Plain and open chains. A boundary listed in an open and in a plain chain gets the allowance from
  the open chains only: a plain chain neither grants nor removes it and constrains only upward
  imports, as ever. The allowance applies to a pair when some open chain lists both boundaries with
  the importer above. When two open chains qualify, the first in file order is the one `brief` names.
- Undeclared-edge message. A pair no allowance covers is `undeclared-edge` as before. When an open
  chain lists the two boundaries and narrowing has switched its allowance off, the message says so:
  "`a1` imports `c2` (...) but architecture.mmd declares no edge a1 --> c2; the `%% order open` on
  line 5 limits `features` to the edges it declares towards `core` (1 declared) and this pair is not
  among them". A pair narrowed only by expansions says "...; the `%% each features` on line 12
  limits `billing` to the edges it declares towards `ui` and this pair is not among them", naming
  the child (or the layer, on the end that is a fixed end) and the first such template in file order.
- No cycles. Implicit allowances are not declared edges and are ignored: `%% no-cycles` judges
  declared edges only, and an allowance only points down, so it cannot close a cycle.
- Stale and redundant. The allowance is not a declared edge, so it is never stale, and a site it
  allows realises no declared edge. A declared arrow that the allowance would also cover is not
  `redundant-edge`: it narrows, which the implicit allowance does not do. `stale-edge` and the other
  edge findings apply to declared narrowing arrows as to any edge.
- `brief` and `neighbors`. A realised pair allowed only by an open chain is a solid edge in the
  output with `via order open: app > features > shared > core > domain, line 7` (the chain as
  written, then its line), and in JSON `via` is `{"edge": "order open: app > ...", "line": 7}` and
  `kind` is `implemented`. It is not counted among the declared edges of the summary line, as a pair
  covered by a boundary edge is not. A pair nothing allows stays `UNDECLARED`. The `rules:` block
  writes an open chain as `order open: ...`, and JSON `rules` adds `open_order`, the open chains as
  boundary lists (`order` keeps every chain, open or plain, in file order).
- `diff` reports a chain changing between plain and open as the directive line removed and added
  (see "Diff beyond the contract").
- `render` writes `%% order open: ...` back.

##### Denial

An open chain allows every downward pair of layers, and an arrow between two layers narrows that
pair to the drawn arrows. There was no way to say "layer `ui` may not use layer `core` at all"
without drawing an arrow, so a denial says it.

`%% deny <from>: <to>[, <to>...]`. The first word after `%%` is exactly `deny`; the line may stand
anywhere in the file and is parsed like the other directives. A comment whose first word is
something else (`denylist`, `deny:`) is plain, and a line whose first word is `deny` that does not
have this form (no colon, no id before it, an empty or invalid target) is a contract error with its
line. `<from>` and each `<to>` are declared node or boundary ids, checked after the whole file is
read, a node winning over a boundary of the same id as in edges. Each `(from, to)` is one denial: a
line with three targets is three denials, and `render` writes one denial per line.

```
%% order open: app > ui > shared > core
%% deny ui: core
%% deny ui-checkout: shared-cache
```

- Meaning. A denial covers every pair of nodes `(x, y)` where `x` is `<from>` or a member of it at
  any depth (see "Nested boundaries") and `y` is `<to>` or a member of it, and `x` and `y` differ.
  An open-chain allowance never applies to a covered pair. Nothing else changes: declared edges,
  plain chains, the upward rule and isolation work as before, and the pairs of a layer that the
  denial does not cover keep the allowance (above: `ui` may still use `shared`; `ui-checkout` is
  denied `shared-cache` only, not the rest of `shared`).
- Lint. An import site on a covered pair, of any kind (production, test, type-only, embed, asset),
  is the error `denied-edge` at the site, and nothing else for that site: no `undeclared-edge`, as
  with `upward-edge` and `isolation-breach`, because the fix `undeclared-edge` names, an arrow,
  is a contract error here. Neither is a `private-symbol` asked of it. A site that is also an
  `upward-edge` or an `isolation-breach` keeps those findings, which are distinct rules. The
  message is "`ui-shell` imports `core-db` (src/core/db.ts) but architecture.mmd:14 `%% deny ui:
  core` forbids it", the denial naming the pair's own `from` and `to` as written. The hint: remove the
  import, or ask the user to approve removing the denial. The baseline key is `<from> --> <to>`,
  the nodes, with ` (test)` for a test-only site, like `undeclared-edge`.
- Contract errors, exit `2`, at the line of the denial: an unknown id; an empty target list or any
  other malformed line; the same `(from, to)` twice, in one line or across lines, naming the first
  line; a declared edge of any kind (node edge, boundary edge, an `%% each` expansion, dotted,
  `test`, `type`) that covers a pair the denial covers, since the contract would contradict
  itself, naming the edge and its line; and a denial that covers no pair an open chain allows,
  after narrowing, a dead rule that removes nothing: "no open chain lets `ui` use `core`". Targets
  of one line are judged one by one.
- Edge status. A pair a denial covers has the status `denied`, whatever code does on it: it
  replaces `undeclared` and `open` for the pair (see "Edge status"). A denied pair has no `via`, and
  its JSON `kind` is `null`.
- `brief` and `neighbors`. The `rules:` block lists each denial with its line, `deny: ui -> core
  (line 14)`, and JSON `rules` gains `deny`, a list of `{"from": "ui", "to": "core", "line": 14}`
  in file order, absent when the contract has none.
- `diff` reports an added or removed denial as the directive line (`%% deny ui: core`), see "Diff
  beyond the contract". `render` writes denials back, after the `%% each` lines. A denial may also be declared for every
  feature, `%% each features: deny view: request` (see "Edge templates"): each expansion is a
  denial of the pair of nodes, with every contract error above, at the `%% each` line.

#### No cycles

`%% no-cycles` makes the declared edges a directed acyclic graph over nodes, and
`%% no-cycles: boundaries` makes the boundary graph one too. They are independent lines, each at
most once, and both are checks of the contract alone: code that crosses an undeclared pair is
already `undeclared-edge`, so a cycle in code can only come from a declared one.

- Nodes: a boundary edge counts as the node edges of its covered pairs (see "Boundary edges"), so a
  cycle through `features --> core` and a node edge back is found. Every declared edge counts, solid or dotted (a planned cycle is still a cycle you intend to
  build), type edges included, and test edges (`-->|test|`, `-.->|test|`) excluded. A test edge
  expresses that tests reach across the design, and the usual shape of tests is the reverse of the
  production dependency, so it would read as a cycle without being one. A `type, test` edge counts:
  its type-only production sites are dependencies.
- Boundaries: every boundary at every level is a vertex (see "Nested boundaries"). There is an edge
  from boundary `X` to boundary `Y` when a counted node edge goes from a node in `X` that is not in
  `Y` to a node in `Y` that is not in `X`. So `X` and `Y` never contain each other, and a boundary
  never has an edge to one around it or inside it: an edge from `billing` to a node of `features` that
  is not in `billing` adds nothing between `billing` and `features`, and between two features
  it adds an edge between the two feature boundaries only (not to `features`, which holds both). Edges
  inside one boundary and nodes in no boundary add nothing.
- A cycle is a contract error at the line of the directive: `line 12: `%% no-cycles` but the
  declared edges form a cycle: a --> b (line 20), b --> c (line 21), c --> a (line 22)`. A step that
  comes from a boundary edge names it and its line, `a --> b (via features --> core, line 31)`; when a
  node edge and boundary edges cover the pair the node edge is named, else the lowest line. Only one is
  listed: the shortest cycle through the smallest node id (boundary id) that is on any cycle, so
  the message is the same on every run. Fix it and run again for the next one. The boundary form
  lists boundaries without lines: `a --> b --> a`.
- A cycle inside a node (`marks` and `camera` modules of one node) is invisible by construction:
  a node is the unit, and imports within it are no edges.

#### Isolated boundaries

`%% isolated: <boundary>[, <boundary>...]` makes the children of a boundary independent of each
other. It is for a feature-module layout: `features` holds one boundary per feature and the
features must not use each other. Without it that is only the absence of arrows, and anyone who
meets the lint error can add an arrow between two features; with it the arrow is refused.

- The children of an isolated boundary are its direct children: each boundary written directly inside
  it, taken with everything nested in it, and each node written directly inside it. A child boundary
  with no node at any depth is not a child. Dependencies inside one child, however deep, are not
  affected, and neither are dependencies between a child and anything outside the isolated boundary.
- Every id must be a declared `subgraph`, each at most once in the whole contract (an id listed twice, in
  one line or two, a node id, an undeclared id, and an empty list are contract errors). Several
  boundaries may be listed, nested ones too: `features` and `billing` inside it each isolate their own
  children.
- Breach. Every import site from a node in one child to a node in a different child is an
  `isolation-breach` error at the site, whatever the contract declares: no arrow excuses it, because
  no such arrow can exist (below). Type-only, test-only, embed and asset sites are sites like any
  other. The message names the isolated boundary, the two children and the two nodes: "boundary
  `features` is isolated: `billing-service` (in `billing`) imports `search-view` (in `search`)". One finding per site, and never also
  an `undeclared-edge`, as with `upward-edge`: the arrow it asks for is a contract error. The hint:
  remove the import, or move the shared code to a node outside the isolated boundary, or ask the user
  to approve changing the `%% isolated` line. A site that is both an `isolation-breach` and an
  `upward-edge` keeps both, which are distinct rules.
- Test sites are not exempt. A test of one feature that imports another feature's code is the same
  coupling in tests, and the point of the rule is that a feature can be read, changed or removed by
  looking inside it. The shared test helper belongs in a node outside the isolated boundary. A test
  edge between children would reopen the escape hatch for one kind of site, so there is none.
- Arrows. A declared edge that covers a pair of nodes in two different children of an isolated
  boundary is a contract error at its line, node edge or boundary edge, whatever its arrow or label
  (dotted, `test`, `type` too): `line 31: edge `billing-service --> search-view` joins `billing` and
  `search`, children of `features`, which `%% isolated` on line 12 keeps apart`. A boundary edge is
  judged on its covered pairs: `billing --> search` and `features --> features` are errors,
  `features --> shared` is not (its pairs leave `features`), `billing --> billing-service` is not
  (inside one child), and `features --> billing` is an error (it covers pairs from other features into
  `billing`). The first such edge by line is reported.
- Fewer than two children is the warning `stale-isolation` ("`%% isolated` on line 12 of architecture.mmd names
  `features`, which has one child so there is nothing to keep apart"; "no child" for an empty one), without a source location, naming the line of the
  directive. `--strict` fails on it.
- `brief` and `neighbors` show the rule in the `rules:` block, `isolated: features (billing, search,
  features-shell)`, the children in id order, and JSON has `rules.isolated`, a list of `{"boundary": "features",
  "children": ["billing", "search", "features-shell"]}` in boundary id order, absent when the
  contract has none. `diff` reports the directive line and a node moving between boundaries or a change of
  nesting (see "Diff beyond the contract").

#### Edge templates

`%% each <boundary>: <arrow>[, <arrow>...]` declares the same internal arrows for every feature of a
feature-module layout, once. It is for the layout of "Isolated boundaries": `features` holds one
boundary per feature, and each feature has the same parts.

```
subgraph features["Features"]
  subgraph billing["Billing"]
    billing-controller
    billing-service
    billing-store
  end
  subgraph search["Search"]
    search-controller
    search-service
  end
end
%% each features: controller --> service, controller -.-> view, service -->|type, test| store
```

An arrow is `<end> <arrow> <end>`, where the arrow is any form of an ordinary edge, parsed by the
same code: `-->`, `-.->`, `-->|test|`, `-->|type|`, `-->|type, test|` and the dotted forms (a comma
inside the `|...|` label does not end the arrow). An end is a role, a node id suffix,
`[A-Za-z][A-Za-z0-9_-]*`, or a fixed end, see "Fixed ends".

- Children. `<boundary>` must be a declared boundary that has child boundaries (a direct child
  boundary with a node at some depth, as in "Isolated boundaries"). The template applies to each
  such child `C`. Nodes written directly in `<boundary>` are not children here, and neither are
  boundaries nested deeper: a template reaches one level.
- Roles. Inside child `C`, the role `r` is the node with the id `C-r` that is a member of `C`, at
  any depth. Nothing else resolves: a node `billing-service` that sits outside `billing` is not the
  role `service` of `billing`.
- Expansion. The arrow `a --> b` expands, for each child `C`, to the declared edge `C-a --> C-b`,
  with the kind of the arrow. If `C` has no `C-a` or no `C-b` the expansion is skipped without a
  word: a feature may have no view. An expansion is a node edge for every rule (see below), written
  nowhere: `render` writes the template back, never its expansions.
- Fixed ends. An end is a role when it resolves as a role in some child; it is a fixed end only
  when it resolves in no child and is an id the contract declares, a node or a boundary. A role
  wins, exactly as in 0.2.0, so a contract valid then stays valid: with a declared node `store` and
  a node `billing-store` in `billing`, `service --> store` is the role `store`. A declared id that
  is also a role name cannot be reached through a template; write ordinary edges for it. `%% each features: view --> ui, service -->|type| api-client, shell -->
  controller` says that only the view of a feature may use `ui`, only the service `api-client`, and
  that `shell` may use every controller, with no arrow per feature. For each child `C` that has the
  role node, the expansion is the arrow with the role replaced by `C-role` and the fixed end kept,
  with the arrow's kind; a child without the role is skipped. With a boundary as the fixed end the
  expansion is a boundary edge for every rule (see "Boundary edges"), otherwise a node edge. Every
  rule of this section and of "Contract rules" treats an expansion as it treats a written edge, so
  `view --> ui` narrows an open chain's `features` to `ui`, feature by feature, to the view nodes
  (see "Open order"), and an error or warning an expansion causes points at the `%% each` line. Contract
  errors: an arrow with two fixed ends (write it as an ordinary edge; at least one end is a role); a
  fixed end that is `<boundary>` itself, a boundary inside one of its child boundaries, or a node
  inside one of them (a node or boundary written directly in `<boundary>` and outside every child
  is allowed, and `%% isolated` and the other rules judge the result); and a fixed boundary with no
  node. A name that is neither a role of any child nor a declared id stays the error below. `render` writes the template back.
- Contract errors, each with the line of the `%% each`, exit 2: `<boundary>` not a declared
  boundary (a node id, an undeclared id) or a boundary with no child boundary; a malformed list
  (empty, an empty arrow, an arrow that is not `<role> <arrow> <role>`, a role twice the same on
  both ends, a role that is not an id); a role that resolves in no child (`role `servce` resolves in
  no child of `features`: no node `billing-servce` in `billing`, ...`), which catches a typo; an
  arrow listed twice in one line, and two expansions of one pair of nodes (two arrows or two lines
  that expand to the same edge), which is the duplicate-edge error naming both lines. A comment
  whose first word is `each` and that does not have this form is a contract error, never a plain
  comment.

- Package and deny rules. Besides arrows a line may declare, for every feature, a package rule of
  "Package rules" or a denial of "Denial", one directive per line:

  ```
  %% each features: packages service: serde, tokio
  %% each features: forbid-packages view: sqlx, node:*
  %% each features: deny view: request
  ```

  `packages <role>: <name>[, ...]` is an allow-list (the list may be empty, as `%% packages
  config:`), `forbid-packages <role>: <name>[, ...]` a deny-list (at least one name), and `deny
  <end>: <end>[, ...]` one denial per target. The form is recognised by the keyword, whitespace and
  one word followed by a second colon; without that second colon the line is the arrow form, so a
  role called `deny`, `packages` or `forbid-packages` in an arrow (`deny --> service`) keeps its
  meaning. Expansion is per direct child `C`, as for arrows. `<role>` is the node `C-<role>`, and a
  child without the role is skipped. A role that resolves in no child is a contract error with the
  message of arrows. In `deny` each end is a role or a fixed id with the resolution rules of arrows
  (a role wins, a name that is no role must be a declared node or boundary, and the errors of
  "Fixed ends" apply): at least one end of every pair is a role, a pair of two fixed ends is an
  error ("write it as an ordinary `%% deny`") and so is a role against itself. An expansion is an
  ordinary rule of its kind, written nowhere, with every check of that rule:
  - Package names add up with the written lines for the same node. A name that a written line and
    a template both list for a node (or two templates), in either list, is the duplicate error of
    "Package rules", at the `%% each` line. The findings are those of the rules, naming the node
    and the template (`architecture.mmd:12 `%% each features: forbid-packages view` forbids it`),
    and an allow-list entry that no code uses is `stale-package` at the `%% each` line.
  - Each denial expansion gets the contract errors of "Denial", at the `%% each` line and naming
    the feature (`(expanded by `%% each features: deny view: request` for `billing`)`): an
    unknown id (a role no child has, or an end that is not declared), the pair denied twice (a
    written `%% deny` or another template), a contradiction with a declared edge of any kind, and a
    dead denial that no open chain makes necessary. Lint reports the site as `denied-edge`, naming
    the template line.
  - `render` (the contract writer) writes the template lines back, never the expansions.
    `brief` and `neighbors` show the expanded rules as they show written ones (`deny: billing-view
    -> request (line 12)`, with the line of the `%% each`), and `rules:` writes the line as it
    is: JSON `rules.each` has `arrows`, a single entry `forbid-packages service: maud` for these
    lines, and `form`, `packages`, `forbid-packages` or `deny`, absent for arrows. `diff` reports
    the line as a rule added or removed, like every other template.

- Map form. `%% each <boundary>: map <dir>/[, <dir>/...]` writes the `%% map` lines of every feature
  once. Each `<dir>` is a directory glob ending in `/` that holds the placeholder `{child}` at least
  once and no other `{...}`, and is a plain directory (no wildcard) once the child is filled in; a
  pattern without `{child}`, with another placeholder or a wildcard is a contract error at the line.

  ```
  %% each features: map src/features/{child}/
  ```

  The form is recognised by the word `map` followed by a first token that has a `/`; an id never has
  one, so a role called `map` in an arrow (`map --> view`) keeps its meaning. For every direct child
  `C` of `<boundary>` (the children of arrows: boundaries written directly inside it that hold a node
  at some depth; nodes written directly in `<boundary>` are not children) and every `<dir>`, the line
  expands into the module-form map `%% map C-*: <dir with {child} replaced by C>`. With the line
  above, `src/features/billing/service/` is owned by the node `billing-service` and
  `src/features/billing/controller/` by `billing-controller`. The nodes are never generated: each
  feature still draws its own subgraph, so the contract stays a complete picture. An expansion is an
  ordinary module-form map rule with the line of the `%% each`, with every check and the
  specificity order of "Contract map": written map lines coexist with it, win when more specific
  (`%% map billing-service: src/features/billing/service/` beats the expansion
  `src/features/billing/`) and tie by the same rule. A glob that an expansion shares with another
  map line is the duplicate-glob error at the `%% each` line. A boundary with no child boundary is a
  contract error, as for arrows.

  The findings are those of the rules, located at the `%% each` line and naming the child: a derived
  node the contract does not declare is `unknown-node` (`` `%% each features map src/features/{child}/`
  (child `billing`) derives `billing-report` but ... ``), and a child whose directory matches no file
  is `stale-map` (`` `%% each features map src/features/{child}/` maps child `search` to
  `src/features/search/`, which matches no file ``). A new folder under the pattern for which no
  child subgraph exists is covered by nothing, so its files stay `unmapped-file`; in this one
  situation the hint is "draw a `<name>` subgraph inside `<boundary>`, or ask the user to approve
  adding it" (the file lies where a `%% each ... map` pattern would cover it if a child of that
  name existed and the name is a valid id) instead of the generic one.

  `render` writes the template line back, never the expansions. `where` on a file owned through an
  expansion names the `%% each` line, `architecture.mmd:31 (each features map
  src/features/{child}/)`, and JSON `map` has `line`, `glob` (the expanded glob) and `each` (the
  text `each features map src/features/{child}/`). `brief` and `neighbors` show the directories of
  a derived node as for a written module map. `diff` reports the line as a rule added or removed,
  and a file whose owner changes because of it as moved (`mapping changed`). JSON `rules.each`
  has `form` `map`, and `arrows` has one entry, `map src/features/{child}/`.

Lint treats an expansion as a declared edge of its kind:

- Allowed, kinds, planned and the other findings follow "Boundary edges" and "Test edges" and "Type
  edges", with the expansion as a covering edge between two nodes. `undeclared-edge` messages name
  it as `each features: controller --> service` (line 12).
- Stale. A template arrow is stale (`stale-edge`) only when no child realises it by a site its kind
  allows: one warning for the arrow, without a source location like every `stale-edge`, naming the
  `%% each` line and the arrow, not one per child. `planned-realized` and `test-only-edge` are judged
  the same way, over all the children of the arrow.
- Redundant. An explicit node edge `billing-controller --> billing-service` that an expansion
  covers with a kind at least as wide is `redundant-edge` (a warning), naming the template: `edge
  billing-controller --> billing-service is redundant: each features: controller --> service (line
  12) already covers it`.
- Isolation. An expansion joins two nodes of one child, so it never joins two children of an
  isolated boundary: a template never trips `%% isolated`.
- Open order. An expansion between two roles joins two nodes of one child, so in the ordinary layout
  it narrows no pair of layers, and where the child holds two layers it is a declared edge between
  them. An expansion with a fixed end in another layer (`view --> ui`) is a declared edge between
  the layers too, but it narrows only for its own child, and only once its role node owns a file
  (see "Open order", "Template expansions"): a repo mid-migration switches the template on one
  feature at a time as each is split.
- Order and no-cycles see the expansions as node edges: an upward expansion is a contract error of
  `%% order`, and a template that closes a cycle is a `%% no-cycles` error. Their messages name the
  expansion `each features: controller --> service` and the `%% each` line.

`brief` and `neighbors` show a pair that only an expansion allows annotated `via each features:
controller --> service, line 12` (the winner of the precedence of "Boundary edges", the same form as
`via features --> core, line 31`); in JSON `via` is `{"edge": "each features: controller --> service",
"line": 12}` and `kind` is the expansion's. Expansions are not listed in the `boundary edges:` block
and not counted in the summary line. The `rules:` block prints the line: `each features: controller
--> service, controller -.-> view`, and JSON `rules.each` is a list of `{"boundary": "features",
"line": 12, "arrows": ["controller --> service", ...]}` in file order, absent when there is none.

`diff` reports a template's change as its directive line added or removed (see "Diff beyond the
contract"), not the expansions it adds or removes. A new feature folder is the diff of its nodes,
which a template does not hide.

A template declares edges, never nodes or ownership, so a new feature does not become covered by
appearing on disk. With the module form of `%% map` (`%% map billing-*: src/features/billing/`) a new
source file in a mapped feature derives a node the contract does not declare, `unknown-node` at the
map line, and a new feature folder that no `%% map` line covers is `unmapped-file` on each of its
source files. Both are errors, so the contract has to name the feature (its boundary and its nodes)
before the template applies to it, and the feature then gets the template's arrows with no more
lines.

#### Budgets

`%% budget <node>: fan-out <n>, files <n>, lines <n>, interface <n>` limits a node's size, reach and
the width of what others use of it. Any non-empty subset of the four measures, in any order, each at most once, each with a whole number from 0; one
line per node, which must be declared. Anything else is a contract error.

- `fan-out`: the number of distinct nodes the node depends on in production code: the observed
  edges (see "Import kind") from the node to another node that have at least one site that is not
  test-only. What code does counts, declared or not: an undeclared pair is also an
  `undeclared-edge`. Type-only, embed and asset sites count, like any dependency. An edge realised
  only by test code does not, nor does an import within the node.
- `files`: the number of source files the node owns, the count `brief` prints as `N files`. Test
  files the node owns count (a node that owns its tests budgets them too); assets and excluded
  files are not source and do not.
- `lines`: the sum of the line counts (newline bytes, plus one when the last line has none) of those
  same source files, the count `brief` already prints for unread files.
- `interface`: the number of distinct symbols defined in the node that code outside the node uses in
  production code, so that a node stays deep: a narrow interface behind a lot of code. An import
  site counts when its importer is owned by another node and it is not test-only; an import within
  the node and a test-only site do not. A site of an undeclared edge counts, as for `fan-out`, and
  so do type-only sites. An entry is identified by the file that defines the symbol and its name.
  The file is the one the import is attributed to, so a re-export is followed to the definition
  (see "Re-exports") and, for a node marked `%% facade`, the facade file is the definer (see
  "Facades"). The same symbol used by ten importers is one entry. Embed and asset sites name no
  code and add nothing.
  - *Imports that name no symbol.* An import that uses no symbol, or uses `*`, must not let a
    caller escape the budget by changing import style. Where the extraction records the members
    reached through the import, those members are the entries. Otherwise the import counts as one
    entry for its target file, shown as `<file> (whole module)`, however many importers or sites
    there are (the entry is per file, not per site). Per language:
    - Rust: a module binding (`use crate::store;`, `as s`, `self` in a group) is covered by the
      items used through its name, which are recorded at their own sites. It counts as a whole-module
      entry only when the importing file uses no named symbol of that same target file. A glob
      (`use crate::store::*;`) is a whole-module entry.
    - TypeScript and JavaScript: members of a namespace import (`import * as s`), of
      `require('x')` bound to a name and of `export *` are not recorded, so each is a whole-module
      entry, and so is a side-effect import (`import './x'`).
    - Python: `import a.b`, `from a import submodule`, `from a import *`,
      `importlib.import_module("a.b")` and `runpy.run_module("a.b")` are whole-module entries (no member access is recorded).
  - A node that nothing outside imports has interface 0.
- Exceeding a limit is the warning `over-budget`, one per measure, at the budget line of the
  contract, with a message naming the node, the measure, the limit and the actual value:
  "node `lint` is over its budget: fan-out 7 exceeds the limit 5". Equal to the limit is within it.
  Its hint suggests narrowing the interface behind fewer entry points for `interface`, or raising
  the limit in the contract, which is the user's call.
  `--strict` fails on it like on any warning. It is a warning because a budget is a guideline that
  a contract may accept while a refactor is planned; the contract is where a limit is raised.
- `brief` and `neighbors` show the budget of a node with its current values, `budget: fan-out 3/5,
  files 21/20 over`, one `actual/limit` per measure, `over` after one that exceeds. In JSON the node
  has `budget` with, per measure that has a limit, `{"limit": n, "actual": n}` (a node without a
  budget line has no `budget` key).
- `neighbors <node>` also lists the interface entries in an `interface:` block, one per entry as
  `store/db.rs open  (3 sites: api 2, cli 1)`, or `<file> (whole module)` for a whole-module entry,
  sorted by site count (most first), then by file and name. A site is one import location of an
  importer outside the node; the users are the nodes of those importers with their site counts. The
  block is shown only when the node has an `interface` limit or `--all-sites` is given, so a node
  without the budget does not get the extra lines by default. In JSON the block is `interface`, a
  list of `{file, symbol, sites, users: {node: n}}` (`symbol` is absent for a whole-module entry),
  present under the same condition.

#### Test isolation

`%% tests: isolated` keeps test code out of production: an import written in production code of a
file that is test code is the error `production-imports-test`, whatever the edges say. `isolated`
is the only value; the line is given at most once.

- Test code is what "Import kind" calls `test_only`, and the rule uses the same classification:
  a file is a test file when its name or place says so for its language (TypeScript, JavaScript,
  Svelte and HTML: `*.test.*`, `*.spec.*`, or under `__tests__`, `test`, `tests`; Python:
  `test_*.py`, `*_test.py`, `conftest.py`, or under `tests` or `test`; Swift: under `Tests`, `Test`,
  `tests` or `test`; Go: `*_test.go`; shell: `test_*`, `*_test`, or under `test` or `tests`; Rust: a file under
  `tests`, named `tests.rs`, `*_test.rs` or `*_tests.rs`, or a file a `#[cfg(test)] mod` declaration
  pulls in). A file that holds only a `#[cfg(test)]` module is not a test file: the rule is about
  files, and the statements inside the module are test code, so they are never a production site.
- A violation is a resolved import site that is not `test_only` whose target is a test file.
  Test code importing test code, and test code importing production code, are fine, and so is
  production code importing a node's non-test files. The check is per site, not per edge: it
  applies inside one node as well as across nodes, to pairs with a solid edge, a `|test|` edge or no
  edge (an undeclared pair is also `undeclared-edge`), and to files no node owns.
- Only source files are test files. An asset or an excluded file is never one, and a reference
  driftwall skipped (`brief` lists them) is not seen.
- The finding is at the import: "production file `a/x.ts` imports test file `a/helper.test.ts`, but
  `%% tests: isolated` on line 12 keeps test code out of production". One per site. The hint says to
  move the shared code out of the test file or mark the importer as test code. The check is the
  per-helper form of the per-edge `-->|test|` check ("Test edges").
### Package rules

Edges say which nodes may depend on each other. Package rules say which code outside the repository
a node may use: "only `db` imports `sqlx`", "the pure model must not import `lit` or `three`",
"`domain` may not use `node:child_process`". They check the package uses of "Package uses".

```
%% packages db: sqlx, tokio*
%% packages config:
%% forbid-packages domain: node:child_process, subprocess, lit
```

**Syntax.** A comment line whose first word after `%%` is `packages` or `forbid-packages` (any
whitespace around the words, any position in the file, like `exports`). It is
`%% packages <node>: <name>[, <name>...]` or the same with `forbid-packages`. A comment that starts
with one of the two words and does not have this form is a contract error with its line number,
never a plain comment (`%% packages are listed below` is an error). `packages-tests` and other
words are plain comments.

- The node must be a node the contract declares, checked once the whole file is read, so the order
  does not matter: an unknown id is a contract error at the line of the rule, like `exports` and
  `map`.
- A name is the package as "Package uses" names it, written as the code writes it: `lit`,
  `@lit/reactive-element`, `node:child_process`, `subprocess` (the Python import name), `serde_json`
  (a Rust crate with `_`), `Alamofire`. A name has no whitespace and no `,`. It matches the package
  use exactly.
- A name that ends in `*` is a prefix: `@scope/*` matches every package of the scope, `serde*`
  matches `serde`, `serde_json` and `serde_derive`, `node:*` every Node builtin. The `*` is only
  valid last. The same holds for crates and Python, Swift and Go modules: the prefix is applied to the
  name as recorded, and `-` and `_` are not folded, so `serde-*` matches no Rust crate (use `serde_*`).
- A name is a package, never an item or a sub-path of one. A name that holds `::` (`std::time`), a
  `node:` builtin with a `/` (`node:fs/promises`) or a scoped npm package with a second `/`
  (`@scope/pkg/sub`) could never match a package use, so it is a contract error at its line, saying
  that a package name is expected. Other sub-paths are not recognised (a Go module path has `/`).
- Several lines may name one node and one kind: their names add up. The same name twice for one
  node and kind, across lines too, is a contract error at the second line, naming the first. A name
  in both a `packages` and a `forbid-packages` line of one node is a contract error as well (the
  contract would contradict itself); a pattern that merely overlaps another (`packages web: lit*`
  and `forbid-packages web: lit-ssr`) is fine and the next paragraph decides it.
- `forbid-packages` needs at least one name. `packages` may have none: `%% packages config:` is an
  allow-list with no entry, the node uses no third party package at all.

**Meaning.** For each package use written in a file owned by node `n`:

1. A use that matches a name of any `forbid-packages` line of `n` is `forbidden-package`, whatever
   its kind: the deny-list applies to the standard library too (`node:child_process`).
2. Else a `third-party` use is `forbidden-package` when `n` has at least one `packages` line and
   the use matches none of its names. A node with no `packages` line is unrestricted.
3. Else it is allowed.

So a deny-list wins over an allow-list, and an allow-list restricts third party packages only:
`stdlib` uses are not restricted by it. A stdlib name listed in `packages` is accepted and changes
nothing (it only keeps itself from being stale while used). To restrict the standard library, deny
the names. A rule matches a package (a crate, a module root), never an item or a sub-path of it:
`std::time` or `std::collections::HashMap` cannot be listed. Banning items needs type resolution
(re-exports, globs, the prelude), which a linter such as clippy's `disallowed-types` and
`disallowed-methods` has and driftwall does not. Files with no owner and files owned by an undeclared node produce no finding, as for
edges.

**Tests.** A use written in test code (`test_only`, see "Import kind") is exempt from both kinds
of rule, and there is no rule for tests: a test imports its framework, fixtures and helpers freely.
Test files also do not count as users of an allow-list entry (see staleness).

**Findings.** One `forbidden-package` error per use, at the file and line of the import, naming the
node, the package, its kind and the rule line: "`db` imports `lit` (third-party) but
architecture.mmd:12 `%% packages db` does not list it", or "... but architecture.mmd:13
`%% forbid-packages db` forbids it". Message and hint (remove the import, or ask to approve the
change of the rule) follow "Rules (violation kinds)".

**Staleness.** An entry of a `packages` line that no non-test package use of a file of the node
matches is the warning `stale-package` at the line of the rule, naming the entry and the node, like
`stale-map`. `forbid-packages` entries are never stale: a deny-list that nothing violates is its
purpose. A node that owns no file at all has every entry stale.

A rule may also be declared for the same part of every feature with `%% each features: packages
service: serde` and `forbid-packages view: sqlx`, see "Edge templates": each expansion is an
ordinary rule of the node `<feature>-<role>`, whose names add up with the written lines.

`brief`, `neighbors` and `where` show the package uses (see "CLI surface").

## Contract editing

`diagram` also edits a contract as text, for a visual editor that has no business rewriting a file
it only meant to change in one place. It is two pure functions, text in and text out, with no I/O:

- `outline(source) -> Outline` lists the statements with their 1-indexed lines, in file order, so an
  editor can show and select source lines. It is the `parse` error when the source does not parse.
  `Outline` has `header_line`, `boundaries` (`id`, `label`, `parent`, `line`, `end_line`), `nodes`
  (`id`, `label`, `parent`, `line`), `edges` (`from`, `to`, `kind`, `label`, `line`) and `directives`
  (`kind`, `subject`, `text`, `line`). A label is as written, `None` for a bare id. An edge `kind`
  is the `brief` JSON name (`implemented`, `planned`, `test`, `planned-test`, `type`, `planned-type`,
  `type-test`, `planned-type-test`), and its `label` is only a display label, never `test` or
  `type`. A directive `kind` is `budget`, `map`, `packages`, `forbid-packages`, `exports`, `order`,
  `order-open`, `isolated`, `no-cycles`, `tests`, `facade`, `deny` or `each`; its `subject` is the
  node before the colon (`facade` has one when it lists exactly one node), and `text` is the comment
  after `%% `. A plain comment is not listed. Everything serialises with snake_case field names.
- `apply(source, ops) -> Result<String, EditError>` applies `EditOp`s in order and all or none. An
  `EditError` has the 0-indexed `index` of the op that failed and a `reason`; no text comes back.
  An op is JSON `{"op": "<name>", ...}` with the fields below, and `EdgeKind` is written as in the
  outline.

Before every op the text must parse (except `set_source`, which may repair a text that does not).
After every op the result is parsed again and its outline checked for the op's effect (the node
exists under its new parent, the edge has its kind, and so on). If the result does not parse, the
op fails with the parse error as the reason, so an edit never leaves a contract `lint` rejects.

### Ops

| op | does |
| --- | --- |
| `add_node {id, label?, parent?}` | writes `id["label"]` or a bare `id` after the last node written directly in `parent` (or at the top level). With none, after the `subgraph` line, or after the header. |
| `set_label {id, label?}` | sets, replaces or removes the label of a node or a boundary. |
| `move_node {id, parent?}` | moves the declaration line into another boundary or to the top level, after the last node there, reindented. Moving to where it is changes nothing. |
| `delete_node {id}` | removes the declaration, every edge line with the node at an end, and every `budget`, `map`, `packages`, `forbid-packages`, `exports` line about it and a `facade` line that lists only it. |
| `add_boundary {id, label?, parent?}` | writes `subgraph id["label"]` and `end` after the last boundary written directly in `parent` (or at the top level); with none, after the last node there, else after the `subgraph` line or the header. |
| `delete_boundary {id}` | removes an empty boundary, its two lines. |
| `add_edge {from, to, kind}` | writes `from <arrow> to` after the last edge line; with no edge, after the last top-level node or boundary `end`, else after the header. `kind` is written as `-->`, `-.->`, `-->\|test\|`, `-->\|type\|`, `-->\|type, test\|` and the dotted forms. |
| `delete_edge {from, to}` | removes the line of the edge. |
| `set_edge_kind {from, to, kind}` | rewrites that line only, with the new arrow. A display label (`-->\|uses\| b`) is kept when the new kind is plain `implemented` or `planned` and dropped for any other kind, which have their own label. The same kind changes nothing. |
| `set_directive {kind, subject, value?}` | writes `%% <kind> <subject>: <value>` for `budget`, `map`, `packages`, `forbid-packages` or `exports`. The first existing line of that kind and subject is replaced in place and the others removed. With none, the line goes after the last directive line of that kind, or after the last non-blank line of the file. No `value` removes the lines. An empty `value` is valid for `packages` (`%% packages config:`). |
| `rename_id {from, to}` | renames a node or boundary in its declaration, the edge lines that name it, the subject of a subject directive, and the ids in an `order`, `order open`, `isolated`, `deny`, `each` and `facade` line. Whole ids only: `core` is not found in `core-db`. |
| `remove_line {line}` | removes a blank line, or a bare `%%` before the header (the `bare-comment` fix). |
| `set_source {text}` | replaces the whole text, which must parse. |

### Text rules

- Every byte an op does not need to change stays: no reformatting, no reordering. Only the lines an
  op names are written, and a line it writes is rebuilt as `<indent><statement>`, so trailing
  spaces and extra spaces inside it do not survive.
- Line ends. The first line end of the file is the one new lines get, and every other line keeps
  its own, so a CRLF file stays CRLF. A file with no final newline has none after the edit: when a
  line is added or removed at the end, the former last line gains or loses its end instead. A
  leading byte order mark stays.
- Indentation. A new line copies the indentation of its siblings: the line it follows, else another
  child of the same boundary. With no sibling it is the indentation of the parent line (the
  header, for the top level) plus one step, the shallowest indentation in the file, two spaces when
  the file has none. A directive copies the indentation of the directive it follows.
- Comments. A comment above a deleted statement stays, whether or not it described it. Nothing
  tries to be clever. No op adds blank lines.
- Ids must match `[A-Za-z][A-Za-z0-9_-]*`. A label is written as `["..."]` and the grammar reads
  it up to the first `"`, so a label with a `"` fails (there is no escape), and so do an empty
  label (it cannot be drawn: remove the label instead) and one with a line break. A directive
  `value` with a line break fails. The subject of a module-form `map` (`feat-*`) is
  valid for `set_directive`. Ids Mermaid cannot draw (`class`, `end-user`) are accepted, as
  by `parse`, and `rename_id` is how they are fixed.

### Failure reasons

An op fails, with its index, when:

- an id is not valid, is already declared (`` `a` is already declared on line 5 ``) or is not a
  declared node or boundary, and a parent is not a declared boundary;
- a label cannot be written, see above;
- `delete_node` finds the node still named by a line it will not rewrite: a `deny`, an `each`, an
  `order` or an `isolated` line, or a `facade` line that lists other nodes too. The reason names
  the line and its text (`` `a` is still named on line 21 (`%% deny a: store`): edit that line
  first ``);
- `delete_boundary` finds the boundary holding a line that is not blank, an edge ending at it, or
  a directive naming it;
- `rename_id` finds the id in the list of an `each` line. The words of an `each` list are roles or
  fixed ends, which only the whole contract can tell apart, so the line is not rewritten. The
  subject of an `each` line is renamed;
- `add_edge` names a pair that already has an edge (either kind), or an end that is not declared;
  `delete_edge` and `set_edge_kind` name a pair with no edge. The reverse pair is a different pair;
- `set_directive` is given a kind that is not a subject directive;
- `remove_line` is given a line that is out of range, not blank, or not a bare `%%` before the
  header;
- the result does not parse (a node moved out of a boundary that an edge needs, a budget with an
  unknown measure, an undeclared node in a `packages` line), with the parse error as the reason.

## Ownership

A `.arch` file contains `node: <id>` and, optionally, `scope: here` (comments start with `#`; each
directive at most once, `node:` is required; a leading UTF-8 byte order mark is ignored, as in the
contract). It tags its directory and all subdirectories, until a
nested `.arch` overrides it. Source files are found by walking the repo with the `ignore` crate, so
`.gitignore` is honored. `.driftwallignore` (gitignore syntax) adds exclusions. A directory below
the root that is a real repository (a nested repository, a submodule, or a git worktree such as an
agent's checkout under `.claude/worktrees/`) is not walked, as git does not walk it. It is one when
its `.git` is a file whose content starts with `gitdir:`, or a directory that holds `HEAD`; an
empty `.git` file or directory, or any other content, marks no repository and hides nothing: its
files are another checkout, not part of this one, so they are neither linted nor counted. Only files with a
supported extension count as source. One exception: an HTML file
(`.html`, `.htm`) counts as source only when it holds a `<script` element, see "Svelte and HTML";
any other HTML file is an asset, so documentation and fixture pages never become unmapped files.
A file with no extension counts as source when its first line is a shebang that names a supported
interpreter, see "Source languages by file".

`scope: here` limits the tag to the files directly in its directory: it is not inherited by any
subdirectory, so a source file added below it finds the next `.arch` further up, or none and is
`unmapped-file`. Without `scope:` the tag covers the whole subtree, as above. `here` is the only
accepted value, and a `scope:` line without a `node:` line is the same `missing node` error as an
empty file. The scope is a typed field of the tag (`Scope::Subtree`, the default, or `Scope::Here`).
`where` and `scan` answer through the same rule: a `scope: here` file is skipped for any file that is
not directly in its directory, and the search continues in the directories above it.

### Contract map (`%% map`)

A repository can adopt a hand-designed diagram without any `.arch` file: the mapping from code to
nodes may live in the contract itself, which may sit anywhere (`docs/architecture.mmd`).

```
%% map ui: src/ui/, src/components/**/*.svelte
%% map api: src/api/
%% map ui: src/shared/ui.ts
%% map store-*: src/stores/
```

**Syntax.** A comment line whose first word after `%%` is `map` (any whitespace around the words, any
position in the file, like `exports`). It is `%% map <target>: <glob>[, <glob>...]`. A comment that
starts with the word `map` and does not have this form is a contract error with its line number,
never a plain comment (`%% map of the system` is an error). The target is a node id, which must be a
node the contract declares (declaration order does not matter, as for `exports`), else the error
is reported at the map line. Several map lines may name one node. The line number of every rule is kept
in `Contract::maps` and is not part of the contract's equality, so a contract round-trips through
`render` with its rules.

**Globs** are relative to the repository root (the lint root), whatever directory the contract is in.
A leading `/` or `./` is dropped, so `src/ui/` and `/src/ui/` are the same glob. They are anchored:
`ui/` never matches `src/ui/`. Segments are separated by `/`. In a segment `*` matches any run of
characters and `?` one character, neither crossing a `/`. A segment that is exactly `**` matches any
number of whole segments, none included. A glob that ends in `/` names a directory and matches every
file below it at any depth (`src/ui/` is `src/ui/**`); `./` (or `/`) is the whole repository. Any
other glob matches a file path exactly, so `src/*` is the files directly in `src` and `src/ui`
without a slash matches only a file called `ui`. This is the gitignore dialect `.driftwallignore`
uses, with two differences chosen so that the answer is exact: globs are always anchored, and `*`
never reaches into a subdirectory through a matched directory name. A glob must not be empty or
start with `!`, and has no `..` segment, no `\`, no `[`, `]`, `{` or `}`, and `**` only as a whole
segment. A repeated glob (after dropping `./`) anywhere in the contract is an error at the second
line. The list is split at commas, so a glob has no comma. Globs apply to every walked file, source or
asset or excluded, as a `.arch` tag does, but only a source file can be `unmapped-file`.

**Specificity.** A file belongs to the node of the matching glob that is most specific. The
specificity of a glob is, compared in this order,

1. the number of leading segments that are literal (hold no `*` or `?`): `src/ui/` is 2, `src/*.ts`
   is 1, `**/x.ts` is 0;
2. whether the glob matches files by pattern (it does not end in `/`) rather than as a whole
   subtree: at the same depth `src/*.ts` beats `src/`, and `ui/src/components/*.test.tsx` beats
   `ui/src/components/`. An exact file glob also counts as a file glob;
3. the length of the literal prefix: the literal segments, each followed by the `/`, then the
   literal characters of the first wildcard segment before its first wildcard (`src/ui/a*.ts` is
   `src/ui/a`, 8; `src/ui/` is 7);
4. the length of the literal suffix: for a file glob whose last segment has a wildcard, the literal
   characters after its last wildcard (`*.test.tsx` has `.test.tsx`, 9; `src/*.ts` has `.ts`, 3).

So `src/a*.ts` beats `src/*.ts` (step 3), and `src/*.test.ts` beats `src/*.ts` (step 4).
A deeper directory glob therefore beats its parent, as the nearest `.arch` does. Two globs of the
same node, or of the same module target, never conflict. A tie between the most specific globs of
different targets for one source file is a contract error (exit `2`): `<contract>:<line> and
<contract>:<line> both map <file> with equal specificity (<glob>, <glob>)`, naming the lines and the
first such file in path order. Only source files can raise it: for an asset or excluded file a tie
means no owner, so a tie never fails a scan through a file that is not code. A file no glob matches is
unowned, and `unmapped-file` exactly as without a map, unless it is an entry file that declares
nothing, which is folded (see "Module nodes").

**Module form.** `%% map <prefix>*: <dir>/` (`%% map *: <dir>/` for no prefix, `<prefix>` as in
`node: <prefix>*`, ending in `-`) makes every module in the directory its own node by the module rule
of "Module nodes" (test files, entry files, folded entry files, leading underscores, a derived id that is
no valid node id is an error, at the map line). It is the whole `<dir>/` subtree with a derived node,
so it takes part in specificity like any directory glob, and a more specific plain glob inside it wins.
The value is exactly one glob, a directory without wildcards ending in `/` (`./` for the root). The
derived nodes are checked against the contract like those of a `node: *` tag: `unknown-node`, located
at the map line.

**One mechanism per repository.** A contract with any `%% map` line decides ownership alone: `.arch`
files are not read, so one with a mistake does not fail the scan. When some exist anyway, `lint`
reports them once as the warning `ignored-tag-files` (count and the first 3 paths, sorted), not a tool
error: a repository can move to maps in steps, and `--strict` makes it a failure when it should be
finished. A contract without map lines works as before.

**Templates.** `%% each <boundary>: map <dir>/` expands to one module-form line per child boundary,
see "Edge templates". The expansions are ordinary rules of this section, kept in `Contract::maps`
with the template they come from, and `render` writes only the template.

**Staleness.** A glob that matches no walked file (source, asset or excluded file, ignored files
excluded) is the warning `stale-map` at its line, naming the glob. It is judged on the glob alone, not
on the files it wins, so a glob shadowed by a more specific one is not stale.

**Where.** `where <file>` answers `<node> (via <contract>:<line> (map <glob>))` with the contract path
as given and the glob as written (`(each <boundary> map <pattern>)` for a glob that a `%% each`
map line of "Edge templates" expanded to); JSON `arch_file` is the contract path and `map` is `{line, glob}`
(absent for a `.arch` decision). `where` uses maps when the contract (`--contract`, else the default
if it exists and is valid) has map lines. `brief` and `neighbors` show as the `dirs` of a node the
globs of its plain map lines as written, and, for a module-form line, the module paths of the files it
owns, as for a `node: *` tag.

### Source languages by file

The table of file names to languages is data in `src/ownership/language.rs`. Matching is
case-sensitive.

| Language | Files |
| --- | --- |
| TypeScript | `.ts`, `.tsx`, `.mts`, `.cts` |
| JavaScript | `.js`, `.jsx`, `.mjs`, `.cjs` |
| Python | `.py`, and extensionless files whose shebang names Python |
| Rust | `.rs` |
| Svelte | `.svelte` |
| Html | `.html`, `.htm`, only with a `<script` element |
| Swift | `.swift` |
| Go | `.go` |
| Shell | `.sh`, `.bash`, `.zsh`, and extensionless files whose shebang names a shell |

**Extensionless scripts.** Only a file whose name has no extension (`deploy`, `pre-commit`, and a
hidden name such as `.profile`: no `.` followed by text) is sniffed, so `deploy.old` or `run.txt`
never is. The first line must start with `#!` (no space, no byte order mark before it; later lines
are never read, and at most the first 256 bytes of the line). After `#!`, spaces are skipped and the
interpreter is the first word, and the name is the last `/` segment of that word. When the name is
`env`, the interpreter is instead the first following word that does not start with `-` and holds
no `=` (`#!/usr/bin/env -S python3 -u` is `python3`), and again its last segment is the name. Then:

- `sh`, `bash`, `zsh` or `dash` makes the file Shell;
- `python`, or `python` followed only by digits and dots (`python3`, `python3.12`), makes it Python;
- anything else (`node`, `perl`, `fish`, `ksh`, a missing interpreter) does not: the file is an
  asset.

A file whose first line is not UTF-8, or that cannot be read, is an asset, so sniffing never fails a
scan. A sniffed script is source like any other: it is owned or unmapped, excluded under `vendor/`,
and an import target. An extensionless Python script is never imported by Python code: only `.py`
files are Python import targets.

### Excluded files

Minified, vendored and generated code is not the project's own source, so the scan leaves it out by
default. A source file is excluded when

- it is below a directory named `vendor` or `third_party` (at any depth), reason `vendored`; or
- its name has the form `<name>.min.<ext>` (the second to last dot-separated part is exactly
  `min`: `htmx.min.js`, `app.min.mjs`, `site.min.css`), reason `minified`; or
- it is below a directory named `dist` (at any depth), reason `generated`; or
- one of its first 5 lines contains, ignoring case, `@generated`, `do not edit`, `auto-generated` or
  `autogenerated`, reason `generated`. Only the first 5 lines are read, and a line that is not UTF-8
  is read lossily.

A file that matches several gets the first of `vendored`, `minified`, `generated`. Excluded files are
never parsed, never in `Ownership::owners` and never `unmapped-file`: their own imports are not read.
They are not silently dropped: `Ownership::excluded` maps each reason to the sorted set of excluded
paths, so a report can show them. `.arch` files are never excluded.

**Excluded files are import targets.** Leaving a file out of the scan does not make it disappear
from the repository, and an import of it is real code that depends on it. An excluded file is
probed exactly like a source file (see "Probing"), so `./font-metrics.mjs` finds the excluded
`font-metrics.mjs` before it would find `font-metrics.d.mts`, and `./g.mjs` is no
`unresolved-import` when `g.mjs` exists and was excluded. Such an import is a resolved import of kind
`runtime` unless the import says otherwise (see "Import kind"), it records its symbols like any
other, and it is a dependency on the node that owns the excluded file. The owner is decided by the
tag rules of source files, as for assets: `Ownership::excluded_owners` maps each owned excluded file
to its node, an excluded file that no tag covers (or whose derived name under `node: *` is not a node
id) is in no map and is a target with no owner, which makes no edge. When the owner is not a node
the contract declares, the import is recorded as an `undeclared-owner` skipped reference, as for an
asset (see "Asset files"), with the message ``excluded file `<path>` is owned by `<node>`, which the
contract does not declare``. Excluded files stay out of `owners`, `unmapped`, every file count and
every module-node derivation: they only resolve and have an owner.

A project opts files back in with a negated pattern in the `.driftwallignore` at the repository
root (`!vendor/mine/`, `!static/app.min.js`, `!dist/`, `!src/api.gen.ts`): a file whose path that file whitelists is source
again. Only the root `.driftwallignore` is consulted for opt-in; negations in nested
`.driftwallignore` files still work for ignoring (the walker applies them) but do not opt back in.

### Asset files

Every other file the walk reaches (`.json`, `.css`, `.svg`, `package.json`, a README, ..) is an asset.
Assets get an owner by the tag rules of source files: the nearest `.arch` decides, and under `node: *`
the module rule names the node by the file name up to its first `.` (so `a.css` joins `a.ts`).
`Ownership::asset_owners` maps each owned asset to its node and `Ownership::asset_unmapped` lists the
ones no `.arch` covers. Assets are never reported as `unmapped-file` and never create `.arch` tags to
validate, and they change nothing about `owners`, `unmapped`, `excluded` or any file count: a node's
file count is its source files. An asset whose derived module name is not a valid node id
(`.eslintrc.json` under `node: *`) is listed in `asset_unmapped` and is never an error, because an
asset must not be able to fail the scan. The vendored and minified rules (see "Excluded files") apply
to source only, so an asset below `vendor/` is still an asset. `.arch` files are not assets, and ignored
files (`.gitignore`, `.driftwallignore`) are not walked, so they are neither assets nor resolvable.

An import of an asset whose owner is not a node the contract declares (a tag names an undeclared
node, or `node: *` derives one the contract lacks, so no edge can exist) is not silent. When the
importing file is owned by a declared node, `lint` records it as a skipped reference with reason
`undeclared-owner` (see "Skipped references"). Its specifier is the repository path of the asset,
since the import as written is not kept, and its message is ``asset `<path>` is owned by `<node>`,
which the contract does not declare``. It is attributed to the node of the importing file, shows in
`brief` and `neighbors`, and is no lint finding. An import of a source file keeps its behaviour:
a target owned by an undeclared node is no edge and no record, as `unknown-node` already reports
the tag. An asset that no tag covers, and an importer that no declared node owns, produce no record.

### Blind spots

What driftwall cannot see must never be silent. Beside the source files it reads, the scan keeps a
census of every file it leaves unread, and the import collection keeps every reference it cannot
follow. The census is data, never a finding: it changes no owner, no `unmapped-file`, no edge and no
exit code. It lives on `Ownership` next to `excluded`:

- **Not read**, `Ownership::unread`: a map from a key to the sorted set of walked files of that key.
  The key is the file extension (no dot, case-sensitive) when it is in the fixed table of common code
  extensions `sh bash zsh swift c h cc cpp hpp m mm java kt kts rb php cs lua dart scala ex exs
  erl hs ml clj vue astro pl r sql ps1 cmd bat mc zig nim svelte html htm`, minus every extension the language
  table supports (so adding a language removes its extensions from `unread` by itself: `ts` is never
  here). A file with no extension at all whose first two bytes are `#!` has the key `shebang`. The
  files are the walked ones: ignored files (`.gitignore`, `.driftwallignore`) are not walked and are
  not counted here. An unread file is also an asset and resolves as one, as before.
- **Ignored**, `Ownership::ignored`: the files with a source extension that only `.driftwallignore`
  hides. The scan finds them by walking a second time with the `.driftwallignore` files disabled
  (`.gitignore` stays on: a file git ignores is not part of the repository, so it is never counted),
  and keeping the files of the second walk that the first did not see. The second walk only happens
  when the first one met a `.driftwallignore`. A hidden file in a language without support is not
  counted: nothing would have read it anyway.
- **Excluded**, `Ownership::excluded`, as described above.
- **Skipped references** and **unresolved imports**, the `skipped` and `unresolved` lists of
  `FileImports` (see "Skipped references").

Every census file is attributed to the node that owns its path by the tag rules of source files (the
nearest `.arch`, `scope: here` and `node: *` included, see `owner_in`), or to no node when no tag
covers it, which reports call `unmapped`. A reference is attributed to the node that owns the file it
is written in. Unread, excluded and ignored files never produce `unmapped-file`.

`lint::observe` builds the whole picture as one `BlindSpots` value (`Observation::blind_spots`): each
unread file with its owner and its number of lines (newline bytes, plus one for a last line without a
newline; a file that cannot be read has 0), each excluded and ignored file with its owner, each
skipped reference with its reason and each unresolved import with its owner. All of it is sorted, and
`init` builds the same value without owners and lines, and without the `undeclared-owner` records
only `lint` can make (they need a contract). The two notes therefore agree on a fresh baseline, because
`init` declares every owner it gives an asset (see "Contract and writing"), and differ only by the
`undeclared-owner` references a hand-edited contract adds.

Reports: see "CLI surface". The note line that `lint` and `init` print has the form

```
note: 50 files not read (swift 40, sh 10), 3 skipped references; see driftwall brief
```

Its parts, each present only when non-zero and in this order, are `N files not read (ext n, ..)`
(extensions by file count, descending, then by name, at most 6 then `+N more`), `N files excluded
(reason n, ..)`, `N files ignored by .driftwallignore`, `N skipped references`, `N files with syntax
errors (imports after the error may be missing)` and `N unresolved imports`, joined by `, `, then `;
see driftwall brief`. With nothing to say there is no note line.

#### Unparsed files

A file whose syntax tree has an error or a missing node (a conflict marker, an unterminated string
or template, a half-typed statement, or valid code the grammar does not cover) may lose imports silently: the grammar recovers around the
error, and an import after it can end up inside the error node. Import extraction therefore records
one skipped reference of reason `unparsed` per such file, in every language, at the line of the
first error, with the file as the specifier and the message `the parser could not read past line N:
imports after it may be missing`. The imports that were recovered are kept. It counts as a blind
spot of the node that owns the file: `brief` lists it under `skipped references`, and the `lint` note
counts it apart from the other skipped references, as `N files not fully parsed`. It names what the parser did, not a verdict on the code, because a
grammar can reject valid code. A script of a
Svelte or HTML file counts for the file once however many scripts have errors. The `{ .. }`
expressions that a Svelte file's markup is read for (see "Svelte and HTML") are fragments and never
count. It is not a lint finding.

A language may name known gaps of its grammar: error nodes that valid code produces and that cannot
hide an import, which do not make the file unparsed. Shell has one: tree-sitter-bash reads a `case`
pattern that joins several quoted strings and globs (`*"a"*"b"*)`) as an error node standing in the
`case` statement or item. Such a node is excused when it holds only pattern parts (words, globs,
strings, expansions), since a pattern is never a command; the item's body and what follows parse
as usual. Any other error in the file still counts.

A source file that is not valid UTF-8 (a Latin-1 comment, a binary fixture with a source extension)
is read with each invalid byte sequence replaced by U+FFFD, so it never stops the run. Its imports,
which are ASCII, are read as usual; replaced bytes inside code may make it `unparsed` as above.

### Module nodes (`node: *`)

A `.arch` file may contain `node: *` instead of an id. Then every module directly in that
directory is its own node, named by a fixed rule, with no further tagging:

- A source file is a module. Its node id is the file name up to the first `.`, so `gitlab.rs` is
  `gitlab` and `gitlab.test.ts` joins `gitlab`.
- **A test file never creates a node of its own.** A file is a test file when its name has a part
  `test` or `spec` between two dots (`a.test.ts`, `a.b.spec.d.ts`, `snap.test.json`), or is
  `test_<x>.py`, `<x>_test.py`, `<x>_test.rs` or `<x>_tests.rs` (`<x>` not empty). Its name is
  derived as above (`rows.test.ts` is `rows`, `test_rows.py` is `test_rows`), but it keeps that
  name only when a non-test module directly in the same directory has it: a source file that is
  not a test file and derives it, or a subdirectory of that name that holds source files at any
  depth. Otherwise it joins the node of the directory itself, the node an `index.*` file there
  gets (`rows.test.ts` next to no `rows.*` module, in `src/`, is the node `src`; in the repository
  root it is `root`). So `rows.test.ts` beside `rows.ts` is `rows`, and every orphan test of a
  directory is one and the same node. The rule applies to assets too, and to files directly in
  the directory only: a file in a subdirectory is named by the subdirectory, as above. The
  non-test modules of a directory are fixed by the files the scan sees, so `lint`, `where` and
  `init` agree.
- Entry files (`mod.rs`, `lib.rs`, `main.rs`, `index.*`, `__init__.py`, `__main__.py`) are named by
  their file stem too (`main`, `lib`), except `mod.rs`, `index.*`, `__init__.py` and `__main__.py`,
  which are named after their directory: `__main__.py` joins its directory's node like
  `__init__.py` does.
- A subdirectory whose name equals a sibling module's id (Rust `gitlab.rs` plus `gitlab/`) belongs to
  that module's node. Any other subdirectory is one node named after the directory.
- Leading underscores are stripped from every derived name, file or directory: `_private.py` is
  `private`, `__tests__/` is `tests__`, `_x.py` and `x.py` share the node `x`. A name that is empty
  after stripping (`_.py`, `__/`, a hidden file such as `.eslintrc.js`) is invalid.
- **A file that declares nothing never creates a node of its own (a folded entry file).** An entry
  file is one named `__init__.py`, `lib.rs`, `main.rs` or `mod.rs`. It *declares nothing* when its text holds
  nothing but comments and

  - Python: string-literal statements (a docstring); any other statement, `pass` included, is a
    declaration;
  - Rust: attributes and `mod` or `pub mod` (also `pub(..) mod`) declarations without a body. A `use`
    or `pub use` is a declaration (a re-export depends on what it re-exports), and so is any item
    or an inline `mod x { }`.

  The check is textual and any doubt means "declares something". Such a file is *folded* when no
  other module of the directory has the name it would derive (`mybot` for `src/mybot/__init__.py`,
  `lib` for `src/lib.rs`): the modules that decide this, the `peers`, are those of the files that do
  not declare nothing, so an entry file never keeps itself alive. A folded file stays in the region
  but is in no owner map: neither owned nor `unmapped-file`, no node derived from it, and it is
  listed in `Ownership::folded`. It is still a known file, so an import of it resolves, and since
  nothing owns it the import makes no edge and no record: it has nothing to depend on. When a module
  has the name (`lib.rs` beside `lib/x.rs`, `__init__.py` beside a module named like its directory),
  the file joins it as before. The rule applies to files in subdirectories too: a subdirectory
  holding only a folded file derives no node. A declarations-only `mod.rs` is named after its
  directory like `__init__.py`, so under `node: *` or `%% map <prefix>*: <dir>/` it folds unless a
  module of the directory has that name (a feature `billing/mod.rs` beside `controller/` and
  `service/` derives no `billing-billing`). Under a plain `node: <id>` tag, or a `%% map` of one
  node, a file a rule covers belongs to that node, folded or not. Because reading the file is
  needed, ownership reads the entry files of the scan (`lint`, `init`, `where`, `explain`), a
  handful per repository; `lint`, `where` and `init` use the one rule (`ownership::folds`) and
  agree.
- **An entry file that declares nothing and that no rule covers is folded under every mechanism**
  (a `.arch` tag, `node: *`, a `%% map` line of either form), not `unmapped-file`: it is listed in
  `Ownership::folded`, has no owner and no node, and an import of it resolves and makes no edge. A
  Rust feature module whose `mod.rs` only declares `mod controller; mod service;` therefore needs
  no map line of its own. The same file with a `use`, an item or an inline `mod x { }` is a
  declaration, and stays `unmapped-file` when nothing covers it. A file a rule covers keeps its
  owner. `where` and `explain` answer it as folded with no rule to name (see "CLI surface"), and
  `init` plans such a file as before, so the tags it writes cover it.
- A nested `.arch` still overrides, as everywhere else.
- A derived id that is not a valid node id is an error at the `.arch` file, never silently renamed.

`node: <prefix>*` derives the same modules but gives each id the prefix: the node of `components/`
under `node: ui-*` is `ui-components`. A prefix matches `[A-Za-z][A-Za-z0-9_-]*-` (it ends in `-`);
anything else before the `*` is an invalid id error at the `.arch` file. The prefix is a typed part
of the tag (`Tag::Modules(Prefix)`; a plain `*` has the empty prefix). The derived id is the prefix
followed by the module name, and it must be a valid node id with a non-empty module name, so `ui-`
plus `9lives` is valid but `ui-` plus the empty name is not.

`init` writes `node: *` into a directory that directly holds two or more modules (see `init`). An
entry file directly in the repository root (`index.ts`, `__init__.py`) is named `root`, since the
root directory has no name of its own. `unknown-node` reports a derived node the contract does not
declare at the `node: *` line of its `.arch` file.

## Import semantics

- An import is an edge only when it resolves to a repository file owned by a different node. The
  file is a source file, an excluded file (see "Excluded files") or, for TypeScript and JavaScript,
  an asset (see "Asset files").
- Imports inside one node are ignored. Third party and standard library imports are not edges: they
  are recorded as package uses, see "Package uses".
- A relative import that resolves to nothing is an `unresolved-import` warning, never silently
  dropped, whatever extension the specifier has (`./missing.json` included), unless git ignores its
  target: then it is the skipped reference `ignored-target` and a dependency on the node that owns the
  path (see "Import kind"). So is a Python absolute
  import into a first-party package that holds no such module, see "Python resolution".
- Files with no owner never produce edge findings (no cascade from `unmapped-file`).
- Resolution per language: TypeScript and JavaScript are described under "TypeScript and JavaScript
  resolution" below, Svelte and HTML under "Svelte and HTML" (their scripts resolve exactly like
  TypeScript and JavaScript). Python handles relative imports, `__init__.py`, and absolute imports against
  an ordered list of import roots, see "Python resolution" below. Rust handles `use crate::`, `use super::`, and `mod` declarations are
  containment, not edges; see "Rust resolution" below.
  A named import through a module that re-exports the name is attributed to the file that defines
  it, see "Re-exports".
  Swift imports resolve through the targets of `Package.swift` (see "Swift resolution"), Go imports
  through the modules of `go.mod` files to the files of a package directory (see "Go resolution") and shell
  `source` commands through literal and script-relative paths (see "Shell resolution").
- Extraction is tree-sitter based and driven by a per-language table (extensions, grammar, query),
  not a trait hierarchy. Adding a language means adding a table entry and a query.

### TypeScript and JavaScript resolution

A specifier is resolved in this order, the first step that applies deciding.

1. **Suffix.** A bundler query or fragment is not part of the file name: everything from the first
   `?`, or from the first `#` that is not the first character, is removed before resolution
   (`./a.svg?raw`, `./w.ts?worker`, `./a.css?inline`, `./x.png?url&v=2`, `./a#frag`); a `raw`, `url`
   or `inline` query decides the kind of the import, see "Import kind". Messages
   (`unresolved-import`, skipped references) keep the specifier as written. A specifier that starts
   with `#` is a package `imports` key.
2. **Relative** (`.`, `..`, `./x`, `../x`): the path is joined onto the directory of the importer and
   probed, see "Probing". A relative specifier that probing does not satisfy is an
   `unresolved-import`, whatever its extension.
3. **Aliases.** The `paths` and `baseUrl` of the governing config (see "Governing config") yield
   candidate paths that are probed like a relative path. Then the `resolve.alias` entries of the Vite
   config that governs the file (see "Vite aliases") are tried.
4. **Workspace packages**, see below.
5. **Package `imports`**, for a specifier that starts with `#`, see below.
6. **Package check.** A Node builtin or a declared dependency is not a repository import: it is a
   package use (see "Package uses"). Anything else is skipped as `undeclared-package`, and is a
   package use too.

The first of steps 3 to 5 that finds a file wins. A `paths` pattern that matches the specifier and
finds no file is an alias, treated like a Vite alias whose target has no file (see "Vite aliases"):
it is skipped as `alias-target-missing` when no known file lies at or below its target, and ends the
resolution silently otherwise, in both cases unless a Vite alias, a workspace package or an
`imports` key resolves the specifier. The target is the first candidate of the matching pattern,
after substitution and before probing.

#### Probing

A candidate path (a relative path, an alias target, a package entry) is looked up against the files
the scan knows. The first that exists wins, in this order:

1. the path itself as a source file (an excluded file counts as one, see "Excluded files"), then the
   path itself as an asset (see "Asset files"). A candidate
   written with a trailing `/` is a directory and skips this step and the next two;
2. the path with an extension appended, in this order: `ts`, `tsx`, `d.ts`, `mts`, `cts`, `d.mts`,
   `d.cts`, `js`, `jsx`, `mjs`, `cjs`, `svelte`. The extension is appended, so `user.service` finds
   `user.service.ts`. `svelte` comes last, so a specifier that resolves without it never changes
   meaning when a component of that name is added. Neither TypeScript nor Vite appends `.svelte`
   themselves (the Svelte tooling expects the extension written out), so this step is a leniency of
   driftwall and not a mirrored behaviour: `import X from './X'` finds `X.svelte` only when no
   TypeScript or JavaScript file of that name exists;
3. when the path is written with a JavaScript extension, the TypeScript files that compile to it:
   `.js` finds `.ts`, `.tsx`, `.d.ts`; `.jsx` finds `.tsx`; `.mjs` finds `.mts`, `.d.mts`; `.cjs` finds
   `.cts`, `.d.cts`;
4. `index.<ext>` in that directory, with the extensions of step 2.

Step 1 is why an existing file always wins over an appended extension: `../b/both.svelte` is the
component `both.svelte` even when `both.svelte.ts` (a Svelte 5 module) exists next to it, and
`../b/both` finds `both.ts` or another listed extension before `both.svelte`.

A declaration file (`decl.d.ts`) is a source file like any other, so
`import type { D } from '../types/decl'` resolves to it. A probe never adds an asset extension: `./data`
does not find `data.json`.

An import whose probe ends on an asset is a resolved import of kind `asset` that uses no symbol. This
holds for relative specifiers, alias targets and package entries alike.

#### Governing config

`extends` is followed when it is a relative path (`./base`, `../tsconfig.base.json`, with or without
`.json`) or an array of them (TypeScript 5): a later entry of the array overrides an earlier one, and
each entry is followed through its own `extends`. A package (`@tsconfig/node18`), a path that leaves the
repository and a file that is missing or malformed are ignored.

A file is governed by the `tsconfig.json` (else `jsconfig.json`) in its own directory or, failing that,
in the nearest ancestor directory. A solution-style config (`"files": []` and non-empty
`references`) that defines neither `paths` nor `baseUrl` after `extends` has no aliases of its own.

When the nearest config is solution-style, its `references` are candidates, in the order written. Each
`path` is a directory (its `tsconfig.json`, else `jsconfig.json`) or a config file, relative to the
solution config. A reference that is missing, malformed, or leaves the repository is skipped, and a
referenced config that is itself solution-style is not followed further. The file is governed by the
first referenced config that includes it, and that config's `paths` and `baseUrl` (after its own
`extends`) apply. When no reference includes the file, the solution config is as if it were absent: the
nearest config above it applies, as it did before references were read.

A referenced config includes a file when

- the file is listed in its `files` (a path relative to the config), or
- the file matches a pattern of `include` and no pattern of `exclude`. A config with neither `files`
  nor `include` has the `include` `**/*`, every file below its directory.

`include`, `exclude` and `files` are read from the config or, when it does not set one, from the
nearest config of its `extends` chain that does, relative to the directory of the file that sets it.
Patterns are relative to that directory: `*` matches any characters inside one path segment, `?` one
character, `**` any number of directories (also none). A pattern whose last segment has no `.`, `*`
or `?` names a directory and everything below it, so `src` includes `src/a/b.ts`; any other pattern
names files, so `src/*` includes `src/b.ts` and not `src/a/b.ts`. A leading `./` is ignored and a
pattern that leaves its directory matches nothing. `exclude` does not apply to `files`. `compilerOptions` such as `rootDir` and the file
extensions TypeScript would compile do not decide inclusion.

#### Vite aliases

A Vite config (`vite.config.js`, `.mjs`, `.ts`, `.cjs`, `.mts` or `.cts`, the first in that order when a
directory holds several, and only a config that is a known file) governs the files at or below its
directory. Its `resolve.alias` is read like the `root` option (see "Vite root"): the config is never run,
and the object is found by the same rules, only a `resolve` key directly in it counts and an
`alias` key directly in that. The alias is read when it is

- an object, `{ 'mrc-wasm': <path>, other: <path> }`, each key a plain string literal or a plain
  identifier, in the order written;
- an array of objects, `[{ find: 'x', replacement: <path> }]`, in the order written, `find` a plain
  string literal and `replacement` a path.

An entry whose key or `find` is anything else (a regular expression, a computed key, a spread) or
whose path is not recognised is ignored. A `<path>` is read with the forms the Vite root reader
understands: a plain string literal, relative to the config directory (`'./src'`), `__dirname` and
the other forms of the config directory, `path.resolve(__dirname, 'a', 'b')` and `path.join(..)`,
`fileURLToPath(new URL('./a', import.meta.url))`, also written `new URL(..).pathname`. A path that is
absolute or leaves the repository is not recognised.

A specifier matches an entry when it is the key or starts with the key and `/`. The first entry that
matches, nearest config first (a config in a directory nearer to the file than another one is tried
before it), decides; the rest of the specifier after the key is appended to the path. That target is
probed like a relative path (see "Probing"), so an alias to a directory finds its `index` file, and
the import resolves like any other: a source file, an excluded file or an asset. When it finds no
file:

- the alias target exists in the repository when some known file (source, asset or excluded) is at
  or below it. Then the specifier is an alias with no file behind it and ends the resolution
  silently;
- otherwise the target does not exist (typically a build output that git ignores: `engine/wasm/pkg`
  for `'mrc-wasm'`) and the import is skipped as `alias-target-missing`, never as `undeclared-package`
  and never silently: its message names the alias and the target, ``alias `mrc-wasm` points to
  `engine/wasm/pkg`, which has no file in the repository``. A tsconfig `paths` pattern and a package
  `imports` key that match and find no file follow the same two bullets, with the target the first
  candidate of the matching pattern or key before probing; their messages name the origin, ``alias
  `#engine` (tsconfig `paths`) points to `crates/wasm/pkg/br_wasm.d.ts`, which has no file in the
  repository`` and ``alias `#engine` (package `imports`) points to ..``. In a report that knows the owners
  (`lint`, `brief`, `neighbors`) the message ends with ``; the target lies in the directory of node
  `engine-wasm` `` when a tag covers the directory the target is in (the nearest `.arch` above it).

When the owner of the missing target is known (`lint`, which has the ownership), the import is also
a dependency on that node, an alias to a build output: the directory holding the target is owned by
a node through a `.arch` tag or a `%% map` glob (the target path is judged like a file directly in
that directory tree, so a subtree glob covers it). The import then counts as an import site of the
edge from the importing file's node to that node, of kind `runtime`, not test code unless the file
is test code, using no symbol (the build output's exports are unknown, so `private-symbol` never
fires on it). A solid edge is realised by it, a planned edge is `planned-realized`, and with no
declared edge it is `undeclared-edge`, so a build output is as checked as a source file. The site
carries `via: "alias-to-build-output"` (JSON `sites[].via`, absent for a plain import) and `brief`
and `neighbors` count it as the property `alias-to-build-output` (see "Import kind"). A target in a directory no node
owns, or inside the importing file's own node, makes no edge. The import stays listed among the skipped
references as `alias-target-missing`, so the blind spot stays visible: the edge exists, but the
symbols and the file are not checked.

A linked package with no entry file (see "Workspace packages") and a relative import into a
git-ignored path (see "Import kind") make the same kind of edge, with `via: "package-to-build-output"`
and `via: "ignored-path"`.

The Vite aliases apply after `paths`, so a `tsconfig` alias that finds a file wins, and before the
workspace packages, the package `imports` and the package check.

#### Workspace packages

A `package.json` with `workspaces` (an array of patterns, or an object whose `packages` is such an
array) declares workspace members. Every such `package.json` counts, at the repository root or nested.
A pattern is relative to the directory of its `package.json`, uses `*`, `?` and `**` as above, and a
pattern that starts with `!` removes directories the earlier patterns matched. A pattern is matched
against the directories that hold, or lie above, a TypeScript or JavaScript source file, so ignored
trees are never consulted. A matched directory is a member when its `package.json` is readable and has
a non-empty string `name`. When two members share a name the first in path order wins. pnpm and lerna
workspace files are not read.

A bare specifier whose package name (`@x/b` for `@x/b/util`, `pkg` for `pkg/sub`) is a member
resolves into that member, before the package check and whether or not the importer lists it as a
dependency. Resolution takes the subpath of the specifier, `.` for none and `./util` for `@x/b/util`:

1. When the member has `exports`, the subpath is looked up in it. `exports` is a subpath map when it
   is an object with a key that starts with `.` (keys that do not are ignored); any other value (a
   string, an array, an object of conditions) is the target of `.`. An exact key wins; otherwise among
   the keys with one `*` that match, the longest prefix wins, then the longest key. The `*` stands for
   the matched text, replaced at every `*` of the target. A target is a string starting with `./`, a
   conditions object, or an array of targets tried in order; `null` and any other value yield nothing.
   A conditions object is searched in the fixed order `types`, `import`, `default`, `require` (never
   in the order the keys are written), other conditions are ignored, and the search descends into
   nested objects with the same order. Every target the search yields, in that order, is probed
   against the member directory and the first that names a file wins. So a `types` target that is not
   in the repository (a build output) falls through to the next condition.
2. When the subpath is `.` and `exports` found no file, the fields `module`, `main` and `types` are
   probed in that order against the member directory, then the directory itself (its `index.*`).
3. When the subpath is longer and `exports` found no file, the rest of the specifier (`util`) is
   probed against the member directory like a relative path.
4. When a candidate is under the `outDir` of the member's tsconfig, it is also tried as the source
   path it maps to: the same path below `rootDir`, with a declaration file turned into the file it
   comes from (`dist/index.d.ts` is `src/index.ts` or `src/index.tsx`, `index.d.mts` is `index.mts`),
   and an `.mjs` or `.cjs` output into its `.mts`, `.cts` or `.ts` source (a `.js` output is already
   mapped to `.ts` and `.tsx` by probing). The tsconfig is the member's `tsconfig.json`, else its
   `tsconfig.build.json`, whichever sets `outDir`, after `extends` as in "Governing config": `outDir`
   and `rootDir` are relative to the config that sets them. With no `rootDir`, the directory of
   the config that sets `outDir` and its `src` directory are the roots. The mapped paths come after
   the declared ones, so a built `dist` that exists still wins.
5. Otherwise the specifier is skipped as `workspace-entry-missing`, with a message that names the
   package and its directory and says to map the build output with `outDir` and `rootDir`: the package
   is a repository member whose entry no known file satisfies, so the import is a blind spot of the
   importer's node, never silent. (A package `imports` key that finds no file is not this
   case: see "Package `imports`".)

A dependency written as a link names a package by another key. In any of `dependencies`,
`devDependencies`, `peerDependencies` and `optionalDependencies` of a `package.json` (the nearest
one at or above the importer that lists the key wins, the first table that lists a key within it):

- `"alias": "file:../a"`, `"link:../a"` and `"workspace:../a"` link the key to the directory, relative
  to that `package.json`. The directory's own `package.json` (the entry, `exports` and tsconfig are
  read from it as for a member, whether or not `workspaces` lists it) decides what `alias` and
  `alias/sub` name. A tarball (`file:./a.tgz`) is an ordinary dependency.
- `"alias": "workspace:@x/a@*"` and `"npm:@x/a@*"` link the key to the member named `@x/a`, with
  the version range ignored. `"workspace:*"` and the other ranges are the key's own name, which
  resolves as a member by name already.
- A link whose directory has no `package.json` with source files, or a `workspace:` link naming no
  member, is skipped as `workspace-entry-missing` for every import of the key, with a message saying
  where it leads. An `npm:` link to a package that is no member (`"r": "npm:react@18"`) is an
  ordinary package, declared under the key.

A reference that is `workspace-entry-missing` and names a package directory (a `file:`, `link:` or
`workspace:../dir` link, including one whose directory does not exist, and a workspace member whose
entry is not in the repository) is also a dependency on the node that owns that directory, exactly
as an alias to a build output is (see "Vite aliases"): the directory is judged like a file directly
in it (the nearest `.arch` above it, or a `%% map` glob that covers it), the site is of kind
`runtime`, test code only when the importer is, uses no symbol, and carries
`via: "package-to-build-output"`. A directory no node owns, or one inside the importing file's own
node, makes no edge. The reference stays skipped as `workspace-entry-missing`, with its target set,
so the blind spot stays visible. A `workspace:` link naming no member and an `npm:` link have no
directory: unchanged, no edge.

#### Package `imports`

A specifier that starts with `#` is looked up in the `imports` field of the nearest `package.json` at
or above the importer that has an `imports` object. Its keys start with `#`; the matching rules, the
`*` patterns, conditions and the probing of targets are those of `exports` above, and targets are
relative to the directory of that `package.json`. A target that does not start with `./` names a
package, not a repository file, and yields nothing. A key that matches and finds no file is treated like a Vite alias whose target has no
file (see "Vite aliases"): the target is its first candidate before probing, and the specifier is
skipped as `alias-target-missing` (message ``alias `#engine` (package `imports`) points to ..``)
when no known file lies at or below it, silent otherwise. A specifier that no key matches, or one with no `imports` field to look in, goes on to the
package check.

#### Packages

A declared dependency is a name listed in `dependencies`, `devDependencies`, `peerDependencies` or
`optionalDependencies` of any `package.json` at or above the file, up to the repository root, because
Node searches every ancestor `node_modules`. A name declared in any one of them is declared.

#### JSDoc type imports

A block comment that starts with `/**` in a TypeScript, JavaScript or Svelte script may name a module
in a type: `@type {import('../../src/types').ImageManifest}`, `@returns {import('./x').T}`,
`@param {import("y")} p`. Each such `import(` is an import of kind `type-only`, resolved like the
specifier of an `import` statement (relative, aliases, workspace packages, package check, assets,
queries), so an unresolvable relative one is an `unresolved-import` and an undeclared package is
skipped as `undeclared-package`. It is read by this form only: the word `import` not preceded by an
identifier character or a `.`, optional whitespace, `(`, optional whitespace, a string in single or
double quotes with no escape, optional whitespace and `)`. When `.` and an identifier
follow the `)`, the import uses that member as its symbol (`ImageManifest`, `T`); with none it uses
no symbol. Its location is the line of the `import` word, inside the comment. A comment that starts
with `/*` but not `/**`, a `//` comment, a string and a `/**/` comment are not read. The comment
is found by the grammar, so a `/**` inside a string literal is not one. It is test code by the file
rules of "Import kind". A JSDoc `@import {T} from './x'` tag is not read.

A triple-slash directive `/// <reference path="./x.d.ts" />` in a TypeScript or JavaScript file is a
`type-only` import of that path, with no symbol, at the line of the comment. The path is relative to
the file whether or not it starts with `./`, and resolves like a relative specifier (probing,
`unresolved-import` when nothing is found). `/// <reference types="..." />`, `lib` and
`no-default-lib` directives are not read.

#### File references (`new URL`)

`new URL('<path>', import.meta.url)` in TypeScript, JavaScript, Svelte and HTML scripts names a file
relative to the file it is written in: Vite bundles a source file reached this way as a module or
worker and copies any other file as an asset, and tests use it to spawn scripts and read fixtures. It
is read by this form only (no heuristic for any other string that looks like a path): a `new`
expression of the plain identifier `URL` whose first argument is anything and whose second argument is
exactly `import.meta.url`. Its location is the line the `new` expression starts on.

- A first argument that is not a plain string literal or a template without substitutions is skipped
  as `dynamic-specifier`.
- The literal is joined onto the directory of the importing file, `.` and `..` folded, with no
  probing (a file reference names the exact file, so no extension is appended and no `index` file is
  tried) and with a `?` or `#` suffix removed. A literal with a URL scheme (`https:`, `data:`) is not
  a repository file and is ignored.
- A known source file (excluded files included) is a resolved import of kind `runtime` that uses no
  symbol, so it is never `private-symbol`, and still a dependency on that file's node.
- An existing non-source file is an `asset` import, as an import of it would be.
- A target that is a directory, does not exist, or leaves the repository (a leading `/` included) is
  skipped as `file-reference-missing`, with a message naming the repository path looked for (`.` for the
  root) and saying `is a directory`, `has no file in the repository` or `leaves the repository`. It is
  not an `unresolved-import` and so never a finding: unlike an `import`, the file may be created at
  run time or by a build, and the skip keeps it visible in `brief`.

### Python resolution

A module reference is the dotted module of `import a.b`, `import a.b as c`, `from a.b import c`,
`from .a import c` and the literal dynamic imports below. Spaces inside it are ignored.

**Relative** (leading dots): the module is joined onto the directory of the importer, climbed one
level for each dot after the first. A relative import that climbs above the repository root or finds
no file is an `unresolved-import`.

**Absolute** (no leading dot): the module is looked up under each import root of the importing file,
in order, and the first root that holds a file wins.

#### Import roots

The import roots of a file, in this order, with a later duplicate of an earlier root dropped:

1. **Own directory**, when the directory of the importing file holds no `__init__.py`. Python runs a
   script, and pytest in its default import mode runs a test module, with that directory first on
   `sys.path`, so sibling files import each other by bare name. A file in a package directory (one with
   an `__init__.py`) never gets this root: its siblings are reached through the package, or relatively.
2. **Configured roots**, see below.
3. **The repository root.**
4. **`src/`** at the repository root.

#### Configured roots

`collect` reads project configuration once. A configuration directory is the repository root and every
directory below it that holds a `pyproject.toml`, among the directories at or above a Python file. In
each, these files are read, in this order, and give roots in the order written:

| File | Setting | Root |
| --- | --- | --- |
| `pyproject.toml` | `[tool.pytest.ini_options] pythonpath` | each entry |
| `pyproject.toml` | `[tool.pyright] extraPaths`, then `[tool.basedpyright] extraPaths` | each entry |
| `pyproject.toml` | `[tool.setuptools] package-dir`, the entry whose key is `""` | its value |
| `pyproject.toml` | `[tool.setuptools.packages.find] where` | each entry |
| `pyproject.toml` | `[tool.hatch.build.targets.wheel] packages` | the parent directory of each entry (`src/x` gives `src`, `x` gives `.`) |
| `pyproject.toml` | `[tool.poetry] packages`, each table with an `include` | its `from` (`.` without one) |
| `setup.cfg` | `[options] package_dir`, the entry with an empty key (`= src`) | its value |
| `setup.cfg` | `[options.packages.find] where` | each entry |
| `setup.cfg` | `[tool:pytest] pythonpath` | each entry |
| `pytest.ini` | `[pytest] pythonpath` | each entry |
| `pyrightconfig.json` | `extraPaths` | each entry |

A root is relative to the directory of the configuration that names it, `.` being that directory
itself; it is normalised lexically. An entry that is absolute, leaves the repository, or is not a
string is dropped. A list setting is an array of strings in TOML and JSON, and in the INI files a list
separated by commas or whitespace. In `pyproject.toml` a lone string is also a list of one for every
list setting above (`pythonpath`, `extraPaths`, `where`, hatch `packages`), except `[tool.poetry]
packages`, which is an array of tables. In `pyrightconfig.json` a lone string for `extraPaths` gives
nothing, as pyright requires an array there. A `package-dir` entry for a named
package, other tables of `pyproject.toml` and every other file (`tox.ini`, a `Makefile`, an
environment variable such as `PYTHONPATH`) are not read. A file that cannot be read or parsed, or a
setting of the wrong type, is skipped silently like a malformed `Cargo.toml`, and the other files still
count. `pyrightconfig.json` is JSONC.

The roots a configuration directory gives apply to the files at or below it. For a file, the roots of
the nearest configuration directory come first, then those of each directory above it up to the
repository root. So a root-level `pythonpath = ["scripts", "."]` applies to the whole repository, and
a `lib` configured in `services/api/pyproject.toml` means `services/api/lib` for the files below
`services/api` only.

#### Probing

A module `m` with imported names `n` (none for `import m`, and for `from m import *`) resolves under
one root to the first of these files that exists, `<root>/` being omitted for the repository root:

1. for each name, in the order written, and independently: the package `<m>/<n>/__init__.py`,
   then the submodule `<m>/<n>.py`;
2. the package `<m>/__init__.py`, then the module `<m>.py`. With names this is the file the names
   are found in. `from . import x` has the package `__init__.py` as its module.

The package comes before the module file of the same name, as in CPython's finder (`a/b.py` and
`a/b/__init__.py` both present: `import a.b` is `a/b/__init__.py`).

A relative import that none of these answers (`from . import sub`, `from .sub import x`) and whose
directory exists with Python below it but no `__init__.py` names a namespace package, which Python 3
imports: it is ignored, as the absolute form of a namespace directory is, and not an
`unresolved-import`.

The first root with a hit decides, so a name that is a submodule under one root and a plain name
inside another module under an earlier root resolves under the earlier. An import of the importing
file itself is dropped.

#### Misses

An absolute module that no root resolves is decided by its first segment, the top-level name:

1. when some root holds a first-party module or regular package of that name (`<root>/<name>.py`, or
   a directory `<root>/<name>/` that holds an `__init__.py`) the import is an `unresolved-import`, as
   a relative miss is. Exception: the module itself exists as such a directory and the miss is only a
   name imported from it, which is ignored;
1a. else when some root holds a directory `<root>/<name>/` with no `__init__.py` (a namespace
   directory, below which any Python file lies) the import is skipped as `undeclared-package`, with a
   message naming the directory. A namespace directory is first-party only for the paths that exist
   below it (those resolve as usual): in Python an installed regular package of the same name beats
   a namespace portion, so a miss below it is most likely that package, as with any undeclared
   third party. The existing reason is reused so the reference stays visible, and the import is not
   a finding. Exception as in 1: the module itself exists as the directory;
2. else when some repository path matches the name, anywhere, the import is skipped as
   `unreachable-module`. Only a Python module or package matches: a file `<name>.py`, or a
   directory `<name>/` that holds an `__init__.py` or another `.py` file directly. A directory that
   merely has Python files somewhere deeper (a Rust crate `engine/dizione` with a script in
   `engine/dizione/scripts/`) is not a Python package and never matches. Its message names the
   first such path in path order and says that no import
   root of the importing file reaches it. This is how a script reachable only through a `Makefile`
   `PYTHONPATH` is seen. When the top-level name matches nothing (`controllers/` holds only a
   subdirectory), the dotted module is matched as a whole instead: the longest prefix of it, at
   least two segments, that is a path suffix of a module file `<p>.py` or a package
   `<p>/__init__.py` anywhere in the repository, or the whole module when it is a path suffix of
   a directory that holds Python directly (`from c.g.m import X` matches `a/c/g/m.py`). The first
   such path in path order is named, with the matched dotted prefix, and the message names only
   Python paths;
3. else it is a third party or standard library module: not an import, but a package use (see
   "Package uses").

#### Dynamic imports

`importlib.import_module(x)`, `__import__(x)` and `runpy.run_module(x)` resolve like `import x` when
`x` is a plain string literal. The callee is known from the file's own `import` and `from ... import`
statements, at any depth: `from importlib import import_module [as im]`, `import importlib [as il]`,
`import runpy [as r]` and `from runpy import run_module [as rm]` make `import_module(x)`,
`im(x)`, `il.import_module(x)`, `runpy.run_module(x)`, `r.run_module(x)` and `rm(x)` such calls. The
names `importlib`, `runpy` and `__import__` count unbound too. A name the file also binds another way
(a `def` or `class` outside a class body, another import) is not trusted, so a user's own
`def import_module` is no dynamic import, and a call of any other name is not one either.
`runpy.run_module` takes no package, so a relative literal stays dynamic. `runpy.run_path(..)`
(any spelling above) is a path relative to the working directory at run time: it is always skipped
as `dynamic-specifier`, with a message, and never resolved. The literal rules follow:
no prefix but `r` or `u`, no escapes, no f-string, no implicit concatenation. The import has kind
`runtime`, is located at the start of the call and uses no symbol (a module import, see "Symbols").
Its specifier in `unresolved` and `skipped` is the string contents.

A literal that starts with dots is relative to a package. The package is the second argument, given
positionally or as `package=`, and must be a plain string literal, an absolute dotted name. The module
is that name with `dots - 1` trailing segments removed, then the rest of the literal appended, and it
resolves as an absolute import (roots, probing, misses). When the package is missing, not a literal,
or has too few segments, the call stays `dynamic-specifier`, with the string contents as specifier.
Every other argument (a name, a call, an f-string, a concatenation, a bytes or escaped string, a
literal that is not a dotted name) stays `dynamic-specifier` with the source text of the argument as
specifier.

#### File loaders

`importlib.machinery.SourceFileLoader(name, path)` and `importlib.util.spec_from_file_location(name,
path)` (spelled exactly so) load a Python file by path. When `path`, the second argument, is a plain
string literal (as above) that holds no `*`, `?`, `[`, `{`, `%` or `$`, does not start with `/` or `~`,
and names a known source file, either relative to the importing file's directory (tried first) or to
the repository root, the call is an import of that file, kind `runtime`, located at the start of the
call, using no symbol. The path is normalised lexically and may not leave the repository. Every other
path (a name, a call such as `os.path.join(..)`, a glob or format string, an absolute path, a file
that is not known) is skipped as `dynamic-specifier`, with the source text of the argument as
specifier; a literal that finds no file is not `unresolved-import`, because the file may be made at
run time or live outside the repository.

### Rust resolution

A Rust path is a dependency when it starts with `crate`, `self`, `super` or the name of a library
crate in the repository, and the file that holds the item it names is another repository file. The
file is the longest prefix of the path that names a module file; `mod foo;` is containment and is
not an edge. A path that finds no module file falls back to the crate root file.

- **Names in scope.** A path may start with a name the same file brought into scope with `use`
  (`use crate::gitlab;`, `use crate::gitlab as gl;`, `self` in a group) or `mod name;`. It resolves
  through that binding only when the binding stands for a repository module file. A name bound
  twice to different paths in one module is ambiguous and is not followed, and a binding is never
  followed through another binding. A `use` inside a function binds for the whole enclosing module.
- **Scope is per module block.** A binding is visible in the module block that declares it and in
  no other: an inline `mod tests { }` does not inherit the names of the file around it.
- **Glob from the parent.** An inline `mod` that contains `use super::*;` sees every name its
  parent module block binds, including names the parent got by a glob of its own, `self` module
  aliases and renamed (`as`) items. `use super::name;` and `use super::{a, b}` bind `name` to
  what the parent binds. A name the child binds itself wins over the glob. A call site reached
  this way is recorded like any other, so a call in `#[cfg(test)] mod tests` is `test_only`.
  Limits: only a glob of exactly one `super` is followed (`use super::super::*;` is not), and a
  module in a separate file (`mod tests;` with `use super::*;` in `tests.rs`) does not inherit the
  `use` declarations of the parent file, since a file is read on its own.
- **`#[path = ".."]`.** `#[path = "b/impl.rs"] mod a;` declares module `a` at that file. The path
  is relative to the declaring file's directory; inside inline modules it is relative to the
  directory of a mod-rs file (`lib.rs`, `main.rs`, `mod.rs`) extended with the inline module names,
  and for any other file to its directory extended with the file stem and the inline names. Paths
  `crate::a::..`, `use crate::a;` and `mod a;`-relative paths resolve to that file, and the file's
  own `self::` and `super::` paths are relative to module `a`. Modules the file itself declares
  with a plain `mod x;` are found in its directory, but their own `self::` and `super::` paths keep
  the module path their file location suggests. A `#[path]` that names no known repository file
  is not followed, so a path through it falls back to the crate root file. A `#[path]` inside
  `#[cfg_attr(..)]` and a `#[path]` written in a file that a `#[path]` itself placed are not read.
- **Leading `::`.** `use ::a_lib::A;` and `::a_lib::a()` (also inside macro arguments) name the
  extern crate `a_lib`, exactly like `a_lib::A`. The `::` is dropped and the first name is looked up
  only as a crate, never as a module of the file or as `crate::`: `::model::A` is not
  `crate::model::A`, even when the file declares `mod model;`.
- **Crate roots.** The root of a crate is a `lib.rs` or `main.rs` (a file under the nearest directory
  that holds one), and also each target Cargo finds on its own: a `.rs` file directly in `src/bin`,
  directly in a `tests`, `examples` or `benches` directory whose parent holds no `lib.rs` or `main.rs`
  (so `src/tests` is a module of the library), and a `build.rs` beside a `src` directory that holds a
  `lib.rs` or `main.rs`. Such a file is a crate of its own: `crate::` names it, and `mod x;` finds
  `x.rs` or `x/mod.rs` in its directory, not in the library.
- **Edition 2015.** The edition of a crate is `[package] edition` of the nearest `Cargo.toml`;
  `edition.workspace = true` reads `[workspace.package] edition` of the nearest manifest above it
  that has a `[workspace]`, and a package with no edition, or a workspace that sets none, is 2015,
  as Cargo defaults. A manifest without `[package]`, and a file with no manifest, are not 2015.
  In a 2015 crate a `use` path (also in groups and `pub use`) whose first segment is not `crate`,
  `self`, `super` or `::` is read as if `crate::` came first, and a leading `::` (in a `use` or in
  any other path) is `crate::` too. The exception is a first name that is a dependency of the
  manifest (renamed ones included), a library crate of the repository (a binary reaches its own
  package's library through `extern crate`), or `std`, `core`, `alloc`: that is the extern crate,
  as above. The exception yields to a module of the crate root: with `mod a_lib;` in the crate
  root and a dependency `a-lib`, `use a_lib::A;` and `::a_lib::A` in any file of the crate are the
  local module (the crate-root module of that name wins, as rustc's 2015 rules find it), not the
  extern crate.
  Paths that are not `use` paths and have no leading `::` are unchanged: relative to the module
  and through bindings. Re-exports are read the same way. Every other edition reads as above.
- **Renamed dependencies.** `alpha = { path = "../a-lib", package = "a-lib" }` in the `[dependencies]`,
  `[dev-dependencies]`, `[build-dependencies]` or a `[target.<cfg>.*]` table of a `Cargo.toml` makes
  `alpha` the crate `a-lib` for the files that manifest governs (the nearest `Cargo.toml` at or
  above the file, as for package uses) and for no other crate. A name the manifest does not rename
  is the crate of that name. The renamed crate is found by its package name (`-` as `_`), so a
  dependency on a library whose `[lib] name` differs from its package name is not followed, and
  neither is a rename a member inherits (`alpha = { workspace = true }`).
- **`self::` through a binding.** A path that starts `self::name` reads `name` in the file's own
  module, so a name the file bound with `use` resolves like a leading name: `use crate::a as z;
  pub use self::z::A;` and `pub type X = self::z::A;` are followed as `pub use z::A;` is.
- **Crates outside the repository.** A path that starts with `std`, `core`, `alloc` or a dependency
  of the nearest `Cargo.toml` is a package use, not an edge, see "Package uses".
- **Type aliases.** A top-level `type X = path::Y;` naming an item of another repository file is a
  re-export of that item, see "Type aliases" in "Re-exports".
- **Not followed:** `extern crate` renames and `extern crate self`, names that only a glob of a
  non-module brings in (`use crate::*; gitlab::x()`), local names from an inline `mod name { }`, a
  `#[cfg_attr(.., path = "..")]`, re-exports a macro generates, and macro-generated paths. A path in
  a generic argument is followed like any other (`Option<crate::a::A>` is a use of `A`).

### Swift resolution

Files of one Swift module never import each other: the compiler sees the module as a whole. The
dependencies are between modules, so Swift imports resolve to modules that a `Package.swift`
declares, never to files by path.

**Targets.** `collect` reads every known file named exactly `Package.swift` and finds the calls
`.target(`, `.executableTarget(`, `.testTarget(`, `.macro(` and `.plugin(` (the leading `.` written,
in any position of the file). The manifest is parsed with the Swift grammar, so comments and strings
never produce a target. For each call:

- `name:` and `path:` are read from the arguments of the call itself, never from a nested call
  (`dependencies: [.product(name: "X", package: "Y")]` names nothing). Each must be a plain string
  literal: no interpolation, no escape. A target whose `name:` is missing or not such a literal, or
  whose `path:` is present and not such a literal, is skipped, because its directory is unknown;
- a call nested inside another matched call (`dependencies: [.target(name: "Core")]`) is a reference
  to a target and declares none;
- `.plugin(` declares a target only when it has a `capability:` argument; without one it is the
  plugin product of `products:`;
- the directory of the target is `path:` or, without it, `Sources/<name>` (`Tests/<name>` for
  `.testTarget(`), joined onto the directory of the `Package.swift` and normalised lexically. A
  directory that leaves the repository is dropped. `sources:` and `exclude:` are not read, and the
  fallback directories SwiftPM tries (`Source`, `src`, `srcs`) are not consulted;
- the module name is the target name with every character other than ASCII letters, digits and `_`
  replaced by `_` (`app-cli` is `app_cli`), as SwiftPM names it.

A manifest that cannot be read declares no targets, like an unreadable `Cargo.toml`.

**Imports.** `import X`, `@testable import X`, `@_exported import X`, `import X.Y` and
`import struct X.Y` are read from the `import` declarations of the grammar, so an import inside a
comment or a string is not one, and an import inside `#if` is. The module is `X`, the first dotted
segment. When `X` is the module name of no target, the import is not a repository import: Foundation, SwiftUI
and every other package are not repository files. It is a package use (see "Package uses"). Otherwise the target is chosen, then its entry file:

1. Among the targets with that module name, the nearest to the importer. A package that contains
   the importer (its `Package.swift` directory is an ancestor of the importing file) beats one that
   does not; then the longer shared leading directory path between the package directory and the
   importer wins; then the package directory first in path order. So a module name declared by
   several manifests resolves to the nearest one.
2. The entry file of the target is, among the known files:
   `<dir>/<name>.swift` for the target name, else `<dir>/<module>.swift` for the module name when it
   differs, else the first `.swift` file below `<dir>` (at any depth) in path order, ignoring a file
   named `Package.swift`. A target with no such file is ignored: its directory may be generated or
   excluded, and that is not an error.

The import is a resolved import of kind `runtime` at the line where the declaration starts (its
`@testable` or `@_exported` attribute included), and uses no symbol. The exception is an import
qualified with a declaration keyword (`struct`, `class`, `enum`, `protocol`, `func`, `var`, `let`,
`typealias`) and a dotted path `X.Y`: it uses the last segment, so `import struct AppCore.Frame`
uses `Frame`. `import X.Y` without a keyword imports a submodule and uses no symbol. Because an
import always lands on the entry file, a node must own the whole target directory: see "Code
units" for why `init` makes one node per target.

### Go resolution

A Go import names a package, which is a directory: every `.go` file of the directory is part of it,
and the compiler sees them as a whole. An import therefore resolves to the files of the directory
of the package, never to one file, and draws one edge per file like a Swift target does.

**Files.** `.go` files are Go. A file whose name ends in `_test.go` is a test file (test flags, see
"Import kind"), and is never the target of an import.

**Import forms.** Every `import_spec` of the grammar is read: `import "p"`, `import alias "p"`,
`import . "p"`, `import _ "p"`, the grouped `import ( .. )` with any mix of these, and a raw string
(`` `p` ``). The line of an import is the line of its own spec, not of the `import` keyword of a
group. Every import is `runtime`.

**Modules.** `collect` reads every file named exactly `go.mod` in a directory at or above a Go file.
It is read line by line, not with a grammar: the `module` line (its path may be quoted, and `//`
starts a comment), the `require` lines (the single form and the `( .. )` block) and the `replace`
lines (both forms) whose right side is a local directory, `./dir` or `../dir`. The root of a module is
the directory of its `go.mod`. A `go.mod` with no `module` line declares nothing. A leading UTF-8 byte order mark is not part of the file. `go.work` is not
read: every `go.mod` is found anyway.

**Resolution of an import path `P`**, in this order:

1. `C` (cgo) is ignored: no edge and no package use.
2. `./x`, `../x`, `.` and `..` (old GOPATH style) are relative to the directory of the importing
   file. A path that leaves the repository is ignored.
3. Else the repository module with the longest module path `M` such that `P == M` or `P` starts with
   `M + "/"` is chosen, and the target directory is its root joined with the rest of `P`. A
   `replace <module> => ./dir` in any `go.mod` whose `dir` is the root of a module of the repository
   adds `<module>` as another path for that module, so `P` under `<module>` resolves into `dir`. A
   replacement whose directory holds no `go.mod` of the repository is not followed.
4. Any other path is a package use (see "Package uses").

A resolved directory gives a resolution to every non-test `.go` file directly in it (not in
subdirectories), among the known files, so excluded files count as targets. The importing file
itself is dropped. A directory with no such file is an `unresolved-import`, like any other language's
import that points into the repository and finds nothing.

**Symbols.** The local name of an import is its alias, or else the last element of `P`, or the one
before it when the last is a major version (`v2`, `v3`, ..). Every `name.Ident` of the file, a selector
expression (`store.Open()`) or a qualified type (`store.Client`), records `Ident` as a symbol used of
that import, on every file it resolves to. A dot import uses the whole package (`*`), a blank
import (`_`) records no symbol. Shadowing is not tracked: a variable called like an import counts as
the import.

**Not handled.** Build constraints (`//go:build`, `_linux.go` suffixes): every file counts, as if
all constraints held. The `vendor/` directory: files below it are excluded as vendored (see
"Excluded files") and are targets like any excluded file, but the vendoring rules of the go tool are
not followed. `internal/` visibility. The walk does not skip `testdata/` or directories whose name
starts with `_`, as the go tool does: the walk is the same for every language, and such a directory
may hold files of another. A package whose name differs from the last element of its path (a
`go-x` repository that declares `package x`, `gopkg.in/yaml.v3`) uses no symbols unless
it is imported with an alias. `//go:embed` is not read.

### Shell resolution

A Shell file is read with the bash grammar; zsh and dash scripts are read the same way.

**Commands.** `source X` and `. X`: a command whose name is exactly `source` or exactly `.` (so
`./x.sh` and `bash x.sh` are not imports), found anywhere in the file, in functions, conditionals and
loops, but not in comments, strings or here-documents. Only the first argument is the path, later
ones are ignored. A first argument `--` ends the options and is not the path: the next argument is
(`source -- ./b.sh`). The import is located at the line where the command starts, has kind `runtime`
and uses no symbol. The path has a value, or the reference is skipped as `dynamic-specifier`. The
specifier of a skipped or unresolved path is the text of the argument as written, quotes included.

**The value of a path.** A word or string made of parts joined together. A part is

- literal text: a bare word, a single-quoted string or the text of a double-quoted one. Text with a
  backslash is not literal;
- the script file, `$0`, `${0}`, `$BASH_SOURCE`, `${BASH_SOURCE}` and `${BASH_SOURCE[0]}`, only as the
  argument of `dirname` below;
- the script directory: `$(dirname F)` or `` `dirname F` `` with `F` the script file (quoted or not),
  `${0%/*}`, `${BASH_SOURCE%/*}` and `${BASH_SOURCE[0]%/*}`. It is the directory of the importing
  file;
- `$(cd P && pwd)`, also `pwd -P` and `pwd -L`, with `P` a path whose first part is a script
  directory: the directory `P` names;
- `$NAME` or `${NAME}`: the value of the nearest earlier assignment of `NAME` in the same file,
  where earlier is by position and an assignment may sit anywhere (also after `export`, `local`,
  `readonly` and `declare`). Only an assignment whose value is a path starting with a script
  directory (the forms above, optionally followed by literal text such as `/..`) has a value; when
  the nearest earlier assignment is any other, or there is none, the path is dynamic. An older
  assignment is never used instead of the nearest. `ROOT="$(cd "$(dirname "$0")/.." && pwd)"`
  followed by `. "$ROOT/device/lib/x.sh"` is the standard case.

Any other part (`$HOME`, `$f`, `${x:-y}`, a command substitution that is none of the above, an
arithmetic expansion, a `dirname` of anything but the script file) makes the path dynamic. A path
that starts with a script directory is anchored: the importing file's directory with the rest of the
text appended, `.` and `..` segments resolved lexically; a path that leaves the repository is
ignored. A path that is all literal text is a literal path.

**Resolution.** An anchored path is probed once, against the known files. A literal path that starts
with `/` or `~` names something outside the repository and is ignored. Any other literal path is
tried against the directory of the importing file and then against the repository root; the first
base where it finds a file wins. A path that finds no known file is an `unresolved-import`, except
when it names an existing asset (a tracked `.env`, a config file), which is ignored.

**Globs.** A path with `*` or `?` in its literal text is a pattern: matched against every known file
(any language), `*` and `?` staying inside one `/` segment, and every match, in path order, is an
import, except the importing file itself. A pattern that matches nothing is an `unresolved-import`.
A path that holds `[`, `{`, or a segment `**` is dynamic. Quoting is not looked at: a shell never
expands a quoted `*`, but `source "$ROOT/lib/*.sh"` is written to load those files, and that is the
dependency worth seeing.

### Svelte and HTML

Two more source languages carry TypeScript or JavaScript inside markup. Their scripts are resolved,
typed (`kind`, `test_only`), recorded (`symbols`) and skipped exactly like the imports of a
TypeScript or JavaScript file: aliases, workspace packages, package `imports`, assets, probing and
the declared-package check all apply, governed by the config and `package.json` files above the
Svelte or HTML file. Everything outside the script elements is ignored: markup, text, `<style>`, and
text that merely looks like an import, except the `{ .. }` expressions of a Svelte file, below.

**Svelte** (`.svelte`, always source). Every `<script ...>` element is read, whatever its
attributes, so the instance script, `context="module"` and the Svelte 5 `module` attribute all
count. Its text, the characters between the end of the start tag and the end tag, is parsed as
TypeScript when the `lang` attribute is `ts` or `typescript` (ASCII case-insensitive) and as
JavaScript otherwise. Lines are lines of the `.svelte` file, not of the script: a statement on the
third line of the file is reported at line 3. A `src` attribute on a Svelte script is not an import.

A Svelte file's markup is also read for the `{ .. }` expressions that call `import(`: a block such
as `{#await import('./Heavy.svelte')}`, a tag `{@const m = import('./x')}` and an attribute such as
`on:click={() => import('./y.js')}`. The braces are matched with string and template literals
skipped, in text and in attribute values, outside `<script>`, `<style>` and comments. The text of
such an expression, without the block keyword (`#await`, `:then`, `@const`) and, for `#await`, without
what follows `then`, is parsed as JavaScript and its `import(..)` calls are imports like those of a
script, at the line they are written on (a computed argument is `dynamic-specifier`). An expression
without `import(` is not read, and a syntax error in one is not a syntax error of the file.

**HTML** (`.html`, `.htm`). A file is source when its markup holds a `<script` element, a start tag
whose name is `script` (ASCII case-insensitive) outside comments, whatever its `type`, `src` or
content. A file without one is an asset. A file that cannot be read as UTF-8 is an asset too, so the
check cannot fail a scan. These are read, in source order, each at the line where its start tag
begins:

- A script with no `src` whose `type` is absent, empty, `module`, `text/javascript` or
  `application/javascript` (ASCII case-insensitive): its text is parsed as JavaScript, lines being
  lines of the HTML file. Other types (`importmap`, `application/json`, templates) hold no
  imports and are ignored.
- A script with a `src` and one of those types: an import of that path, see below.
- `<link rel="modulepreload" href="...">`, `rel` being a whitespace separated list of tokens
  (ASCII case-insensitive): an import of the `href`.
- `<link rel="..." href="...">` whose `rel` list holds `stylesheet`, `preload`, `prefetch`, `icon`,
  `apple-touch-icon` or `manifest` (and no `modulepreload`): an asset reference to the `href`. It is
  of kind `asset` and uses no symbol, whatever file it finds, so a dependency on the node that owns
  that file as for an asset import (see "Asset files"). Other `<link>` elements (`canonical`,
  `alternate`, ..) are not read.

An import of a path (`src`, `href`) is of kind `runtime` (`asset` for a resource link) and uses no
symbol: it loads the whole file.
Its value is trimmed and resolved as a document-relative URL: `main.js` means `./main.js`, `../x.js`
and `./x.js` are relative to the directory of the HTML file, and a query or fragment is dropped as
for any specifier. The file is probed like every relative path (see "Probing"), and a path that
finds nothing is an `unresolved-import`, or `unresolved-root-path` when root-absolute, for a
resource link as for a script. A remote `href` and an empty one are ignored. A relative `href` of a
resource link that finds no file is ignored too when the path, taken from the Vite root, names a file
below `<root>/public/` (`./icons/a.svg` in `<root>/index.html` for `<root>/public/icons/a.svg`),
where Vite serves it from, as a root-absolute one is.

**Vite root.** A root-absolute specifier is one that starts with a single `/`. In an HTML file, in a
`src` or `href` and in an `import`, `export ... from`, `import()` or `require()` of its inline
scripts, it names a path below the Vite project root. The root of an HTML file is the first of

1. **The Vite config.** The nearest ancestor directory of the HTML file, the file's own directory
   first, that holds a Vite config: a file named `vite.config.js`, `.mjs`, `.ts`, `.cjs`, `.mts` or
   `.cts` (when a directory holds several, the first in that order, which is Vite's own). The root is
   that directory, adjusted by the `root` option of the config when the option can be read, see
   below. A Vite config sits above a nearer `package.json`: `ui/vite.config.ts` makes `ui` the root
   of `ui/index.html` whatever `package.json` files lie around;
2. **The nearest `package.json`.** The nearest ancestor directory, the file's own directory first,
   that holds a `package.json`;
3. **The repository root.**

So `/src/forest-paint.ts` in `dev/index.html` is `<root>/src/forest-paint.ts`.

The `root` option is read from the config with the TypeScript or JavaScript grammar (by extension),
never by running it. The config object is the operand of `export default`, of `module.exports =`, or
the top level `const` an identifier there names, looking through parentheses, `as` and `satisfies`; a
call such as `defineConfig(..)` stands for its first argument that is an object or a function, and a
function stands for the object it returns (an arrow function's expression body, or the first `return`
of its block). Only a `root` key directly in that object counts (`test.root` and the like do not).
Its value is read when it is one of

- a plain string literal, a path relative to the config directory (`'ui'`, `'./ui'`, `'.'`);
- `__dirname` or `import.meta.dirname`, or `path.dirname(fileURLToPath(import.meta.url))` or
  `path.dirname(__filename)`: the config directory;
- `process.cwd()`: the config directory, which is where Vite runs from;
- `path.resolve(D, 'a', 'b')` or `path.join(D, 'a', 'b')` (the callee may be written with or
  without `path.`), where `D` is any of the directory forms of this list or a plain string literal
  and every other argument is a plain string literal: the directory joined with the literals, `..`
  resolved lexically. A literal first argument is relative to the config directory, so
  `path.resolve('engine/wasm/pkg')` with one argument is `engine/wasm/pkg` below it, as Vite's
  working directory is that of the config; an absolute literal is not recognised;
- `fileURLToPath(new URL('<literal>', import.meta.url))`, also written `new URL(..).pathname`: the
  literal joined onto the config directory.

Any other value (a variable, an absolute path, a path that leaves the repository,
an expression driftwall does not recognise) means the config directory, as does a config that
cannot be read or has no `root`. The extraction functions that are given no file system (`extract`)
know no Vite configs, so they use rules 2 and 3.

A root-absolute specifier is probed like a relative path against the root. A file that Vite would
serve from `<root>/public/` (`/logo.svg` for `<root>/public/logo.svg`) is ignored. A root-absolute
specifier that still finds nothing is never dropped: it is skipped with reason
`unresolved-root-path` (see "Skipped references"), whose message names the root that was used, so
a wrong root is visible. Root-absolute specifiers are not special in TypeScript, JavaScript or
Svelte files.

A remote URL is ignored: a specifier that starts with `//` or with a scheme (`https:`, `http:`,
`data:`, `blob:`, ..: a letter, then letters, digits, `+`, `-` or `.`, then `:`). In an HTML file
this holds for `src`, `href` and for the specifiers of inline scripts, which are not skipped as
undeclared packages either.

#### The markup scanner

Svelte and HTML are read by a small scanner, not a parser. It walks the text for `<` and handles:

- comments `<!-- ... -->` (to the first `-->`, or the end of the file when unterminated): nothing
  inside is read, so a commented-out script is ignored. `<!doctype ...>` and `<? ... ?>` are skipped
  to their `>`, end tags are skipped, and a `<` not followed by a letter, `/`, `!` or `?` is text;
- start tags, with attributes in any order and any case of the name: a name, optionally `=` and a
  value written in double quotes, single quotes or unquoted (up to whitespace or `>`). A quoted
  value may span lines and contain `>`. A repeated attribute counts once, the first. In Svelte
  a value may also be a `{ ... }` expression, read to its matching brace with quoted strings inside
  skipped, so `on:click={() => run()}` ends where it should. A tag with no closing `>` ends the scan;
- the raw text elements `<script>` and `<style>`: the content runs to the first `</script` or
  `</style` (ASCII case-insensitive) followed by whitespace, `/` or `>`, or to the end of the file.
  So a string holding `</script>` ends the script as it does in a browser, and a `<script` inside a
  `<style>` is not an element;
- a start tag written `<script ... />` has no content and consumes no text after it, in HTML as in
  Svelte. HTML itself does not treat `/>` on a script as self-closing; driftwall does, because it
  is how such tags are written and the alternative would swallow the rest of the file;
- CRLF and LF line endings: a line is counted at each `\n`, so `\r\n` files report the same lines
  as `\n` files.

It does not handle character references (`&amp;` in a `src` is read as written), `<template>`
content as separate from the document, CDATA sections, `<textarea>` or `<title>` raw text, Svelte
`{...}` expressions in text (`{@html '<script>..</script>'}` is read as a script), conditional
comments, or an unquoted attribute value that contains `>`. A script inside any element, such as
`<svelte:head>`, is found like one at the top level.

### Re-exports

An import of a name through a module that only re-exports it is attributed to the file that
defines the name, so a file inside a directory can be its own node while callers write the
directory's path (`use crate::ui::Tone;` with `pub use tone::Tone;` in `ui/mod.rs` is a dependency
on `ui/tone.rs`). This is a second step after resolution: an import is first resolved as in the
language's section, then each name it uses is followed.

- **What is followed.** A resolved import that uses named symbols (`Client`, `default`) of a target
  file that re-exports one of them from another repository file. The symbol is replaced by the
  file that defines it, under the name it has there, and the same site is recorded once per
  defining file: `use crate::ui::{Tone, Theme}` with both re-exported from different files is two
  imports at one line, each with its own symbols. A name the module defines itself, and a name no
  re-export explains, stays on the module file.
- **Never followed (nothing is invented).** A site that uses no symbol (a module binding: `use
  crate::ui;`, `import ui`, `from pkg import submodule`, a side-effect import) and a site that uses
  `*` (a glob, `import * as ui`, `export *` as an import) stay on the module file, except a Rust glob
  of a module that re-exports other files, see "Rust" below. So does a
  re-export statement itself: the re-exporting module keeps its own edge to the file it names
  (`pub use tone::Tone;` is `ui/mod.rs` to `ui/tone.rs`), also when that file re-exports the name
  again. An import kind (`type-only`, `test_only`, `runtime`), the line and the other symbols of
  the site are unchanged.
- **Chains.** A re-export of a re-export is followed to the end. A walk that meets a name it
  already passed (a cycle) follows nothing: the site stays on the module it named.
- **Defined locally wins.** A module that defines a name (a top-level item in Rust, a declaration
  or `export` in TypeScript, a top-level `def`, `class` or assignment in Python; in Rust a `pub mod`
  is a defined name too, inline or a file) and also
  re-exports it keeps the name: the site stays on that module.
- **Globs.** `pub use x::*;` (Rust), `export * from './x'` (TypeScript and JavaScript) and `from .x
  import *` (Python) re-export every name `x` exports. A name is followed through globs only when
  exactly one glob source of the module can export it. A source can export a name when the file it
  names defines it, re-exports it by name or can export it through globs of its own (a cheap
  check by names, the same tables the walk uses; a macro-generated name is not known). When none
  or several glob sources can, the site stays on the module. A glob never carries `default`.
  A Rust glob import (`use crate::c::*;`) is the exception, see "Rust" below.
- **Rust.** The re-exports of a file are its top-level `pub use`, `pub(crate) use`, `pub(super) use`
  and `pub(in ..) use` declarations: `pub use x::Y;`, `pub use x::{Y, Z};`, `pub use x::Y as W;` (a
  caller of `W` is attributed to the file defining `Y`, under the name `Y`). A private `use` is not
  a re-export.
  - **Modules.** A path that resolves to a module file as a whole (`pub use crate::a;`, `pub use
    crate::a as inner;`) re-exports a module. A path through it (`crate::c::a::f()`, `use
    crate::c::inner::A;`) continues inside that module: the import is attributed to the module's
    file, using the module as a whole (`*`), because the item used inside it is not recorded. A
    facade stops the walk as for any re-export. A module name that only a private `use` binds is
    not a re-export.
  - **Globs.** A glob import of a module that re-exports other repository files (`use crate::c::*;`
    with `pub use crate::a::A;` in `c`) is attributed to those files, each used as a whole (`*`):
    which of the re-exported names the importer uses is not recorded, so every file the module
    re-exports from counts, each followed to its definer. The module keeps the glob too when it
    defines items of its own (a `fn`, `struct`, `enum`, `type`, `const`, ..). A module that
    re-exports nothing, a facade, and a glob in another language stay on the module.
  - **Inline modules.** `pub mod r { pub use crate::a::A; }` in `c`, where the body holds nothing
    but `pub use` declarations (comments and attributes aside), is read as a re-export: a path
    through it (`use crate::c::r::A;`) is attributed to the files it re-exports from, used as a
    whole. An inline module that defines anything of its own, or is private, is not read.
- **TypeScript and JavaScript.** The re-exports of a file are its `export { X } from './x'`,
  `export { X as Y } from './x'`, `export { default } from`, `export { default as Y } from`,
  `export type { X } from`, `export { type X } from` and `export * from './x'`. `export * as ns from`
  and `export * as ns from './x'`, an `import { X } from './a'; export { X }` (also `export { X as
  Y }`, `import { X as Z } from './a'; export { Z }`, and `import D from './a'; export default D`)
  and `import * as ns from './a'; export { ns }` are re-exports too, forwarded like
  `export { X } from './a'`: the importing statement keeps its own edge to `./a`, and a `%% facade`
  stops the walk at the barrel exactly as for `export .. from`. A namespace (`export * as ns from`,
  or an `import * as ns` that is exported) is the whole module: a caller's `import { ns } from
  './barrel'` is attributed to `./a` and uses `*`, no name. Only a top-level import of a repository
  file is forwarded; a name imported from a package, or declared in the file, stays defined there.
  The names a file defines, for the glob check above, are its exported declarations (also `export
  declare ..`), the names an exported `const`, `let` or `var` binds, destructuring patterns included
  (`export const { a, b: c } = o` defines `a` and `c`), and the names of its export lists;
  `export default function d` defines `default`, not `d`.
  Not read, and so documented limits: `export const B = A` (a new binding, not a re-export),
  `export type U = typeof A`, a re-export inside a function or a `declare module` block, and
  `module.exports = require('./a')`. The specifier resolves as any other, so aliases and `index`
  files work.
- **Python.** The re-exports of an `__init__.py` are its `from .x import Y`, `from .x import Y as
  W` and `from .x import *` statements (relative or absolute). Only `__init__.py` is read: another
  module that imports a name is not a facade. When a star source defines `__all__` as a list or
  tuple of string literals, that list is the names it can export through a glob, together with the
  literals added by `__all__ += [..]` (or a tuple), `__all__.extend([..])` and `__all__.append("x")`
  (an addition that is not a literal makes the names unknown: no name is followed through a glob of
  that file, and the import stays on the facade); otherwise they are
  its public names (no leading underscore). A name that two `from .x import n` statements re-export
  from different files (a `try`/`except ImportError` fallback) is ambiguous and, as a name bound
  twice in Rust, is followed to neither: the site stays on the `__init__.py`. A name that is a submodule is a module binding, not
  an item: `from app.a import impl` in `app/c/__init__.py`, with `app/a/impl.py`, re-exports a
  module, and `from app.c import impl` is attributed to `app/a/impl.py`, using the module as a
  whole, like the Rust module re-export above.
- **Type aliases.** An alias whose body is exactly a reference to a type another repository file
  defines is a re-export of that type, read into the same table and followed exactly like one:
  chains (alias of alias, alias of a `pub use`), `%% facade` (callers of a facade file depend on it),
  the recorded symbol (the name at the definition, so `%% exports` judges it there) and the
  interface budget all treat it as a re-export. Otherwise an alias would be a definition of its own
  and `pub type Review = crate::store::Review;` would hide the dependency on `store` from every
  caller. The alias statement keeps its own edge to the file it names, as a re-export statement
  does. A body that is anything else defines a new type and the alias stays defined in its file.
  - Rust: a top-level `type X = P;` of any visibility, none included (`pub(crate)`, `pub(super)`,
    private), with generic parameters (`type X<T> = P<T>;`), where the path `P`, generic arguments
    dropped, names an item of another repository file: a written path (`crate::store::Review`), a
    path through a module the file imported (`store::Review` after `use crate::store;`) or a bare
    name the file imported (`Review` after `use crate::store::Review;`). The generic arguments stay
    ordinary references at their own sites. An alias to `std`, a third-party crate, an item of the
    same file, a reference, tuple, slice, function or trait object type, and an alias inside an
    inline `mod` or a function are not re-exports. A type alias inside `impl` or a trait (associated
    type) is not top-level and is not read.
  - TypeScript and JavaScript: a top-level `type X = Y;` or `export type X = Y;`, generic
    parameters allowed (`type X<T> = Y<T>`), whose body is a type reference to a name an `import`
    or `import type` of the same file binds from another repository file (renames follow, a default
    import is `default`), or `import('./y').Y`. A union, intersection, object, array, mapped,
    conditional, `keyof` or indexed type defines a new type and is not followed, nor is a reference to
    a namespace import (`ns.Y`), a local type or a package. `type X = Y; export { X };` is the same
    alias. An `import('./y').Y<T>` with type arguments is not read: the grammar does not parse it
    as a type.
  - Not followed: Swift `typealias` (Swift imports name modules, never symbols or files, see "Swift
    resolution", so there is no table to follow into), and Python (an alias is a plain assignment
    `X = Y`, which the Python table, limited to the `from .x import Y` statements of `__init__.py`,
    treats as a definition).
- **Facades.** Following to the definition is the default. A node that deliberately presents
  other nodes' items as its own (an anti-corruption layer, a wire module) is declared with
  `%% facade <node>[, <node>]`, one or more nodes per line and any number of lines. When an
  importer that is not in a facade node imports a name through a re-export in a file that node
  owns, the site is attributed to that file, and the walk does not go past it: with `%% facade
  ui-lib`, `import { Comment } from '../lib/wire'` is a dependency on `ui-lib` even though
  `wire.ts` re-exports it from `types`. The walk still follows chains up to the facade file, so a
  barrel in front of the facade is followed. The facade's own re-export statements keep their
  edges to the definitions (`ui-lib --> types`), and inside the facade node nothing changes: its
  own files follow re-exports as above. `exports` and `private-symbol` for a name reached through a
  facade are judged at the facade node, since that is where the site now is. A facade node
  whose files re-export nothing is the warning `stale-facade` at its directive's line
  ("`%% facade ui-lib` on line 9 names a node whose files re-export nothing"), so a stale
  declaration is not left behind. A facade node with no `%% exports` line is the warning
  `facade-without-exports`: nothing then limits the names a caller may use, so every name the
  facade re-exports is public. It has one finding per facade node, with no source location (the
  line is in the message): "`%% facade ui-lib` on line 9 of architecture.mmd makes `ui-lib` a
  facade, but no `%% exports ui-lib` line states its surface, so every name it re-exports is
  public", hint "list the names other nodes may use with `%% exports <node>: ...`, or ask the user
  to approve dropping the facade". It never groups in the text output (see "Grouped findings"),
  and `--strict` fails on it. A node that is not declared is a contract error with the line.
  A node listed twice is also an error. `render` writes the directive back as one line, nodes
  sorted. `brief` shows `  facade: ui-lib` in its `rules:` block and the JSON `rules` has
  `facades`, a sorted list of node ids, absent when empty. `diff` reports the `%% facade`
  line like every rule directive.
- **Symbols and surfaces.** The recorded symbol of a followed name is its name at the definition,
  and the edge, the `exports` check (`private-symbol`) and `brief` all see the defining file's node
  and that name. The public surface is judged at the definition, not at the re-exporting module: with
  `%% map tokens: src/ui/tone.rs` and `%% exports tokens: Tone`, `use crate::ui::Tone` is allowed and
  `use crate::ui::Other` (defined in `ui/other.rs`, another node) is judged against that node. The
  facade module's own node needs no `exports` line for what it only forwards. An import that stays
  on the module file is judged against the module's node as before.
- **Not read.** Re-exports and aliases inside inline `mod` blocks or functions, and dynamic ones (`__getattr__`,
  `globals()`). A conditional one (`#[cfg(..)]`, `if TYPE_CHECKING:`) is read like any other.

### Import location

An import's line is the line where its statement starts, not the line of the specifier string: the
`import` or `export` keyword of a TypeScript or JavaScript statement, the first token of a
`require(..)` or `import(..)` call expression, the `import` or `from` keyword of a Python statement,
and the `use` declaration of Rust (its `pub` when it has one, never the attributes above it). A
statement that spans several lines is one location, its first line. A Rust qualified path written
in code (`crate::gitlab::fetch(..)`, or a path inside a macro argument) is not a statement and keeps
the line of the path itself. A skipped Python `importlib.import_module(..)` call is located at the
call start, and a Rust embed at the start of its macro invocation. In a Svelte or HTML file every
line is a line of that file, not of the script, and a `src` or `href` is located at the start of its
tag (see "Svelte and HTML").

### Import kind

Every resolved import carries a `kind` (`Runtime`, `TypeOnly`, `Embed` or `Asset`, serialized as the
kebab-case strings `runtime`, `type-only`, `embed`, `asset`) and a `test_only` flag. Neither changes which
edges exist: the linter treats every kind and test import like any other. They are recorded so that
callers can decide what a type-only or test import is worth.

`type-only`:

- TypeScript and JavaScript: `import type ...`, `export type ... from`, an import or re-export where
  every specifier is written `type X` (`import { type A, type B } from`), every import in a
  declaration file (`.d.ts`, `.d.mts`, `.d.cts`), every JSDoc `import('x')` type (see "JSDoc type
  imports"), and every `import("x")` written in a TypeScript type (see "Symbols and public
  surfaces"). `import { type A, B }` is `runtime`, as is a
  default or namespace import beside type specifiers, `import {} from`, and `require(..)` or
  `import(..)`.
- Python: an import anywhere inside the body of `if TYPE_CHECKING:` or `if typing.TYPE_CHECKING:`
  (any nesting depth below it). Its `else` and `elif` branches and any other condition are `runtime`.

`test_only`:

- Rust: an import written inside an item or module annotated `#[cfg(test)]`, at any nesting depth
  (`#[cfg(test)] mod tests { fn f() { use crate::a::B; } }`), including a `use` that is itself
  annotated, and inside a module whose body starts with the inner attribute `#![cfg(test)]`. Only
  the exact predicate `test` counts: `cfg(any(test, ..))`, `cfg(all(test, ..))` and `cfg(not(test))`
  do not. An item annotated with a test attribute is test code too, without `#[cfg(test)]`: any
  attribute whose path ends in `test` (`#[test]`, `#[tokio::test]`, `#[tokio::test(flavor = ..)]`,
  `#[async_std::test]`), for the item it annotates and everything inside it. An import in a file under a `tests/` directory or named `tests.rs`, `*_test.rs` or `*_tests.rs` is
  `test_only` whatever it is written in. So is an import in a file that a `#[cfg(test)]` module
  declaration pulls in: `#[cfg(test)] mod tests;`, `#[cfg(test)] mod fixtures;`, any name, in any
  file and at any depth (also inside an inline module, and a declaration annotated through its
  module, `#[cfg(test)] mod a { mod b; }`). The file is found through the module-path model, the
  same one that resolves `use crate::..` paths: relative to the declaring file and its inline
  modules, `<name>.rs` or `<name>/mod.rs`. A declaration that finds no known file, and one whose
  attribute is not exactly `cfg(test)` (see above), pulls in nothing. The modules a test file
  declares, with or without an attribute (`mod support;` in `tests.rs`), are test code in turn, to
  any depth. A `#[path = ".."]` declaration is followed, see "Rust resolution". The declaring file is not made test code.
- TypeScript, JavaScript, Svelte and HTML: files named `*.test.*` or `*.spec.*` (a middle name segment
  equal to `test` or `spec`, so `a.test.ts`, `a.spec.tsx`, `a.test.svelte`), or under a `__tests__`,
  `test` or `tests` directory at any depth.
- Python: files named `test_*.py`, `*_test.py` or `conftest.py`, or under a `tests` or `test`
  directory at any depth.
- Swift: files under a directory named `Tests`, `Test`, `tests` or `test` at any depth.
- Go: files whose name ends in `_test.go`.
- Shell: files whose name up to the first `.` starts with `test_` or ends with `_test`, or under a
  `tests` or `test` directory at any depth.

`brief` and `neighbors` show the kinds. An edge whose sites are all `type-only`, `embed` or `asset`, or
all `test_only`, is annotated after its import count, `a --> b (3 imports) (type-only)`, one
annotation per such property (order `type-only`, `embed`, `asset`, `test-only`, `alias-to-build-output`, `package-to-build-output`,
`ignored-path`). When a property
holds for some sites only, the count is followed by one count per property that occurs, in the same
order: `a --> b (12 imports, 3 type-only, 2 test-only)`. An edge whose sites are all plain runtime
imports shows only `(N imports)`. One import is one site per distinct target: a line that imports two
files counts twice, as `lint` makes one finding per target. In JSON every site carries `kind` and `test_only`.
A site that is an alias to a build output (see "Vite aliases"), a linked package with no entry
file (see "Workspace packages") or a relative import into a git-ignored path (below) also carries `via`,
`alias-to-build-output`, `package-to-build-output` or `ignored-path`, and `brief` and `neighbors` count
each as its own property.

**Imports into a git-ignored path.** Codegen output (protobuf, GraphQL, Prisma) is written into a
directory `.gitignore` lists, and ignored files are never walked, so a relative import of one finds no
file whether or not the build ran. When the target path of such a relative import (TypeScript,
JavaScript, Svelte and HTML scripts, Python relative imports) is ignored by the repository's
`.gitignore` files, `lint` does not report `unresolved-import`: the reference is skipped as
`ignored-target` (message: the import, the path, "which git ignores (a build output)"), and when a
declared node other than the importer's owns the path (judged like any file, by the nearest `.arch`
or a `%% map` glob) it is a dependency on that node: kind `runtime`, test code only when the importer
is, no symbol, `via: "ignored-path"`. The target path is the import resolved against the importing
file without probing, or with one of the extensions `ts`, `tsx`, `js`, `jsx`, `mjs`, `cjs`, `mts`,
`cts`, `d.ts`, `svelte`, `py`, `pyi` added; it counts when it, as a file or a directory, or a
directory above it, is ignored. Only the `.gitignore` files of the repository count, as in the walk
(not the global git config, not `.git/info/exclude`), nearest first, with `!` negation, and nothing
below an ignored directory is taken back. The verdict never asks the disk, so a built output and a
missing one give the same result. `.driftwallignore` does not make a target `ignored-target`: a file
it hides is the project's own source (see "Ownership"), and a typo that git does not ignore stays an
`unresolved-import`. Go and shell are not covered.

Duplicates merge on (location, target) only when their kind and `test_only` agree. Imports that
reach the same file from the same location with different kinds (`import type { A } from './a';
import { b } from './a';` on one line) stay two entries, so a type-only use is never recorded as
runtime or the other way round. Entries are sorted by location, target, symbols, kind, `test_only`.

`asset`: a TypeScript or JavaScript import that resolves to an existing non-source repository file
(`./data.json`, `./style.css`, `../x.svg`, see "Asset files"), and a `new URL('<file>', import.meta.url)` of such a file (see "File references"). It uses no symbol, so it is never
`private-symbol`, it is a dependency on the node that owns the asset, and it is `asset` even inside a
declaration file. As for every import, an asset owned by nobody or by the importer's own node is no
edge.

`embed` by query: a bundler query makes an import of a source file a load of its text or URL, not of
its code. A TypeScript, JavaScript, Svelte or HTML import (also a root-absolute one, see "Svelte and
HTML") whose specifier has a query with a parameter named `raw`, `url` or `inline` (`./a.ts?raw`,
`./a.ts?url&v=2`, `./a.ts?inline`; the parameter name is what precedes any `=`) and that resolves to a
source file is `embed`: a resolved import that uses no symbol, so it is never `private-symbol`, and
still a dependency on that file's node. Any other query, `?worker` and `?sharedworker` included,
leaves the import `runtime`, and so does any query that holds `worker` or `sharedworker` beside
`inline` (`?worker&inline` is a worker). An import of an asset with such a query stays `asset`, and
one that resolves to nothing is as unresolved as without the query.

### Embeds

A Rust `include_str!("..")`, `include_bytes!("..")` or `include!("..")` (also written `std::..`) with
a plain string literal (a raw string `r"..."` or `r#".."#` too) embeds a file. The path is relative to the directory of the file that holds
the macro. When it is a known repository source file, the embed is a resolved import of kind
`embed` that uses no symbol: an embed is not a use of named items, so it is never `private-symbol`,
and surfaces do not restrict embeds. It still counts as a dependency on that file's node, like any
import. The same holds for an asset a tag covers (`.html`, `.css`, `.png`, a font, see "Asset
files"): the embed is a resolved import of kind `embed` and a dependency on the asset's owner, as a
TypeScript `?raw` import is (and as a TypeScript import of the file is an `asset`). An asset's owner
that the contract does not declare is an `undeclared-owner` skipped reference, as for a TypeScript
import. Only a target that is neither a known source file nor an owned asset stays a skipped
reference with reason `embed-non-source`: a missing file, a path that leaves the repository, and a
repository file no `.arch` tag covers (`architecture.mmd` at a root with no tag), which therefore
never creates an owner, an edge or an `undeclared-owner` record, in a fresh `init` or anywhere.

An argument that is not one string literal (`include_str!(concat!(env!("OUT_DIR"), "/x"))`, a
macro call) is skipped as `dynamic-specifier`, with a message, located at the macro: the file it
names is computed at compile time, so the reference stays visible as a blind spot.

### Package uses

An import of code outside the repository is a package use. It is never an edge, and it is what the
package rules of the contract check (see "Package rules"). Each file records its package uses next
to its resolved imports: `FileImports::packages`, sorted and free of duplicates.

A package use has

- `name`: the package, as the language writes it (below);
- `kind`: `third-party` (code the repository depends on but does not contain) or `stdlib` (what
  the language or platform ships);
- `at`: the file and the line the statement starts on, like any import (see "Import location");
- `test_only`: whether the statement is written in test code (see "Import kind").

Uses of one package on one line merge, so `use serde::{A, B};` is one use. The same package on two
lines is two uses: the count of a package is its number of uses. In JSON a use is flat: `file`,
`line`, `name`, `kind`, `test_only`.

**TypeScript, JavaScript, Svelte and HTML** (every specifier that reaches the package check, step 6
of "TypeScript and JavaScript resolution"). A Node builtin is `stdlib` and is named
`node:<module>` whether it is written `fs`, `node:fs` or `fs/promises`: the first segment after an
optional `node:`, so the subpath is dropped (`node:fs`, `node:child_process`). Any other package is
`third-party`, named as `package_name` names it: `lit`, `@lit/reactive-element`; `three/examples/jsm/x`
is `three`. This holds whether `package.json` declares the dependency or not: an undeclared one is
the skipped reference `undeclared-package` and also a package use, because both are true (the skip
says a dependency is missing, the use says what the import is). Not packages, so no use: relative
specifiers, specifiers a `paths` pattern matches, Vite aliases, workspace packages, package
`imports` keys (`#x`), virtual modules, remote URLs and any specifier that is not a name (a URL
scheme, a leading `/`). `import type` and a JSDoc `import('x')` are uses like any other: the kind of
the import is not part of a package use.

**Python.** An absolute module that no import root resolves and whose top-level name matches no
first-party module or package (the final miss of "Misses"). The name is the top-level module:
`import yaml.constructor` is `yaml`, `import os.path` is `os`. That is the import name, not the
distribution name (`PIL`, not `Pillow`). The kind is `stdlib` when the name is in the embedded
`sys.stdlib_module_names` of **Python 3.13** (290 names, private modules such as `_thread`
included), else `third-party`. A module removed before 3.13 (`distutils`, `imp`, `asyncore`) is
therefore `third-party`; the list is pinned so that output never depends on the interpreter that
happens to run driftwall. A namespace-directory miss (step 1a of "Misses") is a `third-party` use
as well as its skipped reference. `from __future__ import x` is a compiler directive, read by no
query, so no use. An `unresolved-import` (a first-party miss) and an
`unreachable-module` are not packages: the top-level name is first-party.

**Rust.** The first segment of a path, in a `use`, an expression, a type or a macro argument, that
names a crate the nearest `Cargo.toml` above the file lists in `[dependencies]`,
`[dev-dependencies]`, `[build-dependencies]` or a `[target.*]` table of those (the key, so a renamed
dependency is its rename, with `-` written `_` as code imports it), and that is not a library crate
of the repository, which resolves to a file. `std`, `core` and `alloc` are `stdlib`; every crate a
manifest lists is `third-party`. A name no manifest lists (a local variable, a type, an
`extern crate` rename) is no use: a rename misses a use rather than inventing one. The name is the
crate as imported, with underscores: `serde_json`.

**Swift.** `import X`, where `X` is the first segment and is the module of no target a
`Package.swift` declares. `X` is `stdlib` when it is on this closed list of Apple system frameworks
the Swift runtime, the test modules and the manifest modules (`PackageDescription`),
`third-party` otherwise:

```
  AVFAudio AVFoundation AVKit Accelerate Accessibility ActivityKit AppIntents AppKit
  ApplicationServices AudioToolbox AudioUnit AuthenticationServices BackgroundTasks CFNetwork
  CallKit Carbon Charts Cocoa Combine CompilerPluginSupport Contacts CoreAudio CoreAudioKit
  CoreBluetooth CoreData CoreFoundation CoreGraphics CoreHaptics CoreImage CoreLocation CoreMIDI
  CoreML CoreMedia CoreMotion CoreServices CoreSpotlight CoreText CoreTransferable CoreVideo
  CryptoKit Darwin DeviceCheck Dispatch Distributed EventKit ExternalAccessory Foundation
  FoundationEssentials FoundationNetworking FoundationXML GLKit GameController GameKit GameplayKit
  Glibc GroupActivities HealthKit IOKit IOSurface ImageIO Intents LinkPresentation
  LocalAuthentication MapKit MediaPlayer MessageUI Messages Metal MetalKit MetalPerformanceShaders
  ModelIO MultipeerConnectivity NaturalLanguage Network NetworkExtension NotificationCenter OSLog
  ObjectiveC Observation OpenGL PDFKit PackageDescription PassKit PencilKit Photos PhotosUI
  PushKit QuartzCore QuickLook RealityKit RegexBuilder ReplayKit SafariServices SceneKit
  ScreenCaptureKit Security ServiceManagement Speech SpriteKit StoreKit Swift SwiftData SwiftUI
  SystemConfiguration Testing TipKit Translation UIKit UniformTypeIdentifiers UserNotifications
  VideoToolbox Vision WebKit WidgetKit XCTest _Concurrency _StringProcessing os simd
```

A module a target declares is a repository module and never a package, even when its entry file is
missing.

**Go.** An import path that is not `C`, not relative and in no module of the repository (see "Go
resolution"). It is `stdlib` when the first `/`-element has no `.` (`fmt`, `net/http`), named by that
element, as a Node builtin or a Python module is named by its top-level name: `net/http` is `net`,
`encoding/json` is `encoding`. Otherwise it is `third-party`, named by the longest module path in the
`require` lines of the `go.mod` that governs the importing file (the deepest one above it) that is
`P` or a prefix of `P` at a `/` boundary, else by `P` itself.

**Shell.** None: `source` reads repository files only.

**Skipped references stay as they are.** A skipped reference means driftwall could not follow a
reference; a package use means it knows what the reference is. No reason changed meaning, and
nothing that is a package use is reported under a reason that says otherwise.
`undeclared-package` is both: every such reference is also a `third-party` use, which is what the
reason has always said. Every other reason (`dynamic-specifier`, `unreachable-module`,
`alias-target-missing`, ...) is a reference whose target is unknown or first-party, so it is no
package use. A declared third party package or a builtin, which `skipped` never listed, is a package
use and still not skipped.

### Skipped references

A reference driftwall cannot follow is never silently dropped. `FileImports.skipped` lists each as
a location, the specifier as written and a typed reason (kebab-case in serialization):

| Reason | When |
| --- | --- |
| `undeclared-package` | TypeScript or JavaScript specifier that is not relative, matches no `tsconfig` or `jsconfig` `paths` alias, is not a workspace package, is not a Node builtin and is not a declared dependency; a Python absolute import that misses below a namespace directory, a top-level directory with no `__init__.py` (see "Python resolution") |
| `dynamic-specifier` | a shell `source` or `.` whose path has no value, see "Shell resolution"; `import(expr)` or `require(expr)`, or `new URL(expr, import.meta.url)`, whose argument is not a string literal or a template without substitutions, and the JavaScript forms driftwall does not follow, with a message saying which: `import.meta.glob(..)` and `globEager`, `require.resolve(..)`, `createRequire(..)(..)`, and a variable set to `require` or to `createRequire(..)` (calls through it are not followed; a `const require = createRequire(..)` is followed as `require`); Python `importlib.import_module(..)`, `__import__(..)` and `runpy.run_module(..)` whose first argument is not a plain string literal, or whose relative literal has no usable package, every `runpy.run_path(..)`, and a Python file loader whose path is not a literal naming a known file (see "Python resolution") |
| `embed-non-source` | a Rust embed whose target is neither a known source file nor an asset a tag covers |
| `unreachable-module` | a Python absolute import that no import root resolves, whose top-level name matches a first-party module or package elsewhere in the repository (see "Python resolution") |
| `alias-target-missing` | a TypeScript or JavaScript specifier that a Vite `resolve.alias` entry, a tsconfig `paths` pattern or a package `imports` key matches whose target path has no file in the repository (see "Vite aliases") |
| `undeclared-owner` | an import of an asset or an excluded file whose owner is not a declared node, recorded by `lint` rather than by import extraction (see "Asset files" and "Excluded files") |
| `unresolved-root-path` | a root-absolute `src`, `href` or import specifier of an HTML file that finds no file below its Vite root (see "Svelte and HTML") |
| `file-reference-missing` | a `new URL('<literal>', import.meta.url)` whose target is a directory, missing or outside the repository (see "File references") |
| `workspace-entry-missing` | a bare specifier that names a workspace package, or a dependency linked to a directory or workspace package (`file:`, `link:`, `workspace:`), and finds no source file (see "Workspace packages") |
| `ignored-target` | a relative import (TypeScript, JavaScript, Svelte and HTML scripts, Python) whose target path git ignores, recorded by `lint` instead of `unresolved-import` (see "Import kind") |
| `unparsed` | a source file whose syntax tree has an error or a missing node, one per file, at the first error (see "Unparsed files") |

A Vite virtual module is ignored, not skipped: a specifier that starts with `virtual:` or with the
character U+0000 (Rollup's prefix for modules a plugin generates, `virtual:pwa-register`) has no
repository file and no package to declare, so it is neither `undeclared-package` nor any other
skipped reason, and no census count. It is checked last, so an alias, a workspace package or a
`paths` pattern with that name still resolves first.

For `undeclared-package`, a specifier that a `paths` pattern matches is an alias and never skipped,
even when no file backs it (it is `alias-target-missing`, or silent when known files lie below its target). `baseUrl` alone is not an alias: a bare
specifier it cannot resolve falls through to the package check. A builtin is a `node:` specifier or
one whose first path segment is a Node builtin module name (`fs`, `path`, `fs/promises`, ..). A
declared dependency is a name listed in `dependencies`, `devDependencies`, `peerDependencies` or
`optionalDependencies` of any `package.json` at or above the file (see "Packages"); `@a/b/sub` is the
package `@a/b` and `pkg/sub` is `pkg`. A file with no readable `package.json` above it declares nothing.
A malformed `package.json` is skipped silently, as a malformed `tsconfig` is, and the others still
count. Declared third party packages are never
skipped: they are not repository imports and nothing is wrong (they are package uses). `skipped` is not a lint finding.
For a skipped Python call the specifier is the text of its first argument.

`Skipped::target` (not serialized) is the repository path looked for: the alias target, the package
directory of a `workspace-entry-missing` that names one, and the ignored path of an `ignored-target`.
`lint` reads it to make the dependency on the node that owns it.

A skipped reference may carry a `message`, a sentence of explanation. `unreachable-module` has one:
it names the repository path the top-level name matches. So has `unresolved-root-path`: it names
the Vite root that was searched. So has `alias-target-missing`: it names the alias and its target, and
the node whose directory holds the target when the report knows the owners. So has `ignored-target`: it names the import and the ignored path, and says git ignores it, a build output. And `undeclared-owner`: it names the asset or excluded file and its owner. `message` is absent from the
serialized form when there is none.

## Symbols and public surfaces

Every resolved import records the symbols it uses, exactly as written in the code, never inferred:

- Rust: names in `use` trees (`use crate::gitlab::{Client, fetch}` uses `Client`, `fetch`), the first
  item segment of a qualified path (`crate::gitlab::fetch_mrs(..)` uses `fetch_mrs`), and paths that
  start with a name the same file brought into scope with `use` or declared with `mod`
  (`use crate::gitlab;` then `gitlab::Client` uses `Client`). A glob (`use crate::gitlab::*;`) uses
  `*`. A module binding (`use crate::gitlab;`, `use crate::gitlab as gl;` or `self` in a group,
  `use crate::gitlab::{self, Client}`) uses no symbol on its own line: it is a dependency on the module file,
  and the items reached through its name are recorded at their own sites.
- TypeScript and JavaScript: named imports and re-exports by their exported name, `default` for a
  default import, `*` for namespace imports, `require`, dynamic `import()` and `export *`. A
  `require(..)` or `import(..)` (awaited or not) that is the whole value of a declarator whose name
  is an object pattern uses the exported names the pattern lists: `const { a, b: c } = require('x')`
  uses `a` and `b`, and `const { a } = await import('x')` uses `a`. A rest element or a computed key
  in the pattern adds `*`, since the names it takes are not written. Any other `require(..)` or
  `import(..)` (`const m = require('x')`, `require('x').y`, an array pattern) uses `*`.
  An `import("x")` written in a type is `type-only` and uses the member written right after it,
  `import("x").A.B` uses `A`, and `typeof import("x")` uses `*`. It is in a type when it is
  below a type annotation (`let v: import("x").T`, a field or parameter), a `typeof` type
  query, type arguments, an `extends` or `implements` clause, the value of a type alias, or the
  type of `as` or `satisfies`; an `import()` in an expression is a dynamic import, whatever
  surrounds it. Its location is the line of the `import` word.
- Python: `from a import b, c` uses `b`, `c` when they resolve to names inside `a`. `from a import *`
  uses `*`. A module binding (`import a.b`, `import a.b as c`, `from a import submodule`, a literal
  `importlib.import_module("a.b")`) uses no symbol, as in Rust: it is a dependency on the module file.
- A side-effect import (`import './x'`) uses no symbol.
- A name that a module re-exports, or aliases with a type alias, is recorded at the file that
  defines it, under the name it has there, see "Re-exports".

Method calls on values (`client.fetch()`) are not resolved: knowing which `fetch` needs type
information. driftwall reports only what the syntax proves.

A node may declare its public surface in the contract with a directive comment, which Mermaid
renderers ignore:

```
%% exports gitlab: Client, fetch_mrs, post_note
```

At most one `exports` line per node, naming a declared node (checked after the whole file is read,
like edge endpoints). The list is one or more comma separated identifiers (`[A-Za-z_$]` then
letters, digits, `_` or `$`), each at most once. A comment whose first word is `exports` is always
this directive, so a malformed one (no `:`, empty list, bad or repeated name) is a hard error with
its line, never a silent comment; every other `%%` line stays a plain comment. The renderer writes
the lines after the edges, sorted by node, names sorted.

When a node has a surface, an import from another node (both owners declared, so unmapped and unknown
owners never cascade) that uses a symbol outside it, or uses `*`, is a `private-symbol` error at the
import, one per symbol. An import that uses no symbol (side-effect) is never private, and imports
inside one node are never checked. Nodes without an `exports` line are unrestricted. Test code
(`test_only`, see "Import kind") is not held to a surface, as it is exempt from package rules: a
surface is the interface for production callers, and a test that an edge allows may drive the
node's internals.

`*` is always a violation for a node with a surface: the importer reaches names that are never seen,
so it cannot be checked. A Rust glob (`use crate::gitlab::*;`), TypeScript `import * as` and
`export *`, and Python `from a import *` all record `*`. A Rust or Python module binding records
nothing, so `use crate::gitlab;` is not private by itself, and each `gitlab::item` used through it is
checked against the surface at its own line, one per item. Python records no such item sites: a
Python module import is not checked against a surface.

`diff` reports surface changes as `+ exports gitlab: X` and `- exports gitlab: Y`, one line per
name; a node that loses its whole surface shows only `-` lines and is unrestricted from then on.
`brief` and `neighbors` list the symbols each edge uses (`uses: Client, fetch`, the first six then
`+N more`) and mark a declared surface (`exports: ...`); JSON carries `symbols` on every edge and
`exports` on a node that has a surface.

An import that uses no symbol is a use of the module itself (`use crate::gitlab;`, `from x import
sub`, `import a.b`, a side-effect `import './x'`): it is displayed as `module`, listed first in
`uses:` (`uses: module, Client`), and an edge with such a site has `"module": true` in JSON. It is
never displayed as `*`, which stays a glob or namespace import. An embed or an asset import uses no
module and no symbol and adds nothing to `uses:`.

## Rules (violation kinds)

| Kind | Severity | When |
| --- | --- | --- |
| `unmapped-file` | error | source file has no inherited `.arch` tag (no matching `%% map` glob, with a map); with a map its hint suggests a `%% map <node>: <dir>/` line for the file's directory, since `.arch` files are not read there |
| `unknown-node` | error | `.arch` names a node the diagram does not declare |
| `undeclared-edge` | error | code imports across nodes and the diagram has no such edge (an `%% order open` chain allows the downward ones it has not narrowed, see "Open order") |
| `denied-edge` | error | code imports a pair that a `%% deny` line forbids, see "Denial" |
| `stale-edge` | warning | solid edge with no import backing it |
| `planned-realized` | warning | dotted edge now backed by production code, promote it to solid (a dotted test or type edge to `-->|test|` or `-->|type|`) |
| `redundant-edge` | warning | node edge that a boundary edge already covers with a kind at least as wide, see "Boundary edges" |
| `test-only-edge` | warning | solid edge whose every import site is test-only, declare it `-->|test|`; also an unlabelled dotted edge whose every site is test-only, which the app does not use yet |
| `stale-facade` | warning | a node named by `%% facade` owns no file that re-exports anything, see "Re-exports" |
| `facade-without-exports` | warning | a node named by `%% facade` has no `%% exports` line, so every name it re-exports is public; no source location, see "Re-exports" |
| `bare-comment` | warning | a line before the `flowchart` header is exactly `%%`, which Mermaid cannot draw; located at the contract line, see "Contract format" |
| `undrawable-id` | warning | a node or boundary id Mermaid cannot parse (`class`, `end-user`, `a--b`, ...); located at the line that declares it, see "Contract format" |
| `undrawable-label` | warning | an edge, node or subgraph label, or a `%%{` comment, that Mermaid cannot parse; located at its line, see "Contract format" |
| `unresolved-import` | warning | relative import resolves to nothing, whatever its extension; Python absolute import into a first-party package that holds no such module; shell `source` of a path that finds no file |
| `private-symbol` | error | an import uses a symbol outside the target node's declared surface |
| `over-budget` | warning | a node exceeds a `%% budget` limit (fan-out, files or lines), see "Budgets" |
| `production-imports-test` | error | a production import site whose target is a test file, with `%% tests: isolated`, see "Test isolation" |
| `isolation-breach` | error | an import goes between two children of a `%% isolated` boundary, see "Isolated boundaries" |
| `stale-isolation` | warning | a `%% isolated` boundary has fewer than two children, see "Isolated boundaries" |
| `upward-edge` | error | an import goes from a node in a lower `%% order` boundary to one in a higher boundary, see "Layer order" |
| `forbidden-package` | error | a non-test package use that a `%% forbid-packages` line names, or a third-party one a `%% packages` allow-list of its node lacks, see "Package rules" |
| `stale-map` | warning | a `%% map` glob matches no file, see "Contract map" |
| `stale-package` | warning | an entry of a `%% packages` line that no non-test package use of the node matches |
| `ignored-tag-files` | warning | the contract has `%% map` lines and `.arch` files exist, which are not read |
| `stale-baseline` | warning | a debt baseline entry records more findings than exist now, or a key that no longer occurs, see "Debt baseline" |

A boundary edge permits the import of every pair it covers, by the rules of its kind (see "Boundary
edges"). A dotted edge permits the import. `--strict` turns every warning into a failure. A test edge permits
only test-only imports (see "Test edges"): a production import on it is `undeclared-edge`. A type edge
permits only type-only imports (see "Type edges"): a runtime import on it is `undeclared-edge`.

## Debt baseline

A designed contract leaves existing debt undeclared, so `lint` shows it. A repository that starts
with nine errors cannot run `lint` in CI until all nine are fixed. The debt baseline records today's
findings once, so CI fails only on new debt, fixing debt never fails, and the record can only
shrink unless a human deliberately grows it.

```
driftwall lint [PATH] --write-baseline <FILE>
driftwall lint [PATH] --baseline <FILE> [--strict]
driftwall diff --base <REF> [PATH] --baseline <FILE> [--exit-code]
```

`--write-baseline` and `--baseline` are mutually exclusive on `lint`: passing both is a usage
error, exit `2`. Both paths are relative to `PATH`, like `--contract`.

### File format

Plain text, written by `--write-baseline`:

```
# driftwall debt baseline. Each line is one kind of existing finding: <kind> <count> <key>.
# CI fails when a key has more findings than recorded, or a new key appears.
# Fixing an entry never fails CI; `lint --strict` then asks to shrink the file with
# `driftwall lint --write-baseline <file>`.
undeclared-edge 2 billing-service --> search-service
undeclared-edge 1 billing-service --> search-service (test)
unmapped-file 1 src/legacy/tool.rs
```

- One entry per line, `<kind> <count> <key>`, separated by single spaces; the key is the rest of
  the line. `count` is a positive integer. Blank lines and lines starting with `#` are ignored.
  In a key, `\\`, `\n`, `\r` and `\t` stand for a backslash, a line feed, a carriage return and a tab, and `\s` for a space at the start or end, so a file name with one of them is one line and reads back as it was written; any other backslash is kept as written.
- Entries are sorted by kind name, then by key (byte order), so writing is deterministic and
  idempotent: the same findings give byte-identical output. The header is fixed text.
- A leading UTF-8 byte order mark is ignored, as in the contract.
- A malformed line (an unknown kind, a count that is not a positive integer, a missing key, a
  duplicate `<kind> <key>`) is a tool error, exit `2`, naming the file and the line.
- Writing prints `driftwall: wrote <FILE> (<n> entries, <m> findings)` and exits `0`, whatever the
  findings were. Contract errors (a contract that does not parse) are tool errors and are never
  baselined. `stale-baseline` is never recorded.

### Keys

A key holds nothing that changes when unrelated code is edited: no line numbers, no message text, no
counts. A per-site kind counts its sites: the count of an entry is the number of findings with that
key. A finding at a test-only import site (see "Import kind") has ` (test)` appended to its key, so
test debt and production debt are separate entries. Paths use `/`.

| Kind | Key | Count is |
| --- | --- | --- |
| `unmapped-file` | `<file>` | 1 |
| `unknown-node` | `<tag file> <node>` | tags in that file naming it |
| `undeclared-edge` | `<from> --> <to>` | import sites |
| `denied-edge` | `<from> --> <to>` | import sites |
| `stale-edge` | `<from> <arrow> <to>`, arrow as declared | 1 |
| `planned-realized` | `<from> <arrow> <to>` | 1 |
| `test-only-edge` | `<from> <arrow> <to>` | 1 |
| `redundant-edge` | `<from> <arrow> <to>` | 1 |
| `unresolved-import` | `<file> <specifier>` | import sites |
| `private-symbol` | `<from> --> <to> <symbol>` (`*` for a glob import) | import sites |
| `stale-map` | `<glob>` | 1 |
| `ignored-tag-files` | `<contract file>` | 1 |
| `upward-edge` | `<from> --> <to>` | import sites |
| `over-budget` | `<node> <measure>` | 1: the limit is in the contract, not the baseline |
| `production-imports-test` | `<file> --> <test file>` | import sites |
| `forbidden-package` | `<node> <package>` | uses |
| `stale-package` | `<node> <entry>` | 1 |
| `stale-facade` | `<node>` | 1 |
| `facade-without-exports` | `<node>` | 1 |
| `bare-comment` | `<line>` | 1 |
| `undrawable-id` | `<id>` | 1 |
| `undrawable-label` | `<line>` | 1 |
| `isolation-breach` | `<boundary>: <from> --> <to>` | import sites |
| `stale-isolation` | `<boundary>` | 1 |

An edge finding of an `%% each` template uses the template's roles and starts with
`each <boundary>: `. `stale-baseline` has no key. `upward-edge` is keyed by the edge, without a
symbol: one import is one finding however many names it brings, so a key per name would change when
a name is added to an existing import.

### Applying a baseline

`lint --baseline <FILE>` compares the findings with the file by key:

- A key with at most the recorded count of findings is suppressed: its findings are not printed,
  and they decide neither the exit code nor `--strict`.
- A key with more findings than recorded is reported in full, every finding of it, with
  `; the baseline allows <N>, found <M>` appended to the message: the tool cannot tell which site is
  new, and naming all of them is honest. In the text output the suffix is shown once per group, see "Grouped findings". A key the file lacks is reported as it is, with no suffix.
- The text summary gains `, K baselined` (`driftwall: clean, 9 baselined`,
  `driftwall: 1 error, 0 warnings, 9 baselined`); without `--baseline` it is unchanged.
- JSON omits suppressed findings from `violations` and has a top-level `baseline` object
  `{"file", "suppressed", "stale"}` after `summary`; it is absent without `--baseline`. SARIF emits
  suppressed findings too, each with `"suppressions": [{"kind": "external"}]`, the SARIF way to say a
  tool-external file accepted it.
- A missing or unreadable baseline file is a tool error (exit `2`), like a missing contract.

### The ratchet

An entry whose recorded count is above the number of findings now, or whose key no longer occurs, is
the warning `stale-baseline`, located at the baseline file and the entry's line, with the hint to
run `driftwall lint --write-baseline <FILE>` to shrink it. It is a warning, so a plain run still
passes and `--strict` fails until the file shrinks. The file therefore never silently keeps room for
debt to return.

### Growth is visible

`driftwall diff --base <REF> --baseline <FILE>` also compares the baseline at `REF` with the working
tree one (read like the contract: `git show REF:./<FILE>`). An entry that is new, or whose count
went up, is `debt added`; one that went down or vanished is not reported. A file absent at `REF`
counts as empty, so every entry is added. The text output has a `debt added:` section, one
`<kind> <key>: <old> -> <new>` line per entry, after the contract changes; the JSON has `debt_added`,
a list of `{kind, key, old, new}`, present only with `--baseline`. `--exit-code` exits `1` when the
contract changed or debt was added. A baseline file missing in the working tree is a tool error.

## init

`driftwall init` reverse-engineers a baseline from an existing repository so that `driftwall lint`
on the result is clean at once (with the same `--contract`). It writes `architecture.mmd` and the
`.arch` tags (a contract without tags would leave every file unmapped); `--no-tags` writes the
contract only.

Source files are discovered like `lint` does: ignores are honored, vendored, minified and generated files are
excluded (see "Excluded files"), and no source files is an error. `init` decides, in this order,
which node every source file belongs to. A file is decided by the first rule that covers it.

1. **Existing tags.** Every file that already has an owner through an `.arch` file keeps it, with
   or without `--no-tags`, with or without `--force`. These are fixed decisions: `init` plans only
   for the files that have no owner, never rewrites or removes an `.arch` file it did not just
   create, and declares in the contract every node the existing tags name (also a tag whose
   directory holds no source). A hand written `src/.arch` with `node: *` therefore steers `init`.
   An existing `.arch` below a directory `init` tags is fine: the nearer tag wins, as everywhere.
   `--force` only lets `init` overwrite files it writes itself: the contract, and an `.arch` at a
   path it plans for that exists but that the scan did not see (a gitignored one). An existing
   `scope: here` tag covers only its own directory, so the files below it are planned like any
   others, and a plan that needs an `.arch` at that same path is a conflict as for any existing file.
2. **Code units** (only without `--depth`). Directories that a manifest or the layout names as one
   buildable or importable unit are decomposed into nodes, see below.
3. **The automatic cut** (only without `--depth`) for everything that is left. Large nodes that
   result from rules 2 and 3 are then cut once more, see "The layer split".
4. **`--depth N`** (`N >= 1`; `--depth 0` is a usage error, exit `2`) replaces rules 2 and 3: every file left belongs to its ancestor directory at
   depth N from the repo root, or to its own directory when that is shallower, one directory node
   each. Module nodes and units never appear under an explicit `--depth`, so both layouts stay
   reachable without a flag.

### Code units

A unit is a directory. Units are found from manifests and the file layout:

- **Rust crate**: a directory whose `Cargo.toml` has a `[package]` and that holds a `src/`
  directory; and every directory a `[workspace] members` list of any `Cargo.toml` names that holds
  a `Cargo.toml` (members are relative to that manifest, `exclude` removes directories). A member
  entry may use `*` and `?` inside a path segment (`crates/*`, `crates/app-?`), expanded against
  the directories that exist. Other glob syntax (`**`, `[a-z]`) and entries that leave the
  workspace (`..`) match nothing.
- **JavaScript unit**: every directory that holds a `package.json`, a `tsconfig.json` or a
  `jsconfig.json`, the repository root included. Workspace members are directories with a
  `package.json`, so they are units without their `workspaces` list being read (pnpm and lerna
  workspace files are not read either).
- **Python package**: a directory with an `__init__.py` that has no ancestor directory with an
  `__init__.py` (the outermost package; sub-packages belong to it).
- **Swift target**: the directory of every target a `Package.swift` declares, see "Swift
  resolution". The repository root is never a Swift target (a target with `path: "."` is not a
  unit), and manifests are read only in directories that hold, or lie above, a source file, like the
  others.

Manifests are read only in directories that hold, or lie above, a source file, so ignored trees are
never consulted. A `Cargo.toml` that cannot be read or parsed is skipped, like a broken one is for
import resolution. The existence of a `package.json`, `tsconfig.json` or `jsconfig.json` is enough
for a JavaScript unit: their contents are not read. A unit with no unowned source file is dropped.
A directory found by two rules is one unit, of the first kind in the order Rust crate, JavaScript
unit, Python package, Swift target. Two Swift targets that share a directory are one unit, named
after the first target in name order.

**Every unit is decomposed, except a Swift target.** A file belongs to the unit of its deepest ancestor unit directory.
Each unit has a source directory: a crate's `src/`; a JavaScript unit's `src/` when it holds a
source file there, else the unit directory; a Python package's own directory. How the source
directory is cut depends on the unit:

- **Module nodes: a Rust crate, a Python package, and the primary JavaScript unit.** Their files
  are modules. When the source directory directly holds two or more modules (source files and
  subdirectories both count, by distinct derived name: `a.ts` and `a.test.ts` are one, and so are
  `a.rs` and `a/`; only files of that unit count), it is tagged `node: *`
  (see "Prefixes"), so every module and subdirectory of it is a node named by the module rule.
  When a derived id is not valid, is undrawable or is already taken (see "Ids"), the source
  directory is not decomposed. A folded entry file (see "Module nodes") counts for no module and
  owns no node, so a package of an empty `__init__.py` and one module is one directory node, and a
  crate whose `lib.rs` only declares modules has no `lib` node. The primary JavaScript unit is also not decomposed when its source
  directory is the repository root and any source file of the repository lies in a subdirectory
  (see "Root files").
- **Directory nodes: every other JavaScript unit.** A JavaScript or TypeScript unit that is not the
  primary unit, including one declared only by a `tsconfig.json` or `jsconfig.json` and one that
  lies inside another unit's source directory, is a layer of the project and not a set of file
  modules, so its source directory is never `node: *`. It is split by subdirectory only: the files
  directly in the source directory are one group node (tagged `scope: here`, see "Contract and
  writing"), and each subdirectory of the source directory that holds source files of the unit is
  one node covering everything below it that no nearer tag or unit takes. A file added to a
  subdirectory stays in its node; a file added to the source directory joins the group. Every such
  unit is split, whatever it holds.
- **The rest of the unit.** When the source directory is a subdirectory of the unit, the other files
  of the unit are directory nodes too: each subdirectory of the unit directory other than the
  source directory (`test/`, `scripts/`, `dev/`) is one node covering everything below it that no
  nearer tag or unit takes, and the files directly in the unit directory are one node of the unit
  directory (the unit group, tagged `scope: here`, see "Contract and writing").
- **A unit that is not decomposed.** The primary unit (below) decides nothing: its files are cut
  by rule 3 like any other. Every other crate or package is one directory node covering its whole
  directory, where a nested unit and nearer tags still win.

- **A Swift target is one node, never decomposed.** Files of a Swift module never import each other
  and every import of the module resolves to a single entry file (see "Swift resolution"), so a
  `node: *` cut would put each file in a node of its own: the edges to the module would land on the
  entry file's node and every other file of the module would be a node nothing points at. The whole
  target directory is one directory node, tagged with a plain `node:`, and its id is the target
  name sanitised (see "Ids"), without the prefix of any unit. A Swift target is never the primary
  unit and never counts when the primary unit is chosen. Where a Swift target lies inside another
  unit (a `package.json` above `Sources/`), its own files belong to the target, as for every nested
  unit.

A unit that sits inside another unit takes its own files, so a root `package.json` next to a
sub-project `ui/` with its own `package.json` is two units. A sole unit is decomposed like any
other: a lone JavaScript or Python unit gets module nodes like a lone crate does.

The **primary unit** is the unit at the repository root, or else the only unit. It has no prefix;
every other unit has the prefix `<unit-id>-`, where the unit id is the unit directory's path with
its segments joined by `-` and sanitised as an id (see "Ids"): `ui/` is `ui-`, `engine/core` is
`engine-core-`. So `ui/src/components/` becomes the node `ui-components` when `ui/` is not primary,
and `components` when it is.

### The automatic cut

- Starting at the root, descend while the directory holds no source file itself and exactly one
  child directory holds sources. The directory where that stops (own source files, or two or more
  source-bearing children) is the fork; N is its depth plus one. So code under `src/` alone yields
  `src/auth` and `src/billing`, not one `src` node, while a repo with one root module plus `lib/`
  yields `root` and `lib`, and one directory holding one module yields a single node.
- When the fork directly holds two or more modules (here only source files directly in the fork
  count, not subdirectories: a fork with one file and two subdirectories keeps directory nodes,
  unlike a unit's source directory), it gets `node: *` and every module and
  subdirectory is a node named by the module rule, so contract ids are exactly the ids the linter
  derives, labelled `<fork>/<id>`. A fork holding one module keeps directory nodes. When any file
  under the fork would derive an id the contract cannot declare (`.eslintrc.js`, `end.rs`) or an id
  that is already taken, `init` falls back to directory nodes instead of writing a baseline that
  cannot lint.
- **Root files.** The repository root is never a `node: *` source root when it also has source
  directories: its own files (`vite.config.ts`, `eslint.config.js`, `build.rs`, `setup.py`) are
  tooling next to the code, and become one node `root` (tagged `scope: here`) beside one node per
  source directory. A root that holds only files (flat scripts) still gets `node: *`. A project
  that wants root modules writes a root `.arch` with `node: *` itself (rule 1). This holds when
  the root is the source directory of the primary JavaScript unit too: with a root `package.json`
  whose `src/` is itself a unit (it has a `tsconfig.json`), the files of the root unit are the
  tooling files and the directories beside `src/`, so they are cut here and not by `node: *`.

### The layer split

After rules 2 and 3 (never under `--depth`), a node that is too big to read is cut one more level.
A node qualifies when it stands for one directory (a directory node, or a module node whose files
all lie below one subdirectory of a `node: *` directory), owns at least 35 source files, and at
least one child directory of it holds at least 8 of those files. Then every child directory with
at least 8 of the node's files becomes a directory node `<id>-<child>` covering everything below it
that no nearer tag takes, and the node keeps the rest (its loose files and the small child
directories) as a directory node of the directory, with the same id it had and scope `subtree`
(small children are not covered by a tag of their own, so they must stay under the parent). A
module node that is split is no longer derived by `node: *`: its id is now declared by the tag at its
directory, and the nearer tags win. When every file of the split module is in a child directory that
becomes a layer, or is an entry file directly in the directory that declares nothing (`mod.rs`,
`__init__.py`, see "Module nodes"), the directory is instead tagged `node: <id>-*`: the layers are
the modules `<id>-<child>`, and the entry file folds like `src/lib.rs` instead of keeping a node of
its own (unless a module that declares something has the name it would derive). A directory node
whose every file is in a layer or is such an entry file is split the same way: the entry file gets
no owner and the node is not kept, the layers keep the ids below. When the node has a name (`ui-components`, a Swift target) the
children are `<name>-<child>`; otherwise their ids come from the path like any directory node.

A node with more than 4 qualifying children is not split: that is a flat collection of features
(`src/ui` with `kit/`, `lesson/`, `mascot/`, ..), not layers, and splitting it would only multiply
nodes. The split applies once, to the nodes rules 2 and 3 produced, never to its own results. The
numbers 35, 8 and 4 were chosen on real repositories: they split a screens-plus-`settings/`-plus-`ui/`
directory of 38 files and leave a feature collection of 195 files, and 33-file directories, whole.

### Prefixes

`init` writes `node: *` with no prefix for the primary unit and for the automatic cut, and
`node: <unit-id>-*` for every other Rust crate and Python package. The prefix is part of the derived
id: a prefixed module is "taken" when `<prefix><name>` is. A non-primary JavaScript unit is not
tagged with a module prefix (it has directory nodes), but its subdirectory nodes are named with the
same prefix, see "Ids".

### Ids

- Directory node ids (units, directory cuts, the root node) come from the directory path below the
  longest prefix all new directory nodes share, segments joined with `-`, other characters replaced
  by `-` (repeats collapsed, ends trimmed, `n-` prepended to a non-letter start). A directory that
  is the shared prefix itself is named by its last segment, and the root directory is `root`. So
  `engine/core` and `engine/cli` next to `src` are `engine-core`, `engine-cli` and `src`. The
  directories of a unit that has a prefix (see "Prefixes") are the exception: they use their whole
  path, which does not count for the shared prefix, so the `test/` directory of the unit `ui/` is
  `ui-test`, in step with its module ids `ui-...`, and the group of the unit `ui/` is `ui`.
- A subdirectory of the source directory of a non-primary JavaScript unit is named like the module
  of that name: the unit prefix followed by the directory name, sanitised as above, so
  `ui/src/components/` is `ui-components` (not `ui-src-components`). The loose files of the source
  directory are named by the whole path, so `ui/src` is `ui-src`; the unit group is the unit id
  (`ui`), and a directory of the unit outside the source directory uses its whole path (`ui/dev` is
  `ui-dev`). The normal collision rules apply when two of these are the same id.
- A Swift target directory is named by its target name: the name sanitised as above replaces the
  path derivation, and the directory does not count for the shared prefix of the others. The same
  collision rules as for any directory node apply.
- **A module id never collides with another directory's id family.** A plain `node: *` (no prefix)
  that `init` is about to write is written as `node: <dir>-*`, `<dir>` being the sanitised name of the
  tagged directory, when any module id it derives equals, or is a dash-prefix of, an id of another
  directory: the id of a unit that has a prefix (`engine-core` for the crate `engine/core`, whose
  modules are `engine-core-*`) or a fixed id (so `engine` is a prefix of `engine-core-anim`). The rule
  is applied to the whole tag, because a prefix is a property of the tag: `src/engine.ts` and
  `src/engine/` become `src-engine` along with every other module of `src/`. A tag at the repository
  root has no directory name and keeps its ids. A repository with no such collision gets the same ids
  as before.
- Module ids (`node: *`) are fixed by the module rule and are never renamed. Node ids named by
  existing tags are fixed too. Two existing tags may name the same node on purpose (that is
  grouping); `init` itself never merges two units silently.
- A directory node whose id is a fixed one (module, or existing tag) is named `<id>-dir`, then
  `<id>-dir-2`, `<id>-dir-3`, so a module `src/ui.rs` (node `ui`) and a directory `ui/` give `ui` and
  `ui-dir`. Any other collision between directory nodes gets `-2`, `-3`, ... in sorted directory
  order. This collision handling is a backstop: prefixes keep the ids of different units apart in
  the ordinary case.
- **An id Mermaid can draw** (see `undrawable-id`). A directory whose id would be one Mermaid cannot
  parse (`class`, `style`, `end`, `end-user`, ...) is named by its whole path instead
  (`src-class` for `src/class`), and when that is the same text, by the name with `_` for `-` and
  `_dir` added if that is still a keyword (`class_dir`, `end_user`). A `node: *` directory whose
  module ids would be undrawable (a module `style.ts` in `src/`) is written with the prefix
  `<directory>-` (`src-style`), as for a collision; when that is no better the directory is not
  decomposed. A unit prefix that would make undrawable ids (`style-`) gets `_dir` before the
  dash, and a boundary `init` names that way gets `_group` (`graph_group`).
- A `node: *` region (rule 2 or 3) whose derived ids are not valid, or collide with a fixed id or
  with an earlier region's ids, is not created; its files get directory nodes instead.
- **Labels name paths that exist.** A directory node is labelled with its directory (`.` for the
  repository root). A module of a `node: *` directory is labelled `<directory>/<name>`, the path
  of its file without extension (`src/cli` for `src/cli.ts`) or its subdirectory, except the
  module that only test files make (see "Module nodes"): it has no file or directory of its own,
  so it is labelled with the directory (`src`, not `src/src`). A node that only an asset or an
  excluded file names is labelled with the subdirectory below the tag that holds it, or with the
  asset's own path when it lies directly in the directory (`src/index.css`, not `src/index`). The
  same labels come from existing tags (`Existing`). A test asserts that every label `init` writes
  names an existing path, or is `<id>: <description>` (see "The draft reads as a design"), in which
  case `brief` names the node's paths.

### The draft reads as a design

The contract `init` writes is a draft of an architecture, not an inventory. Everything below uses
only what the code and its manifests state; no rule guesses a layer or a purpose, and the design
choices stay with humans and agents. None of it changes what `lint` checks: it is presentation
(boundaries carry no rules, see "Contract format"), so `init` followed by `lint --strict` stays
clean, and the nodes, tags and edges are those of the sections above. Output is byte-identical
across runs.

**Boundaries (subgraphs).** Each node has a *home* directory: the directory of the tag that owns
its files for a module of a `node: *` tag, and the parent of the tag's directory for any other
node. A node also lies in the code unit (see "Code units") that is the deepest ancestor of its
files. Nodes are grouped one level deep, by the first rule that applies:

1. a node of a unit that has fewer than 8 nodes is grouped with the unit's other nodes, under the
   unit's directory;
2. every other node, including every node of a unit with 8 or more nodes and every node outside a
   unit, is grouped with the nodes that have the same home directory.

A group is emitted as a `subgraph` only when it has at least two nodes, is not the repository root
directory, and does not hold every node of the contract (a boundary around everything says
nothing). Other nodes stay at the top level. A boundary id comes from its directory like a
directory node id (see "Ids") and never equals a node id or another boundary: on a collision it
gets the suffix `-group`, then `-group-2`, ... A boundary is rendered with its id as its label.

**Labels with a responsibility.** A node is labelled `<id>: <description>` when the code states one,
taken in this order from the entry file of the node: the first sentence of the leading `//!` inner
doc of a Rust file; the first line of the module docstring of a Python file; the first sentence of
the leading JSDoc block of a TypeScript or JavaScript file, from its `@file`, `@module` or
`@fileoverview` tag, else its first text line (a block with `@license` or `@copyright` is not a
description). The entry file is, among the files of the node at their smallest depth, the one named
`mod`, `lib`, `main`, `__init__` or `index` (in that order), else the only module they make
(`a.ts` and `a.test.ts` are one). A node that stands for a whole unit directory (a directory node
tagged at the unit directory with scope `subtree`) falls back to the `description` of the
`Cargo.toml` `[package]`, `package.json` or `pyproject.toml` there. The description is trimmed to 60
characters at a word boundary (with `…` when cut), backticks and brackets are dropped, and quotes
become `'`. A node with no description keeps the path label of "Ids". The path is then not in the
label, so `brief` names it (the paths of each node).

**Layers.** Nodes and boundaries are written in dependency order, so `flowchart LR` reads from the
entry points to the foundations. The production edges (those backed by at least one import outside
test code) are condensed into strongly connected components; a node's rank is the length of the
longest path in that DAG from a component nothing depends on (rank 0). Nodes are ordered by
`(rank, id)`; a boundary takes the position of its lowest-ranked member, ordered by id among equal
ranks, and its members are ordered by `(rank, id)` inside it. Edges are ordered by the rank and id
of their source, then of their target. A node that only test code connects has rank 0. The edges only test code backs are written as test
edges, `a -->|test| b` (see "Test edges"), and are the ones that do not decide the order.

**Cycles.** After the edges, one comment line per cycle: `%% cycles: a <-> b <-> c` for each strongly
connected component of the production edges with more than one node (members in id order,
components by their first member), then `%% cycles (tests only): ..` for each component of all
edges that is not already one of those, so architectural debt is visible at a glance. A summary
comment `%% N nodes, M edges, K cycles; generated by driftwall init` follows the preamble, K being
the number of cycle lines. All of these are plain comments to the parser.

**Observed packages.** After the cycles, one comment per node that has third-party package uses in
non-test code (see "Package uses"): `%% observed packages web: lit, three`, the names sorted, nodes
in id order, after one comment line that says they are a starting point, not enforced, and that
writing a line as `%% packages <node>: ..` enforces it. The word after
`%%` is `observed`, not `packages`, so the parser reads them as plain comments and the draft is no
stricter than before: only a person or an agent who copies a line into a `%% packages` rule
enforces it. A node with none (and a repository with none) gets no line. The standard library is
not listed.

### Contract and writing

`--map` writes the mapping into the contract and no `.arch` file (`--map` and `--no-tags` conflict).
The nodes, the edges and the owner of every file are those of the run without it, and `lint` on the
result with the same `--contract` reports the same findings: every tag `init` would write, and
every existing `.arch` tag (which would stop being read), becomes map lines, sorted by directory.
A directory tag `node: <id>` at `d` is `%% map <id>: d/`, with `scope: here` it is `d/*`, and at
the root `./` and `*`; a `node: <prefix>*` tag is `%% map <prefix>*: d/`. A `node: *` tag with
`scope: here` has no map form and is a tool error. So is a tagged directory whose name a glob cannot
express (`,`, `[`, `]`, `{`, `}`, `\`, a leading `!` or space) or would match other names (`*`, `?`): exit `2`,
"the directory `<dir>` has a name a `%% map` glob cannot express .., run without `--map`", checked
before anything is written. The contract is checked to round-trip as without
`--map`, existing `.arch` files stay (they are then reported by `ignored-tag-files`), and only the
contract is a conflict without `--force`. The contract is presented as without `--map` (boundaries,
labels, order, cycles), with the `%% map` lines last.

- Every resolved import between files with different owners becomes one solid edge, or a test edge
  `-->|test|` when every import behind it is test-only. Nothing is dotted, so a fresh baseline has no stale or planned-realized findings. Imports are resolved with
  the walked non-source files (assets) known, as `lint` does: an asset (a `.json`, a `.css`) has the
  owner the tags give it, the existing ones and the ones `init` writes, and an import of an asset
  owned by another declared node is an edge. The same holds for an excluded file (see "Excluded
  files"), which imports resolve to too. An asset or excluded file no tag covers adds no edge,
  exactly as in `lint`. A Vite alias to a build output with no file (see "Vite aliases") whose target
  lies in a directory another node owns is an edge too, as `lint` counts it. The link and
  git-ignored cases are not counted by `init`.
  **Fresh-baseline invariant:** an asset, or an excluded file that some import
  resolves to, whose owner a tag gives it is owned by a declared node: when the owner is a name only
  such a file derives under a `node: *` tag (`app.css` beside `App.svelte`, `index.css`, a directory
  of fonts, a generated `route-table.ts` beside `bus.ts`), `init` declares it as a node of its own,
  labelled with the directory or path it comes from, so `lint` right after `init` records no
  `undeclared-owner` skipped reference caused by `init`'s own choices. An excluded file that nothing
  imports declares nothing. Every node that a directory tag `init`
  writes names is declared, so an asset in a directory of a unit (`ui/src/index.css`, imported by
  `ui/src/main.tsx`) is owned by a node the contract declares (`ui-src`): `where` and `lint` never
  name a node `init` left out.
- A directory tag that is a group also gets `scope: here`: the repository root group (the node of
  the files directly in the root, usually `node: root`), a unit group and the group of the loose
  files in the source directory of a non-primary JavaScript unit (see "Code units"), provided every
  file the tag owns sits directly in its directory. A directory added later is then
  not covered by inheritance, and `unmapped-file` reports its sources. Every other directory tag
  inherits as always, because the files below it belong to it.
- `init` refuses (exit `2`) when the contract or an `.arch` it would write exists, listing every
  such path, and checks all of them before writing anything. `--force` overwrites. Running `init`
  again therefore needs `--force` only for the contract, and rewrites it to the same contents,
  because every file is then owned by an existing tag.

### Architecture styles

`driftwall init --suggest` and `driftwall init --style <id>` start from an architecture the user
picks, not from the import graph. The gap between the code and the style is never declared: the
written contract holds only the style's own allowed arrows, so the gap shows up as ordinary lint
findings, which are the migration backlog.

**Catalogue.** Four styles, one Rust table (`src/styles/catalogue.rs`); every role, label and arrow
a style writes comes from it. A role is a node id, a label, and the directory names that identify it.
Names are compared normalised: lowercase, with `-`, `_` and `.` removed (`use_cases`, `use-cases` and
`UseCases` are `usecases`). Within a style an alias belongs to one role (a unit test holds this);
across styles aliases repeat.

| id | roles (aliases of the first few) | arrows |
|---|---|---|
| `layered` | `ui` (ui, views, pages, controllers, components, cli, web), `logic` (logic, services, usecases, domain, core), `data` (data, db, repository, store, persistence) | ui to logic, logic to data |
| `hexagonal` | `domain` (domain, core, model, entities), `ports` (port, ports), `application` (application, app, usecases, services), `adapters` (adapters, infrastructure, http, api, web, cli, repository, gateway) | adapters to application, ports and domain; application to ports and domain; ports to domain |
| `clean` | `entities`, `usecases` (usecases, interactors, application), `interfaces` (interfaces, adapters, controllers, presenters, gateways), `frameworks` (frameworks, infrastructure, drivers, db, web, ui, cli) | frameworks to interfaces, interfaces to usecases, usecases to entities |
| `feature-slices` | `app` (app, main, cmd, bin, entry, pages, routes), `features` (a container: feature, features, module, modules, slice, slices) | app to features |

Every style also has `shared` (shared, common, lib, utils, helpers, types) and `tests` (test, tests,
spec, specs, e2e, testing, `__tests__`). Every other production role, and the boundary of the
features, has an arrow to `shared`; `tests` has a `-->|test|` arrow to every other role. A role no
file matches is still declared, so the design is whole. The container role of `feature-slices` is a
boundary `features` holding one node `feature-<module>` per module of each matched directory,
derived by the ownership code of "Module nodes" (the ids are those `lint` derives, never a copy;
a module map takes one directory, so each directory of the container is its own `%% map feature-*:`
line); `app --> features` and `features --> shared` are boundary edges, so a cross-feature import is an
`undeclared-edge`. With no module there is no boundary and none of its arrows. A module name that
is no node id leaves the container out of that style.

**Matching.** The source files are those `lint` and `init` discover. For a file, the file stem
counts as the deepest segment (so `src/domain.rs` is `domain`, mapped by the file's own path), then
the directories from the deepest to the shallowest; the first whose normalised name is an alias of a
role decides, and the glob is the path up to and including that directory, ending in `/`. A container
is matched by a directory only. A path whose glob would not survive the `%% map` syntax (a space,
comma, colon, `*` or `?`) is unmapped. The globs of a role are sorted and deduplicated, and a
directory glob is dropped when the nearest glob around it belongs to the same role, since the
shallower one maps its files. A style **applies** when at least two of its own roles match a file. Each
module of the container counts as one, since each is a node of the design; `shared` and `tests` do
not count, since nearly every repository has both. One that does not apply gets no score.

**Two passes.** Every style is a `Contract` rendered by the contract renderer, with the header of
the legend and a line `%% Style: <title> (driftwall init --style <id>).`. Pass one draws every arrow
dotted and lints it. Pass two draws solid every arrow pass one reported `planned-realized`, and is the
contract that is written and scored; it has no `stale-edge` and no `planned-realized`. Both passes lint
one reading of the code: `lint::Repository` walks the repository and extracts its imports once and
`Repository::observe` lints any contract text against it (`observe_source` is the same path). The
imports are read again only when a contract changes what an import is: the facades, or, for a
repository whose Rust code embeds a file that is not source, which such files a node owns.

**Score.** For a style that applies, from pass two: `problems` is the number of findings of severity
error other than `unmapped-file` (the number `lint` prints for the written contract), `to place` the
number of `unmapped-file` findings, and `work` their sum. Styles rank by `work`, ascending, ties in
catalogue order; those that do not apply come after, in catalogue order. The invariant, tested for
every fixture and for this repository: `init --style` followed by `lint` reports exactly `problems`
errors and `to place` unmapped files, and no `stale-edge`, `planned-realized`, `stale-map` or
`unknown-node`.

**CLI.** `init --suggest [PATH]` writes nothing and prints the styles, least work first, then
`as it is` (the import graph as it stands, the plain `driftwall init`), then `Write one: driftwall
init --style <id>` for the best style, or `None fits. Start from the code as it is: driftwall init`
when no style applies. `--format json` gives, per style, `id`, `title`, `summary`, `applies`,
`problems`, `to_place`, `work` (null when it does not apply), `roles` (`id` and `globs`, every role
in catalogue order), `missing` (the roles no file matches, `tests` aside) and `findings_by_kind`,
and `best`, the id of the first style that applies or null. `init --style <id> [PATH]` writes the
pass-two contract to `--contract` (default `architecture.mmd`), only `%% map` lines and no `.arch`
file, refuses to overwrite one unless `--force`, prints the style's row and the `driftwall lint`
command that lists the problems, and exits 0 whatever the score. A style that does not apply is
written the same, from the roles that matched, through the same two passes (so it has no `planned-realized` either; it only gets no score). A repository without source files gets the catalogue
design with every arrow dotted and no `%% map` line instead of `NoSources`. An unknown id is a usage
error (exit 2) that lists the ids. `--style` and `--suggest` conflict with each other and with
`--depth`, `--no-tags` and `--map`.

## Diff beyond the contract

Contract edges are not the only way to make a finding disappear. An agent can move the imported
file into the importing node, or edit a `%% map` glob so a file changes owner, and lint sees a
clean tree. `diff --base <REF>` therefore also reports what changed besides nodes and edges. Every
section below is empty, and then absent from text, when nothing of its kind changed.

**Rules changed.** A `rules changed:` section lists each rule directive line the new contract
renders and the old one does not (`  + %% order: app > core`) and the reverse (`  - ...`). The text
is the line as `render` writes it, so spacing, the order of nodes inside a line, the order of the names of a
`%% packages` or `%% forbid-packages` line and the order of lines are not changes; a directive whose content changed is a removed line and an added line. The
directives are `%% order`, `%% order open`, `%% isolated`, `%% each`, `%% budget`, `%% tests`,
`%% packages`, `%% forbid-packages`, `%% facade`, `%% deny` (one line per denial) and `%% no-cycles` (both forms). `%% exports` keeps
its own `+ exports` lines and `%% map` lines are reported through the files they move (below), so
neither is repeated here. The same section lists a node whose boundaries changed, one line each,
`  node billing moved from boundary shared to features`. A boundary is written as the chain that
encloses the node, outermost first, joined by `/` (`app/features`), so a change of nesting moves
every node inside; `(none)` stands for no boundary. JSON: `rules_added` and `rules_removed`, lists
of the lines (trimmed), and `boundary_moves`, a list of `{node, from, to}` with `from` and `to`
strings or `null`.

**Moved between nodes.** A `moved between nodes:` section lists every source file whose owning
node differs between `REF` and the working tree, `  <file>: <old node> -> <new node>` plus a
cause, with `(none)` for no owner (a file that became unmapped, or newly mapped):

- `(mapping changed)`: the path exists on both sides and its owner changed because the mapping
  did: `%% map` lines, module-form maps or `.arch` tag files.
- `(renamed from <old path>)`: git's rename detection (`-M`, between `REF` and the working tree
  including untracked files) pairs the file with a path at `REF`, and the owner of the new path
  differs from the owner of the old.
- `(renamed from <old path>, mapping changed)`: both, which is when the new path would have had
  a different owner under the mapping at `REF` as well.

A file added or deleted outright is not a move and is not listed. Only source files are
compared (assets, excluded and ignored files are not), and a folded entry file has no owner.

The owner at `REF` is computed exactly like lint computes it: the tree at `REF` is exported to a
temporary directory and scanned with the contract found there (`%% map` lines when it has any,
`.arch` files otherwise, a missing contract counting as empty), with the same walk, ignores and
module rules as the working tree. An `.arch` file or contract at `REF` that cannot be read or
parsed is a tool error, exit `2`. Rename detection adds the working tree to a temporary git index whose objects go to a temporary
directory, with the repository's own objects as an alternate, so `diff` writes nothing into the
repository.

Text and JSON are sorted by file. JSON: `moved`, a list of `{file, from_node, to_node,
renamed_from, mapping_changed, cause}`; `from_node` and `to_node` are `null` for no owner,
`renamed_from` is absent unless renamed, and `mapping_changed` is a boolean. `cause` names the
combination of the two: `mapping-changed`, `renamed` or `renamed-and-mapping-changed`.

**Exit code.** `--exit-code` already fails on any reported change; a rule change, a boundary move
and a moved file are reported changes, so each fails it. There is no flag to allow a move: the
change is reported and the human approves it in review.

## Exit codes

`0` clean. `1` violations. `2` tool error (bad diagram syntax, IO failure, bad arguments). For
`studio --propose`, `0` is an accepted proposal and `1` a rejected one or none in time, see "Studio".
A failing lint is not an error, so `anyhow` is used only at the entry point and always maps to `2`.

## CLI surface

```
driftwall lint [PATH] [--contract FILE] [--format text|json|sarif] [--strict] [--baseline FILE | --write-baseline FILE]
driftwall init [PATH] [--depth N] [--contract FILE] [--no-tags | --map] [--force]
driftwall init [PATH] --suggest [--format text|json]
driftwall init [PATH] --style <id> [--contract FILE] [--force]
driftwall where <FILE> [--root DIR] [--contract FILE] [--format text|json]
driftwall brief [PATH] [--contract FILE] [--format text|json]
driftwall neighbors <NODE> [PATH] [--contract FILE] [--format text|json] [--files] [--all-sites]
driftwall diff --base <REF> [PATH] [--contract FILE] [--format text|json] [--exit-code] [--baseline FILE]
driftwall render [PATH] [--contract FILE] [--format mermaid|svg] [--depth N | --focus BOUNDARY] [--short-labels] [--built]
driftwall render [PATH] [--contract FILE] (--update FILE.md | --check FILE.md)
driftwall studio [PATH] [--contract FILE] [--port N] [--no-open] [--propose FILE|-] [--message TEXT] [--focus ID|A->B] [--timeout SECS]
```

`--format json` is the agent interface. Every violation carries `kind`, `severity`, `at`
(`file`, `line`), `message`, `hint`. A violation with a baseline key also carries `key`, `<kind> <key>`, see "Grouped findings".

A finding at an import site written in test code (`test_only`, see "Import kind") says so: `undeclared-edge`,
`private-symbol`, `upward-edge`, `denied-edge` and `isolation-breach` carry the mark; no other kind does. The text puts `(test code)` after the kind, `src/a.test.ts:3: error[undeclared-edge]
(test code): ...`, so `file:line:` stays the start of the line. The JSON violation has `"test_only": true`,
the key being absent on any other finding, so existing consumers see no change. A SARIF result has
`"properties": {"testOnly": true}`, also only then. A result's `artifactLocation.uri` is the path with
every byte outside letters, digits, `-._~` and `/` written as `%XX`, so it is a valid URI reference.
Whether a test site is allowed is decided by the edge
kinds as before; the mark only tells the reader that the site is test code.

### Contract picture

A contract with seven features of three or four parts each draws far too wide in Mermaid, and a
hand-drawn overview drifts from it. `driftwall render` prints a generated Mermaid `flowchart` of the
contract, and keeps a Markdown copy of it in sync deterministically. It needs the contract only,
not the code unless `--built` is given (see below), and exits `0`, or `2` for a contract that does
not parse and for the argument errors below.

The picture is a picture, not a contract: it has no `%%` directive and no map. Its first line is
the comment `%% generated by driftwall render <args> from <contract file name>; do not edit`, with
`<args>` empty, or `--depth N` or `--focus B`, then `--short-labels`, then `--built`, each as given,
and the file name without its directory. Boundary labels are the ones the contract writes (the id when it wrote
none), node labels too. Everything is sorted by id, so equal contracts give byte-identical output
whatever order they declare things in. An id Mermaid cannot parse (`class`, `end-user`, `a--b`, see
"Contract format") is written in the picture as `u1`, `u2`, ... (in the order of the ids, skipping
an id the contract uses), with the original as its label unless the contract wrote one; the
contract and every other output keep the original.

- Direction. The picture is `flowchart TB` when the contract has at least one `%% order` line, open
  or plain, and `flowchart LR` otherwise. Mermaid ranks by edges, so a stack of layers with arrows
  that skip layers came out left to right with the arrows criss-crossing and the top layer anywhere.
- Layer links. For each `%% order` chain, open or plain, and each two consecutive listed boundaries
  `U` and `L` that are both drawn (as a box or a subgraph, after the `--depth` mapping, and for
  `--focus` the layer that holds the focus counts as the focus and an outside layer counts when the
  picture draws its box) the picture ends with the invisible link `U ~~~ L`, which only makes
  Mermaid rank `U` above `L`. No link is written when `U` and `L` are the same box after the
  mapping, or when an arrow `U --> L` or `U ==>|open| L` between the same two drawn ends is already
  there (an arrow between two nodes inside them is not). A link is written once however many chains
  list the pair, and the links come after the arrows, sorted by `U` then `L`.
- `--short-labels`. Each node label and boundary label is cut to the text before its first `:`,
  trimmed: `billing: invoices and payments` is `billing`. A label with no `:` is unchanged, and when
  nothing is left the id is the label. A node with no label has none. It changes nothing else, and
  conflicts with `--update` and `--check`, whose blocks say it in their marker.

- `--built`. The picture shows what is built, not only the design. Without the flag, `render` reads
  the contract alone and its output is byte for byte what it was. A node that is declared and owns
  nothing (an unsplit feature whose `view` part is still empty) is drawn like a real one, and
  `view --> ui` for that feature is a solid arrow, though the repository does not do it yet. With
  the flag `render` reads the repository's ownership as `lint` does: the one ownership mechanism
  (`%% map` or `.arch` files, see "Ownership") and the same model code, and a node owns a source
  file when the scan gives it one (`Ownership::owning_nodes`, the set that `lint` hands to
  `Narrowing::Owned`).
  - A node that owns no source file is drawn with ` (no files)` appended to its label (the id when
    it has none, after `--short-labels` cut the label) and a dashed border: a Mermaid `classDef
    empty stroke-dasharray: 5 5` and one `class <id>,<id> empty` line, written once at the end,
    ids sorted, and not at all when every drawn node owns a file.
  - An edge, whether written, a boundary edge or an `%% each` expansion, with an end that owns no
    source file is drawn dotted and keeps its label. An end that is a node owns a file when the
    node does, an end that is a boundary when at least one of its nodes does. In a `--focus`
    picture the covered pairs are judged one by one, so a pair of nodes that both own a file is
    solid and the arrows that merge are solid if any of them is. A template arrow that is not
    active for a feature under the per-feature narrowing of "Open order" (a role node with no
    file) has such an end for that feature, so it is dotted for that feature alone: `view --> ui`
    is solid for the split `billing` and dotted for the unsplit `orders`.
  - The open arrows use the ownership-aware narrowing that `lint` uses (`Narrowing::Owned`,
    "Open order"), not the design's: an expansion whose role node owns no file does not narrow, so
    the open arrow of a layer pair that only such an expansion narrowed is drawn. Denials
    apply as always.
  - With `--depth`, a box is empty (marked and dashed like a node) only when none of its nodes
    owns a file. Merging stays as before, solid if any merged edge is solid. `--focus` draws the
    boxes outside the focus by the same rule.
  - `--built` conflicts with `--update` and `--check`, whose blocks say it in their marker (see
    below). `render` needs the repository root (`PATH`), not only the contract, and an ownership
    error of `lint` stops it the same way (exit `2`).
- Default. Every boundary is a `subgraph` with its label, nesting kept, every node is drawn with its
  label, and every declared edge is an arrow with its kind: written node edges, boundary edges
  (a subgraph id is an edge end, Mermaid accepts it) and the expansions of `%% each`. `-->` for a
  solid edge, `-.->` for a dotted one, `|test|`, `|type|` and `|type, test|` as the label. For every
  `%% order open:` line, the open arrows `U ==>|open| L`, drawn only where the allowance of "Open
  order" still holds. Within one chain, a layer pair `(U, L)` with `U` above `L` is open when the
  allowance applies to at least one pair of nodes `u` in `U` and `l` in `L` after narrowing (a
  declared edge between the two layers switches it off) and after `%% deny` (a denied pair has
  none): the picture asks the same model code as `lint` does (`open_access` and `denial`). The
  arrows drawn are the transitive reduction of the open pairs: `U ==>|open| L` is dropped when some
  layer `M` between them has `U` to `M` and `M` to `L` both open. With nothing narrowed or denied
  that is one arrow per two consecutive layers; where a pair is not open, the arrows that skip over
  it appear. A plain `%% order:` line adds nothing, and no other rule is drawn.
- `--depth N`, with `N >= 1` (the top-level boundaries are depth 1). Every boundary at depth `N` is
  drawn as one box `id["label"]` with its contents hidden, and a boundary above it is still a
  `subgraph`. Each edge end maps to the box that hides it (an end that is not hidden maps to itself).
  An edge whose two ends map to the same box is dropped. Edges between the same two drawn ends merge
  into one: solid if any of them is solid, else dotted, and the label is kept only if every merged
  edge has the same label (`test`, `type`, `type, test`, or none), else there is none. The open
  arrows are computed first, then map and merge the same way (they all say `open`). A `N` deeper than the nesting changes
  nothing. A boundary self-edge such as `features --> features` is not dropped unless `features` is a
  box.
- `--focus B`. The boundary `B` is drawn in full, at every depth, with what it inherits, so a feature
  inside `features` does not look like it uses nothing. `B` must be a boundary with a node at some
  depth: an unknown id or a node is exit `2`. "Inside `B`" means `B`, a boundary in it or a node in it;
  a boundary that holds `B` is an ancestor.
  - Declared edges. A declared edge, written, boundary or `%% each` expansion, that covers at least
    one pair of nodes with exactly one end inside `B` is drawn, one arrow for each such pair, and
    arrows between the same two drawn ends merge as above. The end of the edge that is inside `B` is
    drawn as written (a node, or a boundary inside `B`), and an end that is `B` or an ancestor of `B`
    is drawn as `B`, the focus subgraph id: `features --> storage` is `security --> storage`. The
    outside end is the outermost boundary that holds it and does not hold `B`, as a box, or the node
    itself when there is none; when the edge's own outside end is an ancestor of `B` (`features -->
    features`) it is found from the covered node, so `security --> billing` and `billing -->
    security`. An edge that covers pairs inside `B` only is drawn as written, unless an end is an
    ancestor of `B`, which is then not drawn. An edge with no pair at all with an end inside `B`
    is not drawn.
  - Open arrows. For each `%% order open:` chain that lists a layer holding `B` (`B` or an ancestor),
    `B` stands for that layer, with the nodes of `B` as its only members. `B ==>|open| L'` is drawn
    for each layer `L` below it and `U' ==>|open| B` for each layer `U` above it, where `L'` and
    `U'` are the layers drawn as outside ends (the outermost boundary holding them that does not
    hold `B`, as a box), when some pair of nodes `(x, y)` from the two layers has the open allowance
    after narrowing and `%% deny`, asked of the same model code as the full picture (`open_access`
    and `denial`). Narrowing is that of the layer pair, so `features --> core` switches off
    `security ==>|open| core` as it does `features ==>|open| core`. The arrows are not reduced:
    a focus picture shows every layer the focus may use and every layer that may use it, so with
    `app > features > shared > core` the focus on a feature draws both `security ==>|open| shared`
    and `security ==>|open| core`, where the full picture draws only the step through `shared`. A chain that lists no layer holding `B` draws nothing, so an open arrow between layers
    inside `B` is not drawn.
- `--depth` with `--focus`, and `--depth 0`, are argument errors: exit `2`.

Keeping a copy in Markdown. A block is a line `<!-- driftwall render [--depth N | --focus B]
[--short-labels] [--built] -->`, the flags in any order and each at most once, any lines, then `<!-- driftwall render end -->`, each alone on its line.

- A marker inside a fenced code block of `FILE.md` (a fence of three or more backticks or tildes,
  closed by one of the same character at least as long) or of an indented code block (a line of
  four spaces or a tab, at the top of the file, after a blank line or after another indented code
  line) is documentation of the syntax and is not a block: it is neither rewritten nor checked. A
  byte order mark before a marker on line 1 is accepted and kept. The inside of a real block is not scanned for fences,
  since it holds the picture's own.
- `driftwall render --update FILE.md` replaces the inside of each block with a `` ```mermaid ``
  fence holding the picture made with that block's own arguments, and leaves every other byte of the
  file as it was (the line ending of a block's start marker is used for its fence). `FILE.md` is
  read relative to the working directory; the contract is found from `PATH` and `--contract` as for
  the other commands. A file already current is not written. Only a file with a `--built` block
  reads the repository's ownership; the others are drawn from the contract alone.
- `driftwall render --check FILE.md` changes nothing. It prints `FILE.md:LINE: stale driftwall render
  block` for the start-marker line of each block that is not current, in file order, and exits `1`;
  `0` when every block is current. CI runs it to fail a doc that drifted. A block with `--built` goes stale when code changes
  ownership (a part gets its first file, or loses its last), not only when the contract changes, so
  its check needs the repository checked out as `lint` sees it, and the picture has to be updated
  with the change that moves the files.
- Exit `2`: a start with no end, an end with no start, a start inside a block, arguments in a marker
  that are not `--depth N`, `--focus B`, `--short-labels` and `--built`, each at most once and `--depth` and
  `--focus` not together, a file with no block, a `--depth 0` or unknown
  `--focus` in a marker, an unreadable file, and `--update` or `--check` combined with each other, with
  `--depth`, `--focus`, `--short-labels` or `--built`. The message names the file and the line.

```
<!-- driftwall render --depth 1 -->
<!-- driftwall render end -->
```

### Drawing

`driftwall render --format svg` draws the contract with driftwall's own renderer (`src/drawing/`,
which depends on `contract` only), not with Mermaid. `--format mermaid` is the default and is the
picture of "Contract picture", byte for byte. `layout(contract, options)` returns a `Drawing`, plain
geometry in px that serializes to JSON for a browser to draw (`width`, `height`, `containers`,
`nodes`, `edges` with their SVG path `d`, label point and stroke width, and `layers`), and
`svg(drawing)` writes it as one self-contained SVG. Both are pure.

What Mermaid cannot draw, this draws: the ids `class`, `end`, `end-user`, `a--b` and `default`;
labels with quotes, brackets, braces or parentheses (XML-escaped, never parsed); `%% order` layers as
horizontal bands; and every arrow kind, by its stroke and not by a label.

- Bands. The drawing reads top to bottom. The top-level boundaries and nodes are ranked into
  horizontal bands, and a band is shaded across the page when a `%% order` chain lists a boundary in
  it. A `%% order` chain is a hard constraint: the earlier boundary is in an earlier band (entry at
  the top, shared at the bottom). Declared edges between two items are soft constraints, ranked by
  longest path from source to target; a constraint that would close a cycle is dropped, hard ones
  first, the rest in id order. An item nothing constrains is in the first band.
- Rows. The items of a band, and the children of a boundary, are laid out in rows. Siblings are
  ranked by the longest path over the declared edges among them (an edge is lifted to the siblings
  that hold its ends, an edge into or out of the group is ignored, and test and type edges count as
  any other; a constraint that would close a cycle is dropped, the `%% order` ones first, the rest in
  id order). Each rank is its own row, rank 0 on top, and a row that is too wide wraps: only a
  dropped cycle constraint leaves two siblings with an arrow in one row. Within a rank the items
  are ordered by the barycentre of their neighbours' horizontal positions for 4 sweeps, then by id.
  A row wraps at 1100 px at the top level, and a boundary wraps its rows at 1300 px shrunk by 15 %
  for each level of nesting, never below 360 px. A boundary whose children no edge touches, and that
  has more than four of them, lays them out as a grid of ceil(sqrt(n)) columns. After the orders are
  fixed, a row narrower than its boundary's content is moved sideways, twice, as far as that room
  allows towards the mean horizontal middle of the neighbours of its items: those among its siblings
  if it has any, else those outside its boundary. A row with none is centred.
- Size. A boundary is sized from its children, with padding and a title band. A boundary in the
  `--depth N` set is one box of node size: every arrow into or out of what is inside ends on the box,
  parallel arrows merge into one, and their counts add up. An arrow between a boundary and what it
  holds, or inside one collapsed box, is not drawn.
- Arrows. An arrow is a path of horizontal and vertical segments with a rounded corner at each bend.
  It leaves the bottom of its source and enters the top of its target when the target is in a lower
  row or band, the other way round for a higher one, goes across from side to side between two
  neighbours of a row, and runs under both when they are in one row and not neighbours. Two siblings
  with an arrow between them are in different rows unless a dropped cycle constraint put them in
  one, so an arrow between siblings points down. All the
  arrows that enter a box by one side share one port, so they share their last segment, and the
  ports where arrows leave are spread along the side in the order of the other ends. A boundary
  edge ends on the boundary's border.
- Routing. Nodes and collapsed boundaries are obstacles, inflated by 10 px; no segment of an arrow
  enters one other than its own ends, and a boundary's border is not an obstacle. The title text of
  an open boundary (its rect, inflated by 10 px at the top and the sides and not at the bottom,
  where the ports of the first row stand) is an obstacle for every arrow except one that ends on that
  boundary, and the lanes of "after routing" never move a segment into one. An arrow with no route
  that respects the titles is routed again with titles ignored, and only then takes the plain path.
  A count label sits half way along its arrow, or at the nearest point along it, within 120 px, that
  is not inside an inflated obstacle and does not touch the count of an arrow routed before it,
  else at the nearest that is not inside an inflated obstacle. The router is A* on
  the grid lines through the obstacles' sides, the ports and the middle of wide gaps, with a cost of
  the length plus 40 px a bend plus 60 px a crossing of an arrow to another target. A segment an
  arrow to the same target already runs along costs 0.3 of its length and one used by an arrow to
  another target 1.3, so arrows to one target form a trunk. Arrows are routed in the order of their
  target and source ids. After routing, overlapping segments on one line that go to different
  targets are spread into lanes 4 px apart, in target id order; the first and the last segment of an
  arrow stay on their ports. With more than 600 arrows the router hurries: it guesses the cost left
  at twice the cheapest rate, so a route is good but not the cheapest, and a search that settles
  10 000 states without arriving gives up and the arrow takes a plain two-bend path (this one may
  cross a node). Up to 600 arrows the search is exact.
  The stroke grows with the log of the import count when an overlay gives counts, and a merged
  arrow with more than one site shows the count, centred on the middle of the arrow so it stays as
  far from a box as the arrow is.
- Overlay. With `--built` the drawing shows what the code says: per edge its status and sites (the
  `brief` statuses), per node its budgets as bars (amber from 85 %, red over the limit) and its
  findings, as a count on the node. An edge the code uses and the contract does not declare is drawn
  too, as `undeclared`, unless a boundary edge covers it and it is no finding.
- Styles. Implemented: solid. Planned: dashed. Test: thin, dotted, muted. Type: thin, solid, with an
  open arrowhead. Undeclared: red, dashed. Stale: grey. Denied: red, with a cross at the middle.
  Planned-realized: amber. A status colours the arrow and a kind sets its dashes and head.
- Text. Widths come from a fixed table (Helvetica advances for printable ASCII, 1 em for anything
  else), 13 px for nodes and 12 px bold for boundary titles, wrapped at 200 px at spaces or inside a
  long word. Control characters, and U+FFFE and U+FFFF, which no XML 1.0 document can hold, are
  spaces. No font file, no browser.
- SVG. Colours are CSS custom properties with a `prefers-color-scheme: dark` override, the font stack
  is `-apple-system, "Segoe UI", Helvetica, Arial, sans-serif`, and ids and labels are XML-escaped.
- Determinism. Every list is sorted by id, never by declaration or hash order, and geometry is whole
  px except lane offsets, printed with one decimal. The same contract gives the same bytes whatever
  order it declares things in.

The JSON of a `Drawing` has `layers` as bands (`boundary`, `y`, `h`) and, for each edge, `points`,
the corners of its path before they are rounded.

`--format svg` does not take `--focus`, `--update` or `--check` (exit 2). `--short-labels` cuts
every node and boundary label before its first `:` as in the Mermaid picture, the id standing in
for an empty cut, before the layout, so the boxes are sized for the short text.

#### Atlas (semantic zoom)

`atlas(contract, overlay)` lays the contract out once and returns the data for a map that opens
level by level. It is pure and deterministic, and `atlas_svg(atlas, level)` draws one level.

- Fixed geometry. Every container and node is placed by the layout of a contract with nothing
  collapsed, the same placement as `layout` without `--depth`, so a rect is the same at every level.
  `containers` have `depth` (1 at the top level), `parent` and a `summary`; `nodes` have what a
  `Drawing` node has, plus `parent` and `depth`; `layers` are as in a `Drawing`.
- Levels. `levels` run from 0 to the depth of the deepest boundary. At level L the boundaries of
  depth up to L are open. A boundary of depth L + 1 that is not inside a closed one is a closed tile,
  one item drawn as its full rect. Level 0 has every top-level boundary as a tile and the top-level
  nodes as themselves; the last level has everything open and its edges are those of `layout`.
- Edges. At each level the arrows are those of `layout` with the closed tiles as collapsed
  boundaries: every end (declared, overlay-undeclared and boundary edges) moves to the outermost
  closed tile that holds it, edges inside one tile are dropped, and parallel edges between one pair
  merge. The merged `count` is the sum, `members` the number of edges merged, `status` the worst of
  denied, undeclared, stale, planned-realized, test-only, planned, ok, declared, and `kind` the common
  kind, or `mixed`. A level's `internal` is the sum of the counts of the edges it drops, so `count`s
  plus `internal` are the same at every level. The arrows are routed by the same orthogonal router
  over the fixed rects, the obstacles being the closed tiles and the visible nodes.
- Summary. `summary` is `nodes` (all depths inside the boundary), `findings` (summed from the
  overlay) and `worst_meter`: the meter with the highest actual / limit ratio of any node inside, with
  its node and name, the first by node id on a tie (a tie is an equal exact ratio; the reported
  `ratio` is rounded to 3 decimals); a limit of 0 counts as 1.
- SVG. `atlas_svg` uses the styles of `svg`; a closed tile is a filled box with its title, its node
  and finding counts and its worst meter, each line cut with an ellipsis when it is wider than the
  tile. No change to the SVG of `layout`.

### Grouped findings (text output)

One bad edge used at twelve import sites is one problem, so the `lint` text output groups findings
that share a key. JSON and SARIF do not: they stay one result per site, the stable interface for
agents and for code scanning, which needs a result per line.

- **The grouping key** is the kind plus `Violation.key` of "Debt baseline" ("Keys"), so a test-only
  site (key ending ` (test)`) is its own group. A finding with no key never groups, and neither does
  a finding without a location. A group of one prints exactly as before, byte for byte.
- **A group of N > 1** prints a header, one line per site, and the hint once:

  ```
  src/billing/a.rs:3: error[undeclared-edge]: `billing` imports `search` in 3 places but architecture.mmd declares no edge billing --> search
    at src/billing/a.rs:3 (src/search/mod.rs)
    at src/billing/b.rs:8 (src/search/mod.rs)
    at src/billing/c.rs:1 (src/search/index.rs)
    hint: remove the import, or ask the user to approve adding the edge to the contract
  ```

  The header starts with the first site's `file:line:` so editors still jump. The site lines are
  sorted by file, then line, and say `(<target file>)`, plus `, <symbol>` for a `private-symbol`
  site. A site whose finding has no target (a package use, an unresolved import) has no
  parenthetical. The `(test code)` mark of "Import kind" stays after the kind in the header: every
  site of a group shares it.
- **The header message** is the first site's message with its site-specific part, the target file,
  replaced by `in N places`: `` `a` imports `b` (src/b/x.rs) but ... `` becomes
  `` `a` imports `b` in N places but ... ``. Where the target sits elsewhere the sentence is kept
  whole: `denied-edge` is rewritten like `undeclared-edge` (`` `a` imports `b` in N places but ... forbids it ``),
  `upward-edge` and `isolation-breach` write `(boundary `u`) in N places`,
  `production-imports-test` writes `` imports test file `t` in N places ``, and `forbidden-package`
  (which has no target) writes `` imports `pkg` in N places ``. A kind or message the generaliser
  does not recognise ends in ` (N places)` instead, so a group always reads as a group. Kinds that
  are one per key (`stale-edge`, `unmapped-file`, `facade-without-exports`, `bare-comment`, `undrawable-id`, ...) never have two members, so never group.
- **The baseline suffix** `; the baseline allows <N>, found <M>` appears once, at the end of the
  header, not on every site.
- **Order:** a group is printed where its first site would have been, in the order findings have
  today (kind, then location); the sites inside it are sorted by file and line.
- **The summary line** still counts findings, not groups. When at least one group has more than one
  site it gains ` (K groups)` after the warning count and before `, N baselined`: `driftwall: 12
  errors, 0 warnings (3 groups)`. K counts the printed blocks, a single finding being a group of
  one. Without grouping the line is unchanged.
- **JSON** violations gain `"key": "<kind> <key>"`, the grouping key, so a consumer can group the
  same way; it is absent for a finding with no key (`stale-baseline`). It is additive: nothing else
  in the JSON or SARIF changes.

`where <FILE>` says what a path is and who owns it. The path must exist (inside `--root`, default
`.`): a missing one is a tool error, exit `2`, `no such file: <path>`. The path is reduced
lexically first (`src/a/../b/b.ts` is `src/b/b.ts`); one that leaves the root is refused. `--contract` is accepted like
everywhere else and must name a readable, valid contract when given; `where` reads nothing else from
it, and scans the repository only for the package uses of a source file (below). The text is `<file>: <answer>`, one of

| What the file is | Answer | Exit |
| --- | --- | --- |
| source file with an owner | `<node> (via <arch file>)`, with a map `<node> (via <contract>:<line> (map <glob>))` | `0` |
| source file no tag covers | `unmapped` | `1` |
| folded entry file (see "Module nodes") | `folded, no node (via <arch file>)`, or `folded, no node (no rule covers it)` when no rule covers it | `0` |
| asset | `asset of node <node> (via <arch file>)`, or `asset, unmapped` | `0` |
| unread code file (see "Blind spots") | `not read (<key>) in node <node> (via <arch file>)`, or `not read (<key>), unmapped` | `0` |
| excluded source file | `excluded (<reason>), owned by <node> (via <arch file>)`, or `excluded (<reason>)` when no tag covers it | `0` |
| source file `.driftwallignore` hides | `ignored by .driftwallignore, owned by <node> (via <arch file>)`, or `ignored by .driftwallignore` when no tag covers it | `0` |
| a path inside a nested repository (see "Ownership") | `not read (inside a nested repository)` | `0` |
| an `.arch` file | `tag file` | `0` |
| the contract (`--contract`, default `architecture.mmd`) | `contract` | `0` |

An excluded or ignored file is owned by the tag rules of source files, as `brief` and `lint` attribute it
(see "Excluded files" and "Blind spots"), so `where` and they name the same node. The `.arch` files and
the contract are driftwall's own input: they are never assets, and the answer names no node. A directory
is answered like a source file, by the tag that covers it. The JSON has `file`, `node`,
`arch_file` and `kind` (`source`, `folded`, `asset`, `unread`, `excluded`, `ignored`, `tag-file`,
`contract`, `directory` or `nested-repository`), plus `detail` for the unread key and the exclusion reason (absent
otherwise). `node` and `arch_file` are `null` for anything no tag covers, a tag file and the contract,
and carry the owner of an excluded or ignored file that a tag covers. `owned_by` says which
mechanism gave the owner: `tag` (an `.arch` file) or `map` (a `%% map` glob). It is absent when
the file has no owner, also for a folded entry file, so an agent does not infer it from which keys
are present.

For a source file that uses packages (see "Package uses") `where` also lists them, in line order,
after the answer, one per line: `  package <name> (<kind>) line <n>`, followed by ` (test)` for a use
in test code. The JSON gains `packages`, a list of `{line, name, kind, test_only}`, absent when the
file uses none and for every other kind of file. The list needs a scan of the whole repository, so it
needs a valid contract: with none, `where` answers as before and lists nothing.

`brief`, `neighbors` and `diff` are read-only maps for agents and reviewers:

- `brief` prints every node (directories, file count, see "Node directories" below; a node with no
  source file that owns assets or excluded files prints `0 source files, N assets` or `0 source files,
  N excluded` (both, in that order, when it owns both) in place of `0 files`; every node's JSON has
  `assets`, the number of asset files it owns, and `excluded`, the number of excluded files it owns:
  excluded files are not assets, and neither is in `files`) and every edge, declared or observed, with
  the number of import sites that realise it and how they are used (kinds, symbols, see "Import
  kind" and "Symbols and public surfaces"). An edge code uses and the contract lacks is marked
  `UNDECLARED`, and one `lint` has a finding for `STALE`, `PLANNED-REALIZED` or `TEST-ONLY`, see
  "Edge status". It is informational: exit `0` unless the tool fails (`2`).
  It ends with the blind spots block, and a node line ends with ` blind: 3 not read, 1 excluded,
  2 ignored, 4 skipped, 1 unresolved` (only the non-zero parts; absent when all are zero):

  ```
  blind spots:
    not read: swift 40 files (1200 lines), sh 10 files (300 lines)
    excluded: vendored 3, generated 2
    ignored by .driftwallignore: 4
    skipped references: undeclared-package 5, dynamic-specifier 1
      undeclared-package:
        a/main.ts:2 left-pad
      dynamic-specifier:
        a/main.ts:4 modName
    unresolved imports: 2
    unmapped: 2
      not read: loose/tool.pl (pl, 1 line)
      excluded: loose/app.min.js (minified)
  ```

  A line is present only when its count is not zero (`unmapped` counts the items attributed to no
  node, over all categories). The `unmapped` line is followed by those items, one per line and four
  spaces indented, in the forms and the order of the `blind spots:` block of `neighbors` below (not
  read, excluded, ignored, skipped, unresolved), so every one is named by its path. At most 20 are
  listed, then one line `    +N more` for the rest. The `skipped references` line is followed by the
  references themselves, grouped by reason (in the fixed order of the "Skipped references" table)
  with the reason as a header line, each as `file:line specifier` (and ` - <message>` when it has
  one), so `brief` lists what the `note:` line points to. The cap is per reason: every reason that
  occurs is listed, with at least its first 5 references (sorted by file and line), then one line
  `    +N more, see --format json` under that reason when it has more. A rare reason is therefore never
  hidden behind a common one. Unread extensions are ordered by file count, then name. Excluded
  reasons and skip reasons are in the order of this document. When every count is zero the block is
  the single line `blind spots: none`. In JSON, `blind_spots` has `unread` (key to `{count, lines}`),
  `excluded` (reason to count), `ignored`, `skipped` (reason to count), `unresolved`, `unmapped`
  (a tally with the same five counts) and `unmapped_items` (every item no node owns, uncapped, in the
  shape of the `blind_spots` of `neighbors` JSON: `unread` per key with `count`, `lines` and `files`,
  `excluded` per reason, `ignored`, `skipped` per reason, `unresolved`, each item with its file and
  `node: null`), `skipped_references` (every skipped reference, uncapped, by reason, each with
  `file`, `line`, `specifier`, `node` and `message` when it has one), and every node has `blind_spots`, a tally with `unread`, `excluded`,
  `ignored`, `skipped` and `unresolved` file or reference counts.
- **Node directories.** The `dirs` of a node, in `brief`, `neighbors` and the JSON `dirs`, are where
  its code lives, not where its `.arch` file lies. The name is kept for compatibility: an entry is a
  repository path, a directory or, for a one-file module, the file itself (`src/fonts.ts`). They are
  the union, sorted and without duplicates, of

  - the directory of every `.arch` file whose plain `node: <id>` names it (the repository root is
    `.`), also when no file is left under it;
  - the module path of every source file the node owns that a `node: *` or `node: <prefix>*` tag
    owns: the tagged directory joined with the first path segment below it. A file in a
    subdirectory is the directory module `src/ui/**`, shown as `src/ui`; a file directly in the
    tagged directory is a file module, shown as the file itself (`src/gitlab.rs`; `a.ts` and
    `a.test.ts`, which share the node `a`, are two entries). The tagged directory itself is never
    shown for such a node.

  A node with no entry of either kind, because it owns no source file (`app` owning only
  `src/app.css`), shows instead the module paths, by the same rule, of the asset files and excluded
  files it owns (`src/app.css`), so it never reads as empty.

  A `scope: here` group is a plain tag: its directory. The rule reads only the source files the
  node owns and the tags, so it is the same in `brief`, `neighbors` and JSON, and for every run.
- A contract with rule directives (see "Contract rules") adds to `brief`: a `rules:` block after the
  edges, one line per directive (`  order: entry > engine > shared`, one line per `%% order` chain, `  no-cycles`,
  `  no-cycles: boundaries`, `  tests: isolated`, `  isolated: features (billing, search)`, `  facade: ui-lib, wire`), and for a node in a listed
  boundary ` layer: engine (2 of 3)` (the place in the first chain that lists a boundary around the node) and for a node with a budget ` budget: fan-out 3/5, files 21/20
  over` at the end of its line, before the blind spots. In JSON the
  document has `rules` (`order`, a list of chains, each the boundaries top first; `no_cycles` and `no_cycles_boundaries`,
  `true` when the line is there; `tests_isolated`; `isolated`, a list of `boundary` and `children`; `facades`, the node ids sorted) and the node has `layer` (`boundary`,
  `rank` from 0 at the top, `of`); both are absent when the contract has no such rule, so a contract
  without rule directives reads as before. `neighbors` prints the same `layer:` and `budget:` lines after `dirs:`.
- **Packages.** A node that uses packages lists them in `brief` and `neighbors`, third party
  packages first, then the standard library, each group by name. `brief` ends the node line with
  ` packages: lit (third-party, 4), node:fs (stdlib, 2)` (the first six, then `+N more`, before a
  ` blind:` part); `neighbors` prints a `packages:` section, one `<name> (<kind>, <uses>)` per line
  after `excluded:` and before `outgoing:`. The number is the uses in the node's files, and
  `, <n> test` follows it when `n` of them are in test code (`vitest (third-party, 3, 3 test)`). In
  JSON every node (and `neighbors`' `node`) has `packages`, a list of
  `{kind, name, count, tests}` in the same order, absent for a node that uses none, so a repository
  that imports nothing outside itself prints as before.
- `neighbors <NODE>` prints one node's incoming and outgoing edges with up to 3 `file:line`
  example sites each (`--all-sites` prints every site; JSON always has every site, with no cap
  anywhere). `--files` lists the node's source files under its `files:` line, two spaces indented
  (JSON always has `files`, the sorted list). A node that owns assets has an `assets: <n>` line
  after them and one that owns excluded files an `excluded: <n>` line after that, and `--files` lists
  each the same way (JSON `asset_files` and `excluded_files`). It also lists, always, everything the node is blind to
  in a `blind spots:` block, one item per line (`blind spots: none` when it has none):
  `  not read: <file> (<key>, <n> lines)`, `  excluded: <file> (<reason>)`,
  `  ignored: <file>`, `  skipped: <file>:<line> <specifier> (<reason>)` (followed by ` - <message>`
  when the skip has one) and `  unresolved: <file>:<line> <specifier>`. JSON has the same items under
  `blind_spots` (`unread` per key with `count`, `lines` and `files`, `excluded` per reason, `ignored`,
  `skipped` per reason, `unresolved`; every item has its `node`, and `lines` for unread files). An
  unknown node is a tool error that lists the declared ids.
- `diff --base <REF>` compares the contract at a git ref with the working tree (nodes and edge
  kinds, boundary edges included, see "Boundary edges"; labels and boundaries are ignored). The old text comes from `git show REF:./<contract>`;
  a contract absent at that ref counts as empty, any other git failure is exit `2`. Exit `0`
  normally; with `--exit-code`, `1` when anything changed, so CI can require approval.
  With `--baseline <FILE>` it also reports debt added to the baseline, see "Debt baseline".
  It also reports rule directive changes, boundary moves and files that changed owner, see "Diff
  beyond the contract".

`lint` text output ends with the note line of "Blind spots" when any blind spot exists, after the
summary line, and its JSON gains a `blind_spots` object (the summary of `brief`, without `unmapped`)
as its last key. Exit codes are those the findings decide, whatever the blind spots; SARIF is
unchanged. `init` prints the same note line after the line that says what it wrote.

## Studio

`driftwall studio [PATH] [--contract FILE] [--port N] [--no-open] [--propose FILE|-] [--message TEXT]
[--focus ID|A->B] [--timeout SECS]` serves a local editor of the contract: the drawing of "Drawing"
with what the code says on it, the lint findings and the source, with every edit going through the
ops of "Contract editing". The page itself (`src/studio/ui/`) is plain files embedded in the binary.
The server is `src/studio/`; the module is `studio`, the page is `studio-ui`.

### Command

It binds `127.0.0.1` only, port `--port` (0 by default, so the system picks one), and prints
`studio: http://127.0.0.1:PORT/#t=TOKEN` to stderr as its first line, then the contract path and how
to stop (Ctrl-C; in review mode also the decision timeout), before the first scan. That scan runs on
its own thread while the server already answers (see "Files" and "API"), so on a big repository the
page opens at once and shows a loading skeleton. The browser is opened with `open` (macOS), `xdg-open` (Linux) or
`cmd /c start ""` (Windows) unless `--no-open`; a failure to open is ignored. Without `--propose` it
serves until it is stopped. Ctrl-C ends it by the default signal handling, so the shell sees 130,
not 0. The contract must exist and parse at start. `--message`, `--focus` and `--timeout` need
`--propose`.

### Security

It writes files, so a request must prove it is wanted.

- The token is 128 bits from the operating system's random source, as hex, and lives in the URL
  fragment, which a browser never sends to a server. Every `/api/*` request needs it in
  `X-Driftwall-Token`; it is compared in constant time. A wrong or missing token is `401`.
- `Host` must be `127.0.0.1:PORT` or `localhost:PORT`, else `403`. A page that rebinds its own DNS
  name to 127.0.0.1 sends its own name and is refused. This is checked first, on every path.
- No CORS header is ever sent, so another origin cannot read an answer.
- A `POST` must be `Content-Type: application/json` (`415`) and at most 1 MiB (`413`); a body that is
  not the JSON an endpoint expects is `400`.
- The only file written is the contract: a temporary file in its directory, then a rename. The text
  is written as it is, so a CRLF file stays CRLF (the ops keep line ends, see "Contract editing").
  The studio never writes anything else, and never in the directory of a file it does not own. A
  contract that is a symlink stays one: the file it names is replaced.
- Requests are handled one at a time; a background thread only recomputes the stamp below. A request
  not taken up within 30 s is answered `503 busy` and is then never served, so an edit the client was
  told failed cannot land later; one already taken up is waited for and answered.

### Files

`GET /` is `index.html`. `GET /ui/<file>` is a file of an explicit list (`index.html`, `app.css` and the ES modules of
"The page") with its content type; no path reaches any other file. Anything else is `404`. Neither
needs the token, so the page can load before it has read the token from its fragment. Both answer
while the first scan is still running.

### API

All answers are JSON except `/api/svg`.

| request | answer |
| --- | --- |
| `GET /api/version` | `{ "version" }`: 32 hex digits. The first 16 are a hash of the contract text, the last 16 a hash of the code stamp (and, in review mode, of the contract file on disk). |
| `GET /api/state` | `{ version, contract_path, source, outline, lint, brief, drawing, parse_error, scan_error, stale, review }`, below. |
| `GET /api/node/<id>` | the object `driftwall neighbors <id> --format json` prints, for the state now: the files, interface and import sites of a node. `404` for an id the contract does not declare. |
| `POST /api/layout` `{ "collapsed": [id] }` | `{ "drawing" }` with those boundaries as one box, and remembers the set for `/api/state`. |
| `POST /api/edit` `{ "base", "ops": [EditOp] }` | the new state, after the ops of "Contract editing" were applied to the text and written. |
| `GET /api/svg` | `image/svg+xml`: `drawing::svg` of the drawing in `/api/state`. |
| `POST /api/review/accept` `{ "base", "note" }`, `POST /api/review/reject` `{ "note" }` | review mode, below. |

While the first scan runs, a `GET` under `/api/` (after the token check) answers `202 { "building":
true }` and the page keeps asking; a `POST` is `415`/`413` as usual and otherwise `503`. The host and
token checks do not change.

The **stamp** is the number of files a lint reads and the newest write time among them, with the
size of the contract, recomputed every 2 s by one background thread with the walk a lint uses
(`lint::scan_ownership`). So an edit of the code, or of the contract by anything else, changes the
version; a page polls `/api/version` and reloads the state when it moves.

`/api/state`:

- `outline` is `diagram::outline`. `lint` and `brief` are exactly what `lint --format json` and
  `brief --format json` print for the same scan, and `drawing` is `drawing::layout` of the contract
  with the `render --format svg --built` overlay, honouring the collapsed set of the last
  `/api/layout`. `atlas` is `drawing::atlas` with the same overlay: every level of the semantic
  zoom, see "Atlas (semantic zoom)". `source` is the text.
- When the text does not parse, `parse_error` is `{ line, message }` (`line` is 0 when the file has no
  statement), `stale` is `true`, and `outline`, `lint`, `brief`, `drawing` and `atlas` are those of the last
  text that did. A text that parses and cannot be scanned (a broken `.arch` file) is the same with
  `scan_error`, a string, in place of `parse_error`. Both are `null` otherwise.
- The state is computed once per version and kept; `/api/layout` drops it. `/api/node/<id>` is kept
  per id for as long as the scan is the same.

`/api/edit`: `base` is the version the client built its ops on. Only its contract part, the first 16
digits, is compared with the current one, so a change of the code does not block an edit. A
different contract is `409 { error, state }` and nothing is written. An op that fails, or does not
read as an `EditOp`, is `422 { error, index }`, the 0-indexed op, and nothing is written.

### Review mode

`--propose FILE|-` is how an agent asks the user to confirm a contract change. The proposal, from
`FILE` or from stdin for `-`, must parse, or the exit is `2` with the parse error. The studio then
serves the proposal as the text: `/api/edit` changes only it, in memory, and the contract file is
not touched until the user accepts. A missing contract file is allowed and counts as the empty
contract. `lint`, `brief` and `drawing` are those of the proposal, scanned with `lint::observe_source`
(the text comes from the studio, the findings still name the contract's own path).

`state.review` is `{ message, focus, original_source, original_outline, changes, conflict, baseline,
proposed }`:

- `message` is `--message`, `focus` is `{ "node": id }` or `{ "from", "to" }` as `--focus` gave it,
  both `null` when not given.
- `original_source` and `original_outline` are the contract file as the studio found it.
- `changes` is the `diff --format json` of the original against the proposal as it stands, as one
  list: each entry of each list of that document, `{ "change": "<list>", ...fields }` (for example
  `{ "change": "added_edges", "from", "to", "kind" }`); an entry that is a string is
  `{ "change", "value" }`. A moved file is not part of it: that needs two scans.
- `conflict` is `true` when the contract file differs from `original_source`.
- `baseline` is the lint of the contract file as it is on disk, and `proposed` the lint of the
  proposal as it stands: each a list with one entry per finding key, `{ key, kind, severity,
  message, count }` (`count` is the number of sites; a finding without a baseline key stands as its
  kind and message). `baseline` is computed once at start and again when the text on disk changes, and
  is `null` when there is no contract file. The page matches the two by `key`: what only `baseline`
  has is cleared, what only `proposed` has is added.

`POST /api/review/accept { base, note }` is `409` (with the state) when `conflict` is `true` or
`base` is not the current proposal, and writes nothing. Otherwise it writes the proposal to the
contract, answers `{ "ok": true }`, prints one JSON line to stdout and exits `0`:

```
{"decision":"accepted","edited":false,"note":"..","changes":[..]}
```

`edited` is whether the user changed the proposal, and `changes` are those of the original against
the final text. `POST /api/review/reject { note }` answers, prints
`{"decision":"rejected","note":"..","changes":[]}` and exits `1`. After `--timeout` seconds (1800
by default; a value too large for the clock waits with no end) with no decision it prints `{"decision":"timeout"}` and exits `1`. A tool error, such as
an unparsable proposal, a port that cannot be bound or a contract that cannot be read, is `2`, as
everywhere. The two review endpoints are `404` outside review mode.

The studio asks the entry point for what only `report` can render (the JSON of `lint`, `brief`,
`neighbors` and `diff`, and the overlay `render --format svg --built` draws), because `report` is
above `studio` in the layers. It does not depend on `report`; `cli` hands it the functions.

### The page

`src/studio/ui/` is plain ES modules, one stylesheet and `index.html`: no framework, no build step,
no dependency, no inline script. Each file is named in `src/studio/assets.rs`, and `node --test
src/studio/ui/test/` runs the tests of the pure modules (`geom.js`, including the pinch, the level
choice, the label fit, the sheet snaps and the id of a label, `directive.js`, `history.js` and the
diff of `review.js`). The colours are the CSS custom properties of the SVG drawing, with a
dark override.

- **Canvas first.** The map fills the window. A floating toolbar at the top centre has the tools
  (Select `V`, Pan `H` or hold Space, Node `N`, Boundary `B`, Arrow `A`), zoom, fit, undo, redo,
  the finding counts when there are any, and a menu. The menu has the search, the toggles `Test
  edges`, `Planned edges`, `Meters` and `All edges`, and the panes: the outline on the left (`Outline`:
  the boundary tree with a dot per node for its worst finding; `Issues`: findings grouped by kind, a
  click selects the element and flies to it; `Changes` in review mode, which opens by itself), the
  source at the bottom (resizable), and the inspector. The inspector is a small floating panel
  beside the selection; a pin docks it as a column. Fit uses the whole canvas; the drawing moves down clear of the toolbar only when there is slack.
- **Tools.** Double-click empty canvas, or click with the Node tool, adds a node there, inside the
  boundary under the pointer, with an inline editor: typing the label derives the id (kebab-case,
  made unique, and prefixed `n-` when it would be an id Mermaid cannot parse, such as `end` or
  `class`), Enter commits, Esc takes the node back. The Boundary tool drags a rectangle; the
  nodes inside become its members (`add_boundary` and the `move_node`s are one request) and its
  label is edited inline; a rectangle with no node inside adds nothing and says so, since a boundary
  with no node is not drawn. Esc during any drag (a node, an arrow, a boundary rectangle, a box
  selection) cancels it and changes nothing. Zoom steps (`+`, the buttons) add up when pressed
  faster than the animation: each starts from where the running one ends. The Arrow tool, or the handle on a node's edge, rubber-bands to a target
  that snaps (within 32 px) and glows; releasing adds the edge. Dragging a node onto another
  boundary moves it (`move_node`), the boundary glows while dragging, and a drop in its own boundary
  snaps back, since the layout is automatic. Shift-click or a rubber band with the Select tool
  selects several, and Delete removes them in one request. Every change applies at once (the source
  pane applies its text when typing pauses), says what it did in a toast with Undo, and the only
  modal is the confirmation of a delete.
- **Semantic zoom.** The map draws `atlas`, whose geometry is the same at every level, in one group
  that is panned and zoomed. Level L is the deepest level whose depth-L boundaries have a median
  width of about 300 px on screen, and a level opens only after every shallower one has. A level is
  entered above 345 px and left under 255 px (15 % of hysteresis), and changing level crossfades
  over 180 ms. Boundaries of depth up to L are frames, those of depth L + 1 are tiles with their node
  and finding counts and their worst meter, and the arrows are those of the level.
- **Labels.** The name of a box is never hidden: its label, else the part before the colon, else its id,
  at 11 px or more on screen, else the id cut with an ellipsis inside the box, else the id just
  outside the box. Secondary lines (counts, meters) are hidden under 9 px. A node card shows its name.
  From 360 px of card width it shows the meters with names and values, and from 520 px it fetches
  `/api/node/<id>` (kept for the version) and draws its files, interface symbols and packages in
  columns of 11 px text that clips to the card, with `+N more` where they do not fit.
- **Arrows.** Styled as the SVG drawing: solid, dashed for planned, dotted and muted for test, red
  for undeclared, grey for stale, with the count near the target. A count that would overlap a title
  or a stronger count is dropped (the tooltip has it). When more than 40 unmerged arrows are visible
  they are drawn at 12 % opacity and only those of the hovered or selected element are at full
  strength; `All edges` turns that off. The tooltip has the ends, kind, status, count and merged
  members, and with a node card at street level the import sites (`file:line`) of the node data.
- **Selection.** A click on a node, boundary or arrow selects it: the inspector shows it, the source
  lines of its declaration (and its directives) are highlighted, everything outside its neighbourhood
  is dimmed, and the URL hash records it (`#t=TOKEN&sel=node:cli`, `container:id`, `edge:a>b`). Esc
  clears it. The map keeps its view and the selection across a refresh, and an element whose place
  moved slides there.
- **Editing.** Every edit is `POST /api/edit`, one at a time, each on the state the one before it
  answered with. A stale base (409) refreshes the state and says "the contract changed; your edit was
  not applied"; a refused op (422) shows its reason. Hovering a node or tile shows a handle on its right
  edge: dragging it to another node or boundary adds an `implemented` edge (Alt: `planned`).
  Delete or Backspace on a selected edge sends `delete_edge`; on a node it first lists the edges and
  directives that go with it. A double click renames a label (`set_label`). The inspector edits a
  node's label, id (`rename_id`), boundary (`move_node`), budget meters, `map`, `packages` and
  `exports` (`set_directive`, values composed and parsed by `directive.js`), and an edge's kind.
  The right-click menu has rename, rename id, connect, delete, add node here and add boundary here.
  Undo and redo keep a stack of source texts and send `set_source`; a text that does not parse is
  refused and its line is marked in the source pane.
- **Source pane.** The text with line numbers, the lines of the selection highlighted, the parse
  error of the last save or of the file marked with its message. A click on a line selects what is
  declared there. Cmd/Ctrl+S sends `set_source`.
- **Review mode.** A banner across the top has the agent's message, the counts of the change, the
  lint impact ("clears 2 problems · adds 0", by key, in sites like the health pill) and, in the
  `Changes` tab, which findings are cleared and which added, a note, Reject and Accept;
  Accept is disabled, with the reason, when the contract file changed on disk. Added elements glow
  green and changed ones amber (classified from `original_outline` against `outline`; a changed
  directive marks its node); removed ones are chips in the banner and entries of the `Changes` tab,
  which also lists the diff as the server words it. On the phone the tab bar is hidden and the
  Accept and Reject bar is the bottom bar; the banner expands to the change list, and a tap on a
  change flies to it. `review.focus` is selected and flown to on load.
  After a decision the page is replaced by "Accepted" or "Rejected, you can close this tab".
- **Keyboard.** `?` shows the map. `V H N B A` tools, `/` search, `+` and `-` zoom, `F` fit, `Esc`
  back to Select then clear, `Delete` or `Backspace` delete, Cmd/Ctrl+Z undo, Shift+Cmd/Ctrl+Z (or
  Ctrl+Y) redo, `[` the outline, `]` pins the inspector, the backtick the source. Pan with Space or
  the Pan tool, or by scrolling; zoom with Ctrl+wheel or a pinch, about the pointer.
- **Phone.** Under 700 px of width (`@media (max-width: 700px)`, `store.mobile`) the page is made for
  a thumb. The viewport is `width=device-width, initial-scale=1, viewport-fit=cover`, the page is
  `100dvh` and fixed, so it never scrolls, rubber-bands or zooms, and every bar keeps clear of
  `env(safe-area-inset-*)`. The map sits between a solid top row (name, the health pill, a menu with
  the search, the toggles, the tools, the source, undo and redo) and a solid bottom bar (Map, Search,
  Issues, Outline, Undo, the Issues badge in the colour and count of the pill); there are no side panes. The outline, the inspector and the source are
  bottom sheets above the bar, one at a time, at most 85 % of the window tall and never under the
  top row, so the map stays visible above; they rest at a peek (150 px), half or full height and are dragged by their grip,
  where a release goes to the snap nearest to where the velocity was heading and below the peek
  dismisses (`sheetSnaps`, `settleSheet`). Selecting an element opens the inspector at the peek, a
  summary to pull up for the full form, and the view flies to it in the part of the map the sheet
  leaves free. Touch targets are at least 44 px, fields 16 px (iOS does not zoom on focus), and the
  inline editor of a label docks under the top row, clear of the keyboard. Nothing relies on hover:
  `:hover` styles are inside `@media (hover: hover)`, a tap on an arrow shows its tooltip, a tap on
  a node shows its connect handle (with a 24 px hit area), and Connect… is in the long-press menu.
  Gestures are pointer events with every finger tracked by id (`gestures.js`), on an SVG with
  `touch-action: none`: one finger pans, with a fling; two fingers pinch about their midpoint
  (`pinchView`) and carry on as a pan when one lifts; a tap selects (not the touch that lands on a coasting map, which only stops it); a press of 500 ms selects and
  opens the menu (a drag from the finger that pressed closes it, as a tap outside does on a desktop); two taps within 320 ms and 36 px rename what is under them or add a node on empty
  space; a drag that starts on the selected node moves it, anywhere else it pans; with a tool in
  hand (the top row menu), the tool's own drag is used. A tile opens when it is nearly the whole
  width of the screen, not at 300 px. While a finger moves only the transform of the world group
  is set, once per animation frame; the text sizes, the level and the declutter follow 120 ms after
  the view stops changing, so no DOM is rebuilt during a gesture.

## Module map

The contract for this repository is `architecture.mmd`, and `scripts/gate.sh` lints the repository
against it on every commit. Its `%% map` lines say which directory each node owns; there are no
`.arch` files. `cli` is the entry point (`src/cli/`, and `src/lib.rs`, which only declares the
modules). The shared types are three models: `contract` (what the contract says) depends on
nothing, `code` (what was read from the repository) may use `contract`, and `results` (what the
commands answer) may use both. `report`, in its own `output` layer, only renders `results`
types: the lint report, the `brief` and `neighbors` views, the contract diff and the `where`
answer, as text and JSON. `lint` is the check (reconcile, rules, layers, budgets, packages,
facades) and the one scan of a repository (`observe`); `init` writes a first contract. `views`
(`src/views/`) turns what `lint` observed into the read-only views: the `brief` and `neighbors`
view models, the contract `diff` with its file moves, and the data behind `where` (`views::locate`
asks `ownership` what a path is and `lint` which packages a source file uses). `lint` and `init`
are the only modules that combine `diagram`, `ownership` and `imports`. `where`'s result
types (`Located`, `FileKind`, `Owner`, `Rule`, `WhereAnswer`) live in `results`, so `report` renders
them and `cli` never touches `ownership`. `cli` also calls `diagram` directly for `render`, which
reads the contract alone, and with `--built` asks `lint::scan_ownership` for the nodes that own a
file, the one place that scans ownership for a lint, and hands that set to `diagram`. `drawing`
(`src/drawing/`) lays a contract out and writes it as SVG; it depends on `contract` only, and `cli`
fills its overlay from `lint::observe` and `views` for `render --format svg --built`. `studio` serves
the editor of "Studio"; `cli` hands it the JSON renderers of `report` and that overlay, so `studio`
never depends on `report`.

`ownership` picks the mechanism of "One mechanism per repository" in one place, `Mechanism::of`
(maps when the contract has a `%% map` line, `.arch` tags otherwise), and every caller scans,
locates and assigns owners through it. `markup` scans HTML and Svelte for script elements and is used by `ownership` (to tell an HTML
source file from an asset) and by `web`. `imports` is a facade: `%% exports imports` lists the six
names other nodes may use, and the rest of `imports` is compiled for tests only or private.

`src/reading/` holds one directory per layer of reading code (`mod.rs` only declares them):

- `src/reading/imports/` is `imports`: `mod.rs` is the public API and only re-exports. `extract.rs`
  parses a file and records what its language resolves, `language.rs` is the one place that
  dispatches on the language, `collect.rs` reads a whole repository, builds the `Environment`
  (`environment.rs`) and follows re-exports (`reexport.rs`). `file_imports.rs` and `error.rs` are
  the result and error types. `spec.rs` is the table of language entries. The tests that run the
  whole pipeline across languages are in `scenarios/`, with the shared fixtures. A language's own
  pipeline tests sit in its `scenarios/`, which the test edge `languages -->|test| imports` allows:
  test code of a language may drive `imports`, production code may not.
- `src/reading/syntax/` is `syntax`: what no language owns. The shape of a language entry
  (`spec.rs`), the types a resolver receives and answers with (`resolution.rs`), the re-export
  `Table`, the statement flags every language shares, the import queries, globs, string literals
  and repository paths.
- `src/reading/languages/web/`, `python/`, `rust/`, `swift/`, `go/` and `shell/` are one language each, with
  its resolver, its statement rules, its grammar, what it reads from the repository (`tsconfig`,
  `package.json` and Vite for `web`, import roots for Python, `Cargo.toml` and `#[path]` for
  Rust, SwiftPM targets for Swift, `go.mod` modules for Go) and its re-export table. `web/markup.rs` is the part
  that reads Svelte and HTML through `src/markup/`.

A language imports `syntax`, `contract` and `code` and nothing else (`web` also `markup`). It is handed
the repository files and its own part of the `Environment`, and never sees another language.

## Enforcement over instructions

Anything a tool can check is enforced by a tool and kept out of prose (`AGENTS.md`, the skill).
Style and error handling are clippy lints, unordered collections are `disallowed-types`, missing
docs are `missing_docs`, undeclared dependencies are `driftwall lint`. The agent skill carries
only judgment: when to discuss with the user, when to stop and ask. Everything else is a hook or a
command, for example a hook that runs `driftwall lint --format json` after edits.

The repo applies this to itself. `scripts/gate.sh` is the pre-commit hook, `scripts/hooks/guard.py`
blocks agent actions that weaken the gates (pkill, `--no-verify`, pushes, edits to the contract and
lint configuration from a worktree), and `tests/style.rs` requires every plain comment to start
with `why:`. The golden rule is to leave an agent as little room to err as possible.

## Quality bar

- Lints live in `Cargo.toml` `[lints]`. CI runs `cargo clippy --all-targets -- -D warnings`.
- No `unwrap`, `expect`, `panic`, indexing or slicing outside tests. `unsafe_code` is forbidden.
- `thiserror` in the library, `anyhow` only in `src/cli`. Only `src/cli` prints.
- Every collection that reaches output is ordered. Output is byte-identical across runs.
- Real strictness is tests: fixture repos per language, `insta` snapshots for text and JSON
  output, and driftwall linting itself.

## Milestones

1. M1 ownership: walk, `.arch`, ignores, `where`. No parsing.
2. M2 diagram: parser and renderer for the subset above.
3. M3 imports (TS/JS): extraction, relative and index resolution.
4. M4 lint: reconcile, `report`, JSON output, exit codes. Usable end to end here.
5. M5 imports (Python).
6. M6 init: baseline with `--depth` and `--write-tags`.
7. M7 imports (Rust), then driftwall lints itself in CI and the dotted edges turn solid.
8. M8 agent integration: Claude Code skill and hook, `neighbors`, `diff`.
9. M9 release: cargo-dist builds, npm package, GitHub release.
10. M10 designed contracts: `%% map` lines keep the code-to-node mapping in the contract, `init`
    drafts read as a design (boundaries, labels from the code, layer order, cycles), and the
    dogfood projects carry a hand-designed contract whose violations are their real debt.
11. M11 component rules, each one `%%` line per node, checked from the AST like edges:
    - packages: which third-party packages a node may import (only `db` imports `sqlx`), and
      which packages, the standard library included, it may not (done: `%% packages`,
      `%% forbid-packages`, see "Package rules");
    - type-only edges: a node may use another's types but not its runtime code (done: `-->|type|`,
      see "Type edges");
    - test-only edges: production code may not import test helpers (done: `-->|test|`, see
      "Test edges", and per helper with `%% tests: isolated`, see "Test isolation");
    - layer order: a node may use only nodes in lower boundaries, so arrows need not be drawn
      (done: `%% order:`, see "Layer order");
    - no cycles between named nodes or boundaries (done: `%% no-cycles`, see "No cycles");
    - budgets: maximum fan-out or size per node (done: `%% budget`, see "Budgets").
