
const PREFIX: i64 = 20_000;
const CONTAINS: i64 = 10_000;
const SCATTERED: i64 = 5_000;
const FIELD: i64 = 100;

pub fn normalize(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut gap = false;
    for c in value.to_lowercase().chars() {
        if c.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

pub fn score(query: &str, fields: &[&str]) -> Option<i64> {
    let needle = normalize(query);
    if needle.is_empty() {
        return Some(0);
    }
    let tight: String = needle.replace(' ', "");
    let mut best: Option<i64> = None;
    for (n, field) in fields.iter().enumerate() {
        let near = -(n as i64) * FIELD;
        let text = normalize(field);
        let packed: String = text.replace(' ', "");
        let len = text.chars().count().min(200) as i64;
        let hit = if text.starts_with(&needle) || packed.starts_with(&tight) {
            Some(PREFIX + near + 200 - len)
        } else if let Some(at) = text.find(&needle).or_else(|| packed.find(&tight).filter(|_| !tight.is_empty())) {
            Some(CONTAINS + near + 200 - at as i64 * 2 - len)
        } else {
            scattered(&needle, &text).map(|s| (s + near).clamp(1, SCATTERED - 1))
        };
        best = best.max(hit);
    }
    best
}

fn scattered(query: &str, value: &str) -> Option<i64> {
    let needle: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).collect();
    let (mut at, mut score, mut run, mut word) = (0, 0, false, true);
    for c in value.chars() {
        if c == ' ' {
            run = false;
            word = true;
            continue;
        }
        if at < needle.len() && c == needle[at] {
            score += 10 + if run { 12 } else { 0 } + if word { 8 } else { 0 };
            run = true;
            at += 1;
        } else {
            run = false;
            score -= 1;
        }
        word = false;
    }
    (at == needle.len()).then_some(score)
}