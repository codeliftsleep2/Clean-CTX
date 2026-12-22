//! Depth-, delimiter-, string-, and comment-aware scanning primitives.

/// Split into trimmed, non-empty top-level segments, respecting strings and nested groups.
pub fn split_top_level(text: &str, delim: char) -> Vec<String> {
    let parts = split_top_level_borrowed(text, delim);
    parts.into_iter().map(str::to_owned).collect()
}

pub(crate) fn split_top_level_borrowed(text: &str, delim: char) -> Vec<&str> {
    split_top_level_impl(text, delim, false)
}
/// Retain interior empty segments for positional selection.
pub(crate) fn split_top_level_slots(text: &str, delim: char) -> Vec<&str> {
    split_top_level_impl(text, delim, true)
}

fn split_top_level_impl(text: &str, delim: char, retain_empty: bool) -> Vec<&str> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    let mut depth: i32 = 0;
    let mut chars = text.char_indices().peekable();

    while let Some((i, c)) = chars.next() {
        match c {
            '(' | '[' | '{' if depth >= 0 => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            '\'' => {
                skip_string(&mut chars, i, '\'');
            }
            '"' => {
                skip_string(&mut chars, i, '"');
            }
            '`' => {
                skip_template(&mut chars, i);
            }
            c if c == delim && depth == 0 => {
                let segment = text[start..i].trim();
                if retain_empty || !segment.is_empty() {
                    segments.push(segment);
                }
                start = i + delim.len_utf8();
            }
            _ => {}
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        segments.push(tail);
    }
    segments
}

