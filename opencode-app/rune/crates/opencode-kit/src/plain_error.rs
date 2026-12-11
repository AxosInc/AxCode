
pub fn is_transient(raw: &str) -> bool {
    let e = raw.to_lowercase();
    ["timeout", "timed out", "connection", "refused", "broken pipe", "unexpected eof", "stream ended", "http status: 502", "http status: 503", "http status: 504"]
        .iter()
        .any(|k| e.contains(k))
}

pub fn failed_for_sure(raw: &str) -> bool {
    let e = raw.to_lowercase();
    let client_error = e.find("http status: 4").is_some();
    client_error || ["refused", "connection failed", "failed to lookup", "dns", "no route to host", "network is unreachable"].iter().any(|k| e.contains(k))
}

pub fn plain_error(raw: &str) -> String {
    let e = raw.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| e.contains(k));
    let words = if has(&["timeout", "timed out"]) {
        "OpenCode didn't answer in time"
    } else if has(&["refused", "connection failed"]) {
        "OpenCode isn't running"
    } else if has(&["connection reset", "connection aborted", "broken pipe", "unexpected eof", "stream ended"]) {
        "OpenCode dropped the connection"
    } else if has(&["failed to lookup", "dns", "no route to host", "network is unreachable"]) {
        "Can't reach the OpenCode server"
    } else {
        return raw.to_owned();
    };
    words.to_owned()
}
