
pub const SEPARATORS: [char; 2] = ['/', '\\'];

pub fn basename(path: &str) -> &str {
    let path = trim(path);
    let root = root_len(path);
    if path.len() <= root {
        return if unc(path) { path[2..].rsplit(SEPARATORS).next().unwrap_or(path) } else { path };
    }
    path[root..].rsplit(SEPARATORS).next().unwrap_or(path)
}

const VIDEO_EXTENSIONS: [&str; 6] = ["mp4", "m4v", "webm", "mov", "ogv", "mkv"];

pub fn is_video(path: &str) -> bool {
    basename(path).rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty() && VIDEO_EXTENSIONS.iter().any(|e| extension.eq_ignore_ascii_case(e))
    })
}

pub fn mentions_video(source: &str) -> bool {
    source.match_indices('.').any(|(pos, _)| {
        let tail = &source.as_bytes()[pos + 1..];
        VIDEO_EXTENSIONS.iter().any(|e| tail.get(..e.len()).is_some_and(|t| t.eq_ignore_ascii_case(e.as_bytes())))
    })
}

pub fn parent(path: &str) -> &str {
    let path = trim(path);
    let root = root_len(path);
    if path.len() <= root {
        return "";
    }
    match path[root..].rfind(SEPARATORS) {
        Some(i) => trim(&path[..root + i]),
        None => &path[..root],
    }
}

pub fn split(path: &str) -> (&str, &str) {
    let trimmed = trim(path);
    let name = basename(path);
    (&trimmed[..trimmed.len() - name.len()], name)
}

pub fn tail(path: &str, n: usize) -> &str {
    let path = trim(path);
    let mut start = path.len();
    for _ in 0..n {
        match path[..start].rfind(SEPARATORS) {
            Some(i) => start = i,
            None => return path,
        }
    }
    &path[start + 1..]
}

pub fn trim(path: &str) -> &str {
    let trimmed = path.trim_end_matches(SEPARATORS);
    let root = root_len(path);
    if trimmed.len() < root { &path[..root] } else { trimmed }
}

pub fn tilde(path: &str, home: &str) -> String {
    let home = trim(home);
    let Some(head) = path.get(..home.len()).filter(|_| !home.is_empty() && home != "/") else {
        return path.to_owned();
    };
    let rest = &path[home.len()..];
    if same(head, home) && (rest.is_empty() || rest.starts_with(SEPARATORS)) { format!("~{rest}") } else { path.to_owned() }
}

pub fn infer_home(dir: &str) -> String {
    let path = dir.replace('\\', "/");
    let parts: Vec<&str> = path.split('/').collect();
    let home = match parts.as_slice() {
        ["", "root", ..] => "/root".to_owned(),
        ["", top @ ("Users" | "home"), you, ..] if !you.is_empty() => format!("/{top}/{you}"),
        [drive, "Users", you, ..] if drive.len() == 2 && drive.ends_with(':') && drive.as_bytes()[0].is_ascii_alphabetic() && !you.is_empty() => format!("{drive}/Users/{you}"),
        _ => return String::new(),
    };
    if dir.contains('\\') { home.replace('/', "\\") } else { home }
}

pub fn is_absolute(path: &str) -> bool {
    root_len(path) > 0
}

pub fn strip_dir<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let dir = trim(dir);
    let rest = path.get(dir.len()..).filter(|_| !dir.is_empty() && same(&path[..dir.len()], dir))?;
    let inside = dir.ends_with(SEPARATORS) || rest.starts_with(SEPARATORS);
    Some(rest.trim_start_matches(SEPARATORS)).filter(|r| inside && !r.is_empty())
}

pub fn same(a: &str, b: &str) -> bool {
    let fold = windows(a) || windows(b);
    let sep = |c: u8| c == b'/' || c == b'\\';
    a.len() == b.len() && a.bytes().zip(b.bytes()).all(|(x, y)| x == y || (fold && ((sep(x) && sep(y)) || x.eq_ignore_ascii_case(&y))))
}

pub fn contains(parent: &str, child: &str) -> bool {
    let (parent, child) = (trim(parent), trim(child));
    !parent.is_empty() && (same(child, parent) || strip_dir(child, parent).is_some())
}

pub fn absolute(directory: &str, path: &str) -> String {
    if is_absolute(path) {
        return path.to_owned();
    }
    format!("{}/{path}", directory.trim_end_matches(SEPARATORS))
}

pub fn encode_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let drive = |s: &str| s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1] == b':';
    let rooted = if normalized.get(..2).is_some_and(drive) { format!("/{normalized}") } else { normalized };
    rooted
        .split('/')
        .enumerate()
        .map(|(i, seg)| if i == 1 && drive(seg) { seg.to_owned() } else { crate::client::encode_component(seg) })
        .collect::<Vec<String>>()
        .join("/")
}

pub fn windows(path: &str) -> bool {
    drive(path) || unc(path)
}

fn drive(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn unc(path: &str) -> bool {
    path.len() > 2 && (path.starts_with("\\\\") || path.starts_with("//")) && !path[2..].starts_with(SEPARATORS)
}

fn root_len(path: &str) -> usize {
    if drive(path) {
        return if path[2..].starts_with(SEPARATORS) { 3 } else { 2 };
    }
    if unc(path) {
        let rest = &path[2..];
        let server = rest.find(SEPARATORS).unwrap_or(rest.len());
        let after = &rest[server..];
        let share = after.trim_start_matches(SEPARATORS);
        let skipped = after.len() - share.len();
        let end = share.find(SEPARATORS).unwrap_or(share.len());
        return 2 + server + skipped + end;
    }
    usize::from(path.starts_with(SEPARATORS))
}