/// Find the matching closing bracket for the bracket at `text[open_idx..]`.
/// `open` must be `(`, `[`, or `{` and is the first char of `text`.
///
/// Returns the matching bracket's byte index, or `None` if unbalanced.
/// String-aware: parens/brackets inside string literals or template
/// interpolations are ignored. Escaped quotes are handled.
pub fn find_matching_brace(text: &str, open: char) -> Option<usize> {
    let (close, other_open, other_close) = match open {
        '(' => (')', '[', ']'),
        '[' => (']', '(', ')'),
        '{' => ('}', '(', ')'),
        _ => return None,
    };
    let mut depth: i32 = 0;
    let mut chars = text.char_indices().peekable();
    let mut in_string: Option<(char, bool)> = None; // (quote, is_template_with_interp)
    let mut interp_depth: i32 = 0;

    while let Some((i, c)) = chars.next() {
        if let Some((quote, is_template)) = in_string {
            if is_template && interp_depth > 0 {
                // inside ${...} interpolation — treat like code
                match c {
                    '{' => interp_depth += 1,
                    '}' => {
                        interp_depth -= 1;
                        if interp_depth == 0 {
                            in_string = Some(('`', true));
                        }
                    }
                    _ => {
                        if c == quote {
                            in_string = Some(('`', true));
                        }
                    }
                }
            } else if c == '\\' {
                chars.next(); // skip escaped char
            } else if c == quote {
                in_string = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                in_string = Some((c, c == '`'));
            }
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            c if c == other_open => depth += 1,
            c if c == other_close => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Find the first occurrence of `open` at bracket-depth zero, scanning
/// forward from byte index `start`.
///
/// `open` must be `(`, `[`, or `{`. Only the given bracket pair contributes
/// to depth (matching the original per-layer `find_class_body_open`
/// semantics — parens/brackets of other kinds do not affect the scan).
///
/// Returns the absolute byte index (relative to `text`) of the first
/// depth-zero `open`, or `None` if none is found.
///
/// String-aware: brackets inside string literals or template interpolations
/// are ignored. Escaped quotes are handled.
pub fn find_first_top_level(text: &str, open: char, start: usize) -> Option<usize> {
    let close = match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => return None,
    };
    let mut depth: i32 = 0;
    let mut chars = text[start..].char_indices().peekable();
    let mut in_string: Option<(char, bool)> = None;
    let mut interp_depth: i32 = 0;

    while let Some((rel, c)) = chars.next() {
        let i = start + rel;
        if let Some((quote, is_template)) = in_string {
            if is_template && interp_depth > 0 {
                // inside ${...} interpolation — treat like code
                match c {
                    '{' => interp_depth += 1,
                    '}' => {
                        interp_depth -= 1;
                        if interp_depth == 0 {
                            in_string = Some(('`', true));
                        }
                    }
                    _ => {
                        if c == quote {
                            in_string = Some(('`', true));
                        }
                    }
                }
            } else if c == '\\' {
                chars.next(); // skip escaped char
            } else if c == quote {
                in_string = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                in_string = Some((c, c == '`'));
            }
            c if c == open => {
                if depth == 0 {
                    return Some(i);
                }
                depth += 1;
            }
            c if c == close => {
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/// Find the enclosing `{` for the position at byte index `pos` in `source`.
///
/// Scans backward from `pos`, skipping over string literals / template
/// interpolations (determined via a forward pre-pass that records per-char
/// in-string state). Returns the byte index of the matching `{`.
pub fn find_enclosing_brace(source: &str, pos: usize) -> Option<usize> {
    // Forward pass: record per-char in-string state so the backward scan
    // doesn't confuse braces inside strings/templates.
    let mut in_string_at = vec![false; source.len()];
    let mut chars = source.char_indices().peekable();
    let mut in_string: Option<(char, bool)> = None;
    let mut interp_depth: i32 = 0;

    while let Some((i, c)) = chars.next() {
        if let Some((quote, is_template)) = in_string {
            in_string_at[i] = true;
            if is_template && interp_depth > 0 {
                match c {
                    '{' => interp_depth += 1,
                    '}' => {
                        interp_depth -= 1;
                        if interp_depth == 0 {
                            in_string = Some(('`', true));
                        }
                    }
                    _ => {
                        if c == quote {
                            in_string = Some(('`', true));
                        }
                    }
                }
            } else if c == '\\' {
                if let Some((j, _)) = chars.next() {
                    in_string_at[j] = true;
                }
            } else if c == quote {
                in_string = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                in_string = Some((c, c == '`'));
            }
            _ => {}
        }
    }

    // Backward scan for enclosing `{`.
    // Only brace-characters that are NOT in-string count.
    // Also skip a `(` or `[` if we hit one at the same nesting level,
    // since a `{` inside call arguments belongs to the function body.
    let mut depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    let mut bunker: i32 = 0;

    let bytes = source.as_bytes();
    let mut i = pos.saturating_sub(1);
    while i > 0 {
        let c = bytes[i] as char;
        if !in_string_at[i] {
            match c {
                '}' => depth += 1,
                '{' if depth == 0 && paren_depth == 0 && bunker == 0 => return Some(i),
                '{' if depth > 0 => depth -= 1,
                '{' => {}
                ')' => paren_depth += 1,
                '(' if paren_depth > 0 => paren_depth -= 1,
                ']' => bunker += 1,
                '[' if bunker > 0 => bunker -= 1,
                _ => {}
            }
        }
        i -= 1;
    }
    None
}

/// Extract the value of `key` from a JS object literal `obj`.
///
/// Handles quoted keys (`"path"`, `'path'`), escaped quotes in the value,
/// and nested object literals / arrays / template literals in the value.
pub fn extract_quoted_value<'a>(obj: &'a str, key: &str) -> Option<&'a str> {
    // Match `key` or `"key"` or `'key'` followed by `:`.
    // `find_map` over the three key forms avoids a nested `if let` in a
    // loop body (clippy::collapsible_match).
    ["", "\"", "'"].iter().find_map(|q| {
        let pat = format!("{}{}:", q, key);
        let idx = obj.find(&pat)?;
        let rest = obj[idx + pat.len()..].trim_start();
        if let Some(value) = rest.strip_prefix('"') {
            read_quoted(value, '"')
        } else if let Some(value) = rest.strip_prefix('\'') {
            read_quoted(value, '\'')
        } else {
            // Object-literal shorthand: `path` (no value)
            None
        }
    })
}

/// Read a quoted string starting immediately after the opening quote char.
/// Returns the raw content (without surrounding quotes), handling escapes.
fn read_quoted(text: &str, quote: char) -> Option<&str> {
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            chars.next();
            continue;
        }
        if c == quote {
            return Some(&text[..i]);
        }
    }
    None
}

/// Skip a single-quoted or double-quoted string body in a `Peekable` char
/// iterator. `open_idx` is the index of the opening quote char (already
/// consumed by the caller). Handles `\` escapes.
pub fn skip_string<I>(chars: &mut std::iter::Peekable<I>, open_idx: usize, quote: char)
where
    I: Iterator<Item = (usize, char)>,
{
    let _ = open_idx;
    while let Some(&(_, c)) = chars.peek() {
        chars.next();
        if c == '\\' {
            chars.next();
        } else if c == quote {
            break;
        }
    }
}

/// Skip a template-literal body in a `Peekable` char iterator.
/// `open_idx` is the index of the opening backtick char (already consumed
/// by the caller). Handles `\` escapes and `${...}` interpolation.
pub fn skip_template<I>(chars: &mut std::iter::Peekable<I>, open_idx: usize)
where
    I: Iterator<Item = (usize, char)> + Clone,
{
    let _ = open_idx;
    while let Some(&(_, c)) = chars.peek() {
        chars.next();
        if c == '\\' {
            chars.next();
        } else if c == '`' {
            break;
        } else if c == '$' {
            // Peek for `{`
            let mut peeked = chars.clone();
            if let Some((_, '{')) = peeked.next() {
                chars.next(); // consume `{`
                // Skip interpolation body tracking braces
                let mut depth = 1i32;
                while let Some(&(_, ic)) = chars.peek() {
                    chars.next();
                    match ic {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        '\\' => {
                            chars.next();
                        }
                        '\'' | '"' | '`' => {
                            skip_string_or_template(chars, ic);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Skip a nested string or template inside `${...}` interpolation,
/// recursively invoking template handling.
fn skip_string_or_template<I>(chars: &mut std::iter::Peekable<I>, quote: char)
where
    I: Iterator<Item = (usize, char)> + Clone,
{
    match quote {
        '\'' | '"' => {
            while let Some(&(_, c)) = chars.peek() {
                chars.next();
                if c == '\\' {
                    chars.next();
                } else if c == quote {
                    break;
                }
            }
        }
        '`' => {
            // Template interpolation with its own ${...}
            while let Some(&(_, c)) = chars.peek() {
                chars.next();
                if c == '\\' {
                    chars.next();
                } else if c == '`' {
                    break;
                } else if c == '$' {
                    let mut peeked = chars.clone();
                    if let Some((_, '{')) = peeked.next() {
                        chars.next();
                        let mut depth = 1i32;
                        while let Some(&(_, ic)) = chars.peek() {
                            chars.next();
                            match ic {
                                '{' => depth += 1,
                                '}' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                                '\\' => {
                                    chars.next();
                                }
                                '\'' | '"' | '`' => {
                                    skip_string_or_template(chars, ic);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// Collect a balanced call body starting immediately after the opening `(`.
/// `text` must be the slice starting at the char AFTER the `(`.
///
/// Returns `(body, end_offset)` where `body` is the raw slice (untrimmed)
/// and `end_offset` is the byte offset (relative to `text`) **just past**
/// the closing `)`. Callers MUST advance their scan position by `end_offset`
/// (NOT `body.len()`) to skip the whole call including its close paren.
///
/// String-aware: parens inside strings, template literals, comments and
/// regex literals are ignored. Handles nested parens/braces/brackets.
///
/// # Contract
/// The returned `end_offset` is the offset a caller should add to its
/// "after the opening paren" position to land just past the matching `)`.
/// For an unbalanced body, `end_offset == text.len()` and `body == text`.
pub fn collect_call_body(text: &str) -> (String, usize) {
    let (body, end) = borrow_call_body(text);
    (body.to_owned(), end)
}

fn borrow_call_body(text: &str) -> (&str, usize) {
    let mut depth: i32 = 0;
    let mut chars = text.char_indices().peekable();
    let mut in_string: Option<(char, bool)> = None;
    let mut interp_depth: i32 = 0;

    while let Some((i, c)) = chars.next() {
        if let Some((quote, is_template)) = in_string {
            if is_template && interp_depth > 0 {
                // Inside `${...}` interpolation — treat like code
                match c {
                    '{' => interp_depth += 1,
                    '}' => {
                        interp_depth -= 1;
                        if interp_depth == 0 {
                            in_string = Some(('`', true));
                        }
                    }
                    _ => {
                        if c == quote {
                            in_string = Some(('`', true));
                        }
                    }
                }
            } else if c == '\\' {
                chars.next();
            } else if c == quote {
                in_string = None;
            }
            continue;
        }
        match c {
            '\'' | '"' | '`' => {
                in_string = Some((c, c == '`'));
            }
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    // `i` is the char index of `)`; `i + 1` is the byte
                    // offset just past it (the close paren is always 1 byte).
                    return (&text[..i], i + 1);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    // Unbalanced — return everything.
    (text, text.len())
}

/// Collect a balanced call expression starting at the `(` at byte index
/// `open_paren` in `text`.
///
/// Returns `(consumed, arg)` where:
/// - `consumed` is the number of bytes from `open_paren` **just past** the
///   matching `)` (so `open_paren + consumed` lands after the close paren)
/// - `arg` is the raw inner content (between the parens, untrimmed)
///
/// Returns `None` if the call is unterminated (no matching `)`).
///
/// This is a thin adapter over [`collect_call_body`] — the single source of
/// truth for bracket-depth + string-literal awareness. It exists so callers
/// that already hold the index of the `(` (rather than a slice starting after
/// it) can use the same primitive without re-implementing the scanner.
pub fn consume_call_expression(text: &str, open_paren: usize) -> Option<(usize, String)> {
    let (consumed, argument) = borrow_call_expression(text, open_paren)?;
    Some((consumed, argument.to_owned()))
}

/// Borrow the written arguments using the same scanner as the owned adapter.
pub(crate) fn borrow_call_expression(text: &str, open_paren: usize) -> Option<(usize, &str)> {
    let after = text.get(open_paren + 1..)?;
    let (arg, end_offset) = borrow_call_body(after);
    // Distinguish a genuinely terminated call from an unbalanced one:
    // `collect_call_body` returns the whole remainder when unbalanced,
    // which is indistinguishable from a balanced call whose `)` is the
    // last char (e.g. `()` → after = ")", end_offset = 1). So verify
    // the scan actually stopped at a real `)`.
    if end_offset == 0 || after.as_bytes()[end_offset - 1] != b')' {
        return None;
    }
    // `end_offset` is relative to `after` (the slice starting after `(`).
    // The consumed length from `open_paren` is `1 (the `(`) + end_offset`.
    Some((1 + end_offset, arg))
}

/// Returns `true` if byte index `pos` in `source` lies inside a comment
/// (`//` line comment or `/* */` block comment) or a string/template
/// literal.
///
/// Used by the meta-layer extractors to reject pattern matches that occur
/// inside comments or strings — the defect class where a global
/// `.find(pattern)` scan picks up phantom artifacts (e.g. a `path:` key
/// inside a trailing `// path: 'x'` comment, or a `combineLatest(` inside
/// a string literal). Round-11 audit.
///
/// `pos` must be a valid byte index into `source` (i.e. `pos <= source.len()`).
/// The opening quote/comment marker itself is NOT considered "inside" —
/// only characters after it are.
pub fn is_inside_comment_or_string(source: &str, pos: usize) -> bool {
    #[cfg(test)]
    super::scan_metrics::record_legacy_membership_call();

    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut in_string: Option<(char, bool)> = None; // (quote, is_template)
    let mut interp_depth: i32 = 0;

    while i < pos && i < bytes.len() {
        let c = bytes[i] as char;
        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if c == '*' && i + 1 < bytes.len() && bytes[i + 1] as char == '/' {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some((quote, is_template)) = in_string {
            if is_template && interp_depth > 0 {
                // Inside `${...}` interpolation — treat like code.
                match c {
                    '{' => interp_depth += 1,
                    '}' => {
                        interp_depth -= 1;
                        if interp_depth == 0 {
                            in_string = Some(('`', true));
                        }
                    }
                    _ => {
                        if c == quote {
                            in_string = Some(('`', true));
                        }
                    }
                }
            } else if c == '\\' {
                i += 2; // skip escaped char
                continue;
            } else if c == quote {
                in_string = None;
            }
            i += 1;
            continue;
        }
        match c {
            '/' if i + 1 < bytes.len() && bytes[i + 1] as char == '/' => {
                in_line_comment = true;
                i += 2;
                continue;
            }
            '/' if i + 1 < bytes.len() && bytes[i + 1] as char == '*' => {
                in_block_comment = true;
                i += 2;
                continue;
            }
            '\'' | '"' | '`' => {
                in_string = Some((c, c == '`'));
            }
            _ => {}
        }
        i += 1;
    }
    in_line_comment || in_block_comment || in_string.is_some()
}
