//! Single-line editing with a movable cursor, counted in characters.

/// `cursor` may be past the end (for example usize::MAX), which means "at the end".
pub fn edit(text: &mut String, cursor: &mut usize, key: &str, typed: Option<&str>, ctrl: bool, clipboard: Option<String>) {
    let mut chars: Vec<char> = text.chars().collect();
    let mut at = (*cursor).min(chars.len());
    let insert = match key {
        "left" => { at = at.saturating_sub(1); None }
        "right" => { at = (at + 1).min(chars.len()); None }
        "home" => { at = 0; None }
        "end" => { at = chars.len(); None }
        "delete" => { if at < chars.len() { chars.remove(at); } None }
        "backspace" if ctrl => { chars.drain(..at); at = 0; None }
        "backspace" => { if at > 0 { at -= 1; chars.remove(at); } None }
        "v" if ctrl => clipboard.map(|c| c.lines().next().unwrap_or("").to_string()),
        _ => typed.map(String::from),
    };
    for c in insert.iter().flat_map(|s| s.chars()).filter(|c| !c.is_control()) {
        chars.insert(at, c);
        at += 1;
    }
    *text = chars.into_iter().collect();
    *cursor = at;
}

/// The text with the cursor drawn in it. Masked text shows only stars.
pub fn shown(text: &str, cursor: usize, mask: bool) -> String {
    let mut chars: Vec<char> = if mask { vec!['*'; text.chars().count()] } else { text.chars().collect() };
    chars.insert(cursor.min(chars.len()), '|');
    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_at_the_cursor() {
        let (mut t, mut c) = (String::from("Yeralt"), usize::MAX);
        edit(&mut t, &mut c, "i", Some("ı"), false, None);
        edit(&mut t, &mut c, "home", None, false, None);
        edit(&mut t, &mut c, "delete", None, false, None);
        edit(&mut t, &mut c, "y", Some("Y"), false, None);
        assert_eq!((t.as_str(), c), ("Yeraltı", 1));
        assert_eq!(shown(&t, c, false), "Y|eraltı");
        assert_eq!(shown("ab", 9, true), "**|");
        edit(&mut t, &mut c, "end", None, false, None);
        edit(&mut t, &mut c, "backspace", None, true, None);
        edit(&mut t, &mut c, "v", None, true, Some("two\nlines".into()));
        assert_eq!(t, "two");
    }
}
