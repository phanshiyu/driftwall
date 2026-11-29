//! A tiny XML well-formedness check for the SVG the tests read: balanced and properly nested tags,
//! quoted attributes, only the five named entities and numeric references, one root, and no raw
//! `<` or `&` in text or attribute values.

/// `Ok` when `text` is a well-formed XML document of elements, comments and text.
pub fn well_formed(text: &str) -> Result<(), String> {
    let mut stack: Vec<String> = Vec::new();
    let mut roots = 0;
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        check_text(rest.get(..at).unwrap_or(""))?;
        rest = rest.get(at..).unwrap_or("");
        if let Some(after) = rest.strip_prefix("<!--") {
            let end = after.find("-->").ok_or("unclosed comment")?;
            rest = after.get(end + 3..).unwrap_or("");
            continue;
        }
        let end = tag_end(rest).ok_or("unclosed tag")?;
        let tag = rest.get(1..end).unwrap_or("");
        rest = rest.get(end + 1..).unwrap_or("");
        if let Some(name) = tag.strip_prefix('/') {
            let open = stack.pop().ok_or("closing tag with nothing open")?;
            if open != name.trim() {
                return Err(format!("`{open}` closed by `{name}`"));
            }
            continue;
        }
        if tag.starts_with('?') {
            continue;
        }
        let (name, empty) = element(tag)?;
        if stack.is_empty() {
            roots += 1;
        }
        if !empty {
            stack.push(name);
        }
    }
    check_text(rest)?;
    if !stack.is_empty() {
        return Err(format!("unclosed: {stack:?}"));
    }
    if roots == 1 {
        Ok(())
    } else {
        Err(format!("{roots} root elements"))
    }
}

/// The index of the `>` that closes the tag at the start of `text`, quotes respected.
fn tag_end(text: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(open), c) if c == open => quote = None,
            (None, '>') => return Some(at),
            _ => {}
        }
    }
    None
}

/// The name of an opening tag, and whether it closes itself; checks the attributes.
fn element(tag: &str) -> Result<(String, bool), String> {
    let empty = tag.ends_with('/');
    let body = tag.strip_suffix('/').unwrap_or(tag);
    let name: String = body.chars().take_while(|c| !c.is_whitespace()).collect();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":-_".contains(c))
    {
        return Err(format!("bad tag name in `<{tag}>`"));
    }
    let mut attrs = body.get(name.len()..).unwrap_or("").trim_start();
    while !attrs.is_empty() {
        let (key, after) = attrs
            .split_once('=')
            .ok_or_else(|| format!("attribute without value in `<{tag}>`"))?;
        if key.trim().is_empty() || key.trim().contains(char::is_whitespace) {
            return Err(format!("bad attribute name `{key}`"));
        }
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
        let quote = quote.ok_or_else(|| format!("unquoted attribute `{key}`"))?;
        let value_and_rest = after.get(1..).unwrap_or("");
        let close = value_and_rest.find(quote).ok_or("unclosed attribute")?;
        let value = value_and_rest.get(..close).unwrap_or("");
        if value.contains('<') {
            return Err(format!("raw `<` in attribute `{key}`"));
        }
        check_text(value)?;
        attrs = value_and_rest.get(close + 1..).unwrap_or("").trim_start();
    }
    Ok((name, empty))
}

/// Text with no raw `&` outside an entity.
fn check_text(text: &str) -> Result<(), String> {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let after = rest.get(at + 1..).unwrap_or("");
        let end = after.find(';').ok_or("`&` without `;`")?;
        let name = after.get(..end).unwrap_or("");
        let numeric = name
            .strip_prefix('#')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_hexdigit() || c == 'x'));
        if !numeric && !["amp", "lt", "gt", "quot", "apos"].contains(&name) {
            return Err(format!("unknown entity `&{name};`"));
        }
        rest = after.get(end + 1..).unwrap_or("");
    }
    Ok(())
}
