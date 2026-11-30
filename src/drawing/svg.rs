//! The SVG writer: one self-contained document from a [`Drawing`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::place::{METER_ROW, NODE_LINE, NODE_PAD_X, NODE_PAD_Y, TITLE_LINE, TITLE_PAD_Y, num};
use super::route::fixed;
use super::{Container, Drawing, DrawnEdge, Meter, NodeBox};

/// Colours as custom properties, light first and dark under the media query and the theme switch.
const STYLE: &str = r#"
:root{--bg:#ffffff;--ink:#1f2328;--muted:#6b7480;--box:#f6f8fa;--box-line:#8c959f;--cont:#eef2f7;--cont-line:#b8c1cc;--layer:#f3f6fa;--layer-alt:#fafbfd;--edge:#47515c;--bad:#cf222e;--warn:#b7791f;--stale:#9aa3ad;--track:#d5dbe2;--fill:#4c7bd9}
@media (prefers-color-scheme:dark){:root:not([data-theme="light"]){--bg:#0d1117;--ink:#e6edf3;--muted:#8b949e;--box:#161b22;--box-line:#59636e;--cont:#10151c;--cont-line:#323b46;--layer:#121821;--layer-alt:#0e131a;--edge:#a3adb8;--bad:#ff7b72;--warn:#e3b341;--stale:#6e7681;--track:#30363d;--fill:#6ea8fe}}
:root[data-theme="dark"]{--bg:#0d1117;--ink:#e6edf3;--muted:#8b949e;--box:#161b22;--box-line:#59636e;--cont:#10151c;--cont-line:#323b46;--layer:#121821;--layer-alt:#0e131a;--edge:#a3adb8;--bad:#ff7b72;--warn:#e3b341;--stale:#6e7681;--track:#30363d;--fill:#6ea8fe}
text{font-family:-apple-system,"Segoe UI",Helvetica,Arial,sans-serif;fill:var(--ink)}
.bg{fill:var(--bg)}
.layer{fill:var(--layer)}
.layer.alt{fill:var(--layer-alt)}
.cont-box{fill:var(--cont);stroke:var(--cont-line);stroke-width:1}
.cont-box.collapsed{fill:var(--box);stroke:var(--box-line);stroke-width:1.5}
.node-box{fill:var(--box);stroke:var(--box-line);stroke-width:1}
.title{font-size:12px;font-weight:600}
.lbl{font-size:13px}
.cnt{font-size:11px;paint-order:stroke;stroke:var(--bg);stroke-width:3px;stroke-linejoin:round}
.badge-box{fill:var(--bad)}
.badge{font-size:10px;font-weight:600;fill:#ffffff}
.track{fill:var(--track)}
.bar{fill:var(--fill)}
.bar.amber{fill:var(--warn)}
.bar.red{fill:var(--bad)}
.edge{fill:none;stroke:var(--edge);stroke-linecap:round}
.edge.k-planned{stroke-dasharray:6 4}
.edge.k-test{stroke:var(--muted);stroke-dasharray:2 3}
.edge.s-open,.edge.s-test-only{stroke:var(--muted)}
.edge.s-planned{stroke-dasharray:6 4}
.edge.s-undeclared{stroke:var(--bad);stroke-dasharray:6 4}
.edge.s-denied{stroke:var(--bad)}
.edge.s-stale{stroke:var(--stale)}
.edge.s-planned-realized{stroke:var(--warn)}
.cross{fill:none;stroke:var(--bad);stroke-width:2;stroke-linecap:round}
.m-ink{fill:var(--edge);stroke:var(--edge)}
.m-muted{fill:var(--muted);stroke:var(--muted)}
.m-bad{fill:var(--bad);stroke:var(--bad)}
.m-warn{fill:var(--warn);stroke:var(--warn)}
.m-stale{fill:var(--stale);stroke:var(--stale)}
.m-open{fill:none;stroke-width:1.5}
"#;

/// Height of a line of notes under a title.
const NOTE_LINE: f64 = 14.0;

/// Escapes text for an XML attribute or text node.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// How an arrow looks: its classes, the colour of its head, and whether the head is open.
struct Look {
    classes: String,
    color: &'static str,
    open: bool,
}

fn look(edge: &DrawnEdge) -> Look {
    let kind = edge.kind.as_deref().unwrap_or("");
    let mut classes = String::from("edge");
    for (word, class) in [("planned", " k-planned"), ("test", " k-test")] {
        if kind.contains(word) {
            classes.push_str(class);
        }
    }
    let status: String = edge
        .status
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let _ = write!(classes, " s-{status}");
    let color = match edge.status.as_str() {
        "undeclared" | "denied" => "bad",
        "stale" => "stale",
        "planned-realized" => "warn",
        "test-only" | "open" => "muted",
        _ if kind.contains("test") => "muted",
        _ => "ink",
    };
    Look {
        classes,
        color,
        open: kind.contains("type"),
    }
}

fn marker_id(color: &str, open: bool) -> String {
    format!("dw-{color}{}", if open { "-open" } else { "" })
}

/// Writes `drawing` as an SVG document. Same drawing, same bytes.
#[must_use]
pub fn svg(drawing: &Drawing) -> String {
    svg_with_notes(drawing, &BTreeMap::new())
}

/// The style of the notes under the title of a box, written only when there are notes.
const NOTE_STYLE: &str = ".note{font-size:11px;fill:var(--muted)}\n";

/// Like [`svg`], with lines of muted text under the title of the collapsed boxes named in `notes`.
pub fn svg_with_notes(drawing: &Drawing, notes: &BTreeMap<String, Vec<String>>) -> String {
    let (w, h) = (fixed(drawing.width), fixed(drawing.height));
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img">"#
    );
    out.push_str("<title>architecture</title>\n<style>");
    out.push_str(STYLE);
    if !notes.is_empty() {
        out.push_str(NOTE_STYLE);
    }
    out.push_str("</style>\n");
    defs(&mut out, drawing);
    let _ = writeln!(
        out,
        r#"<rect class="bg" x="0.0" y="0.0" width="{w}" height="{h}"/>"#
    );
    for (at, layer) in drawing.layers.iter().enumerate() {
        let class = if at % 2 == 0 { "layer" } else { "layer alt" };
        let _ = writeln!(
            out,
            r#"<rect class="{class}" data-layer="{}" x="0.0" y="{}" width="{w}" height="{}"/>"#,
            esc(&layer.boundary),
            fixed(layer.y),
            fixed(layer.h)
        );
    }
    for container in &drawing.containers {
        write_container(&mut out, container, notes.get(&container.id));
    }
    for edge in &drawing.edges {
        write_edge(&mut out, edge);
    }
    for node in &drawing.nodes {
        write_node(&mut out, node);
    }
    for edge in &drawing.edges {
        write_mark(&mut out, edge);
    }
    out.push_str("</svg>\n");
    out
}

/// The arrowheads that some edge uses.
fn defs(out: &mut String, drawing: &Drawing) {
    let used: BTreeSet<(&str, bool)> = drawing
        .edges
        .iter()
        .map(|edge| {
            let look = look(edge);
            (look.color, look.open)
        })
        .collect();
    if used.is_empty() {
        return;
    }
    out.push_str("<defs>\n");
    for (color, open) in used {
        let id = marker_id(color, open);
        let shape = if open {
            format!(r#"<path class="m-{color} m-open" d="M 1 1 L 9 5 L 1 9"/>"#)
        } else {
            format!(r#"<path class="m-{color}" d="M 0 0 L 10 5 L 0 10 z"/>"#)
        };
        let _ = writeln!(
            out,
            r#"<marker id="{id}" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="10" markerHeight="10" markerUnits="userSpaceOnUse" orient="auto">{shape}</marker>"#
        );
    }
    out.push_str("</defs>\n");
}

fn write_container(out: &mut String, c: &Container, notes: Option<&Vec<String>>) {
    let class = if c.collapsed {
        "cont-box collapsed"
    } else {
        "cont-box"
    };
    let _ = write!(
        out,
        r#"<g class="container" data-id="{id}"><title>{id}</title><rect class="{class}" x="{x}" y="{y}" width="{w}" height="{h}" rx="8.0"/>"#,
        id = esc(&c.id),
        x = fixed(c.x),
        y = fixed(c.y),
        w = fixed(c.w),
        h = fixed(c.h),
    );
    let extra = notes.map_or(&[][..], Vec::as_slice);
    let block = num(c.lines.len()) * TITLE_LINE + num(extra.len()) * NOTE_LINE;
    for (at, line) in c.lines.iter().enumerate() {
        let top = if c.collapsed {
            (c.h - block) / 2.0
        } else {
            TITLE_PAD_Y
        };
        let y = c.y + top + num(at) * TITLE_LINE + 11.0;
        let (x, anchor) = if c.collapsed {
            (c.x + c.w / 2.0, "middle")
        } else {
            (c.x + 12.0, "start")
        };
        let _ = write!(
            out,
            r#"<text class="title" x="{}" y="{}" text-anchor="{anchor}">{}</text>"#,
            fixed(x),
            fixed(y),
            esc(line)
        );
    }
    let below = c.y + (c.h - block) / 2.0 + num(c.lines.len()) * TITLE_LINE;
    for (at, line) in extra.iter().enumerate() {
        let _ = write!(
            out,
            r#"<text class="note" x="{}" y="{}" text-anchor="middle">{}</text>"#,
            fixed(c.x + c.w / 2.0),
            fixed(below + num(at) * NOTE_LINE + 10.0),
            esc(line)
        );
    }
    out.push_str("</g>\n");
}

fn write_edge(out: &mut String, edge: &DrawnEdge) {
    let look = look(edge);
    let id = marker_id(look.color, look.open);
    let kind = edge.kind.as_deref().unwrap_or("undeclared");
    let _ = writeln!(
        out,
        r#"<path class="{}" d="{}" stroke-width="{}" marker-end="url(#{id})" data-from="{from}" data-to="{to}"><title>{from} to {to}: {kind}, {status}, {count} site(s)</title></path>"#,
        look.classes,
        edge.d,
        fixed(edge.stroke_width),
        from = esc(&edge.from),
        to = esc(&edge.to),
        kind = esc(kind),
        status = esc(&edge.status),
        count = edge.count,
    );
}

/// The count of an arrow with more than one site, and the cross of a denied one. The count is
/// centred on the line (its halo cuts the line), so it stays as far from a node as the line is.
fn write_mark(out: &mut String, edge: &DrawnEdge) {
    let (x, y) = (edge.label.x, edge.label.y);
    if edge.status == "denied" {
        let _ = writeln!(
            out,
            r#"<path class="cross" d="M {} {} L {} {} M {} {} L {} {}"/>"#,
            fixed(x - 4.0),
            fixed(y - 4.0),
            fixed(x + 4.0),
            fixed(y + 4.0),
            fixed(x - 4.0),
            fixed(y + 4.0),
            fixed(x + 4.0),
            fixed(y - 4.0)
        );
    }
    if edge.count > 1 {
        let _ = writeln!(
            out,
            r#"<text class="cnt" x="{}" y="{}" text-anchor="middle">{}</text>"#,
            fixed(x),
            fixed(y + 4.0),
            edge.count
        );
    }
}

fn write_node(out: &mut String, n: &NodeBox) {
    let mut tip = format!("{}: {} file(s)", n.id, n.files);
    for meter in &n.meters {
        let _ = write!(tip, "; {} {}/{}", meter.name, meter.actual, meter.limit);
    }
    if n.findings > 0 {
        let _ = write!(tip, "; {} finding(s)", n.findings);
    }
    let _ = write!(
        out,
        r#"<g class="node" data-id="{id}"><title>{tip}</title><rect class="node-box" x="{x}" y="{y}" width="{w}" height="{h}" rx="6.0"/>"#,
        id = esc(&n.id),
        tip = esc(&tip),
        x = fixed(n.x),
        y = fixed(n.y),
        w = fixed(n.w),
        h = fixed(n.h),
    );
    for (at, line) in n.lines.iter().enumerate() {
        let _ = write!(
            out,
            r#"<text class="lbl" x="{}" y="{}" text-anchor="middle">{}</text>"#,
            fixed(n.x + n.w / 2.0),
            fixed(n.y + NODE_PAD_Y + num(at) * NODE_LINE + 12.0),
            esc(line)
        );
    }
    let bars_top = n.y + NODE_PAD_Y + num(n.lines.len()) * NODE_LINE + 3.0;
    for (at, meter) in n.meters.iter().enumerate() {
        write_meter(out, n, meter, bars_top + num(at) * METER_ROW);
    }
    if n.findings > 0 {
        write_badge(out, n);
    }
    out.push_str("</g>\n");
}

/// A bar: the share of the limit used, amber from 85 %, red over the limit.
fn write_meter(out: &mut String, n: &NodeBox, meter: &Meter, y: f64) {
    let track = n.w - 2.0 * NODE_PAD_X;
    let used = num(meter.actual);
    let limit = num(meter.limit);
    let (share, class) = if meter.actual > meter.limit {
        (1.0, "bar red")
    } else if meter.limit == 0 {
        (0.0, "bar")
    } else if used >= limit * 0.85 {
        (used / limit, "bar amber")
    } else {
        (used / limit, "bar")
    };
    let _ = write!(
        out,
        r#"<rect class="track" x="{x}" y="{y}" width="{w}" height="4.0" rx="2.0"/><rect class="{class}" x="{x}" y="{y}" width="{f}" height="4.0" rx="2.0"><title>{name} {actual}/{limit}</title></rect>"#,
        x = fixed(n.x + NODE_PAD_X),
        y = fixed(y),
        w = fixed(track),
        f = fixed(track * share),
        name = esc(&meter.name),
        actual = meter.actual,
        limit = meter.limit,
    );
}

/// The count of findings, a red pill on the top right corner.
fn write_badge(out: &mut String, n: &NodeBox) {
    let text = if n.findings > 99 {
        "99+".to_owned()
    } else {
        n.findings.to_string()
    };
    let w = (num(text.len()) * 6.0 + 8.0).max(14.0);
    let _ = write!(
        out,
        r#"<rect class="badge-box" x="{}" y="{}" width="{}" height="14.0" rx="7.0"/><text class="badge" x="{}" y="{}" text-anchor="middle">{}</text>"#,
        fixed(n.x + n.w - w + 4.0),
        fixed(n.y - 7.0),
        fixed(w),
        fixed(n.x + n.w - w / 2.0 + 4.0),
        fixed(n.y + 3.5),
        esc(&text)
    );
}
