
use crate::t;

pub fn language_name(tag: &str) -> String {
    if let Some(name) = find(t!("intl.names.dialects"), tag) {
        return name.to_owned();
    }
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or(tag);
    let Some(base) = find(t!("intl.names.languages"), language) else { return tag.to_owned() };
    let subs: Vec<&str> = parts
        .map(|part| {
            let table = if is_script(part) { t!("intl.names.scripts") } else { t!("intl.names.regions") };
            find(table, part).unwrap_or(part)
        })
        .collect();
    let pattern = match subs.len() {
        0 => return base.to_owned(),
        1 => t!("intl.names.pattern"),
        2 => t!("intl.names.patternScript"),
        _ => return tag.to_owned(),
    };
    std::iter::once(base).chain(subs).enumerate().fold(pattern.to_owned(), |text, (i, part)| text.replace(&format!("{{{{{i}}}}}"), part))
}

fn find(table: &'static str, code: &str) -> Option<&'static str> {
    table.lines().find_map(|line| line.split_once('\t').filter(|(c, _)| *c == code).map(|(_, name)| name))
}

fn is_script(part: &str) -> bool {
    part.len() == 4 && part.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && part.chars().skip(1).all(|c| c.is_ascii_lowercase())
}