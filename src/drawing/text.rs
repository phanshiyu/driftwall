//! Text measurement and wrapping with a fixed width table, so layout needs no font and no browser.

/// Advance widths of the printable ASCII characters (space to `~`) in Helvetica, per 1000 em.
const ADVANCE: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// How much wider bold text is than regular text, as a factor.
const BOLD: f64 = 1.07;

/// The advance of `c` in em: its Helvetica width for printable ASCII, 1 em for anything else.
fn advance(c: char) -> f64 {
    let code = u32::from(c);
    let width = code
        .checked_sub(32)
        .and_then(|offset| usize::try_from(offset).ok())
        .and_then(|offset| ADVANCE.get(offset));
    width.map_or(1.0, |units| f64::from(*units) / 1000.0)
}

/// The width in px of `text` at `size` px, bold or regular.
pub fn width(text: &str, size: f64, bold: bool) -> f64 {
    let em: f64 = text.chars().map(advance).sum();
    em * size * if bold { BOLD } else { 1.0 }
}

/// `text` with every control character, and every character XML 1.0 cannot hold, a space and every
/// run of white space one space.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` wrapped into lines no wider than `max` px: at spaces, and inside a word that is wider
/// than a line. Always at least one line.
pub fn wrap(text: &str, size: f64, bold: bool, max: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in clean(text).split(' ').filter(|word| !word.is_empty()) {
        if width(word, size, bold) > max {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            break_word(word, size, bold, max, &mut lines, &mut line);
            continue;
        }
        let joined = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || width(&joined, size, bold) <= max {
            line = joined;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// Cuts a word wider than `max` into pieces that fit; the last piece stays open in `line`.
fn break_word(
    word: &str,
    size: f64,
    bold: bool,
    max: f64,
    lines: &mut Vec<String>,
    line: &mut String,
) {
    for c in word.chars() {
        let mut grown = line.clone();
        grown.push(c);
        if !line.is_empty() && width(&grown, size, bold) > max {
            lines.push(std::mem::take(line));
        }
        line.push(c);
    }
}

/// The width of the widest line.
pub fn widest(lines: &[String], size: f64, bold: bool) -> f64 {
    lines
        .iter()
        .map(|line| width(line, size, bold))
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_uses_the_table_and_the_rest_one_em() {
        assert!((width("i", 10.0, false) - 2.22).abs() < 1e-9);
        assert!((width("é", 10.0, false) - 10.0).abs() < 1e-9);
        assert!(width("ab", 10.0, true) > width("ab", 10.0, false));
    }

    #[test]
    fn characters_xml_cannot_hold_become_spaces() {
        // why: U+FFFE and U+FFFF are not control characters, and no XML 1.0 document can contain them.
        assert_eq!(clean("a\u{ffff}b\u{fffe}c\u{b}d\u{85}e"), "a b c d e");
        assert_eq!(wrap("t\u{ffff}", 13.0, false, 200.0), vec!["t".to_owned()]);
    }

    #[test]
    fn wrap_breaks_at_spaces_and_inside_long_words() {
        let lines = wrap("alpha beta gamma delta", 13.0, false, 60.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| width(l, 13.0, false) <= 60.0));
        let long = wrap(&"w".repeat(40), 13.0, false, 100.0);
        assert!(long.len() > 1);
        assert!(long.iter().all(|l| width(l, 13.0, false) <= 100.0));
        assert_eq!(wrap("", 13.0, false, 100.0), vec![String::new()]);
    }
}
