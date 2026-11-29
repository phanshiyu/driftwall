//! The files of the editor page, embedded in the binary and named one by one.

/// A file the studio serves.
pub struct Asset {
    /// The content type.
    pub content_type: &'static str,
    /// The file.
    pub body: &'static str,
}

const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// The page served at `/` and at `/ui/index.html`.
pub const INDEX: Asset = Asset {
    content_type: HTML,
    body: include_str!("ui/index.html"),
};

const FILES: &[(&str, Asset)] = &[
    ("index.html", INDEX),
    (
        "main.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/main.js"),
        },
    ),
    (
        "api.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/api.js"),
        },
    ),
    (
        "geom.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/geom.js"),
        },
    ),
    (
        "directive.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/directive.js"),
        },
    ),
    (
        "gestures.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/gestures.js"),
        },
    ),
    (
        "mobile.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/mobile.js"),
        },
    ),
    (
        "history.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/history.js"),
        },
    ),
    (
        "review.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/review.js"),
        },
    ),
    (
        "canvas.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/canvas.js"),
        },
    ),
    (
        "items.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/items.js"),
        },
    ),
    (
        "edges.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/edges.js"),
        },
    ),
    (
        "inspector.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/inspector.js"),
        },
    ),
    (
        "navigator.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/navigator.js"),
        },
    ),
    (
        "source.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/source.js"),
        },
    ),
    (
        "widgets.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/widgets.js"),
        },
    ),
    (
        "tools.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/tools.js"),
        },
    ),
    (
        "app.css",
        Asset {
            content_type: CSS,
            body: include_str!("ui/app.css"),
        },
    ),
    (
        "fixes.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/fixes.js"),
        },
    ),
    (
        "palette.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/palette.js"),
        },
    ),
    (
        "icons.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/icons.js"),
        },
    ),
    (
        "chrome.css",
        Asset {
            content_type: CSS,
            body: include_str!("ui/chrome.css"),
        },
    ),
    (
        "layout.js",
        Asset {
            content_type: JS,
            body: include_str!("ui/layout.js"),
        },
    ),
    (
        "tokens.css",
        Asset {
            content_type: CSS,
            body: include_str!("ui/tokens.css"),
        },
    ),
    (
        "canvas.css",
        Asset {
            content_type: CSS,
            body: include_str!("ui/canvas.css"),
        },
    ),
];

/// The file served at `/ui/<name>`, if the list holds it. Nothing outside the list is served, so
/// no path can reach another file.
pub fn find(name: &str) -> Option<&'static Asset> {
    FILES
        .iter()
        .find(|(listed, _)| *listed == name)
        .map(|(_, asset)| asset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_files_are_found_with_their_type_and_others_are_not() {
        assert_eq!(find("main.js").unwrap().content_type, JS);
        assert_eq!(find("app.css").unwrap().content_type, CSS);
        assert!(find("../mod.rs").is_none());
        assert!(find("").is_none());
        assert!(INDEX.body.contains("main.js"));
    }
}
