//! Web adapter (`04-CONNECTOR-HOOKS.md §3.2–§3.4`), JSONPath subset, response extractors
//! (`json`, `csv`, `html-table`, `html-links`), pagination, per-verb web email & web messaging,
//! and browser-auth origin/sign-in rules (`WB-01..18`, `EM-13..20`, `MS-10..14`, `HOOK-WEB-01..05`).

use crate::workspace::now_epoch_ms;
use crate::connectors::WorkTypeDef;
use crate::secrets;
use crate::triage::{sanitize_attachment_name, save_attachment_no_overwrite};
use crate::workcache;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const MAX_TEXT_RESPONSE_BYTES: usize = 10 * 1024 * 1024; // 10 MB (WB-13)
pub const MAX_ATTACHMENT_BYTES: usize = 50 * 1024 * 1024; // 50 MB (EM-15)
pub const MAX_PHOTO_BYTES: usize = 2 * 1024 * 1024; // 2 MB (MS-14)
pub const MAX_WEB_ROWS: usize = 500; // WB-04
pub const MAX_REDIRECTS: usize = 5;
pub const BROWSER_AUTH_OFFSITE_TIMEOUT_SEC: u64 = 40;
pub const BROWSER_AUTH_LOGIN_BOX_TIMEOUT_SEC: u64 = 12;

// ---------------------------------------------------------------------------
// 1. JSONPath Subset (§3.3) & Rows Auto-Detect (WB-18)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum PathSeg {
    Key(String),
    Index(isize),
    Wildcard,
}

/// Validate and parse the `04 §3.3` JSONPath subset.
pub fn parse_jsonpath(raw: &str) -> Result<Vec<PathSeg>, String> {
    let s = raw.trim();
    if s.is_empty() || s == "$" {
        return Ok(Vec::new());
    }
    if s.contains("..") || s.contains("[?(") || s.contains("?(") {
        return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    if bytes[0] == b'$' {
        i = 1;
    }
    let mut segs = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                i += 1;
                if i >= bytes.len() {
                    return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                }
                if bytes[i] == b'*' {
                    segs.push(PathSeg::Wildcard);
                    i += 1;
                } else {
                    let start = i;
                    while i < bytes.len()
                        && (bytes[i].is_ascii_alphanumeric()
                            || bytes[i] == b'_'
                            || bytes[i] == b'$'
                            || bytes[i] == b'-')
                    {
                        i += 1;
                    }
                    if i == start {
                        return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                    }
                    segs.push(PathSeg::Key(s[start..i].to_string()));
                }
            }
            b'[' => {
                i += 1;
                if i >= bytes.len() {
                    return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                }
                if bytes[i] == b'*' {
                    if i + 1 >= bytes.len() || bytes[i + 1] != b']' {
                        return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                    }
                    segs.push(PathSeg::Wildcard);
                    i += 2;
                } else if bytes[i] == b'\'' || bytes[i] == b'"' {
                    let q = bytes[i];
                    i += 1;
                    let mut name = String::new();
                    let mut closed = false;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' && i + 1 < bytes.len() {
                            name.push(bytes[i + 1] as char);
                            i += 2;
                            continue;
                        }
                        if bytes[i] == q {
                            i += 1;
                            closed = true;
                            break;
                        }
                        name.push(bytes[i] as char);
                        i += 1;
                    }
                    if !closed || i >= bytes.len() || bytes[i] != b']' {
                        return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                    }
                    i += 1;
                    segs.push(PathSeg::Key(name));
                } else {
                    let start = i;
                    if bytes[i] == b'-' {
                        i += 1;
                    }
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == start || i >= bytes.len() || bytes[i] != b']' {
                        return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                    }
                    let idx: isize = s[start..i]
                        .parse()
                        .map_err(|_| "Only simple paths are supported: names, [n], ['name'] and [*].")?;
                    i += 1;
                    segs.push(PathSeg::Index(idx));
                }
            }
            _ if segs.is_empty() && i == 0 => {
                // Relative leading name (`data.items`)
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'_'
                        || bytes[i] == b'$'
                        || bytes[i] == b'-')
                {
                    i += 1;
                }
                if i == start {
                    return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
                }
                segs.push(PathSeg::Key(s[start..i].to_string()));
            }
            _ => {
                return Err("Only simple paths are supported: names, [n], ['name'] and [*].".into());
            }
        }
    }
    Ok(segs)
}

/// Evaluate JSONPath subset against a JSON value, yielding all matched values in document order.
pub fn eval_jsonpath<'a>(root: &'a Value, path: &str) -> Result<Vec<&'a Value>, String> {
    let segs = parse_jsonpath(path)?;
    let mut cur: Vec<&'a Value> = vec![root];
    for seg in segs {
        let mut next: Vec<&'a Value> = Vec::new();
        for v in cur {
            match &seg {
                PathSeg::Key(k) => {
                    if let Some(child) = v.as_object().and_then(|o| o.get(k)) {
                        next.push(child);
                    }
                }
                PathSeg::Index(idx) => {
                    if let Some(arr) = v.as_array() {
                        let resolved = if *idx < 0 {
                            (arr.len() as isize) + *idx
                        } else {
                            *idx
                        };
                        if resolved >= 0 && (resolved as usize) < arr.len() {
                            next.push(&arr[resolved as usize]);
                        }
                    }
                }
                PathSeg::Wildcard => match v {
                    Value::Array(arr) => next.extend(arr.iter()),
                    Value::Object(obj) => next.extend(obj.values()),
                    _ => {}
                },
            }
        }
        cur = next;
    }
    Ok(cur)
}

pub fn eval_jsonpath_first<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    eval_jsonpath(root, path).ok()?.into_iter().next()
}

/// Select rows from a JSON document using `rowsPath` (`04 §3.2.5`).
pub fn select_json_rows(doc: &Value, rows_path: &str) -> Result<Vec<Value>, String> {
    let matched = eval_jsonpath(doc, rows_path)?;
    let mut out = Vec::new();
    if matched.len() == 1 {
        match matched[0] {
            Value::Array(arr) => {
                for el in arr {
                    if el.is_object() {
                        out.push(el.clone());
                    } else {
                        out.push(json!({ "value": el }));
                    }
                }
            }
            Value::Object(_) => out.push(matched[0].clone()),
            other if !other.is_null() => out.push(json!({ "value": other })),
            _ => {}
        }
    } else {
        for v in matched {
            if let Value::Array(arr) = v {
                for el in arr {
                    if el.is_object() {
                        out.push(el.clone());
                    } else {
                        out.push(json!({ "value": el }));
                    }
                }
            } else if v.is_object() {
                out.push(v.clone());
            } else if !v.is_null() {
                out.push(json!({ "value": v }));
            }
        }
    }
    Ok(out)
}

/// Auto-detect candidate rows arrays up to depth 4 (`04 §3.3`, `WB-18`).
/// Returns `(path, count, depth)` sorted by largest count first, ties to shallower depth.
pub fn auto_detect_rows_paths(doc: &Value) -> Vec<(String, usize, usize)> {
    let mut found: Vec<(String, usize, usize)> = Vec::new();
    fn walk(v: &Value, path: String, depth: usize, out: &mut Vec<(String, usize, usize)>) {
        if depth > 4 {
            return;
        }
        match v {
            Value::Array(arr) => {
                if !arr.is_empty() {
                    let obj_count = arr.iter().filter(|x| x.is_object()).count();
                    let scalar_all = arr.iter().all(|x| !x.is_object() && !x.is_array());
                    if obj_count * 2 >= arr.len() || scalar_all {
                        out.push((path, arr.len(), depth));
                    }
                }
            }
            Value::Object(map) => {
                for (k, val) in map {
                    let next_path = if k
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    {
                        format!("{path}.{k}")
                    } else {
                        format!("{path}['{}']", k.replace('\'', "\\'"))
                    };
                    walk(val, next_path, depth + 1, out);
                }
            }
            _ => {}
        }
    }
    walk(doc, "$".to_string(), 0, &mut found);
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)).then_with(|| a.0.cmp(&b.0)));
    found
}

// ---------------------------------------------------------------------------
// 2. Origin Parsing, URL / Header / Body Templating (§3.2.2, §8.5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub scheme: String,
    pub host: String,
    pub port: u16,
}

impl Origin {
    pub fn parse(url: &str) -> Option<Self> {
        let low = url.trim();
        let (scheme, rest) = if let Some(r) = low.strip_prefix("https://") {
            ("https", r)
        } else if let Some(r) = low.strip_prefix("http://") {
            ("http", r)
        } else {
            return None;
        };
        let authority = rest.split(['/', '?', '#']).next()?;
        let host_port = authority.rsplit('@').next()?;
        if host_port.is_empty() {
            return None;
        }
        let default_port = if scheme == "https" { 443 } else { 80 };
        let (host, port) = if host_port.starts_with('[') {
            let end = host_port.find(']')?;
            let h = &host_port[..=end];
            let p = host_port[end + 1..]
                .strip_prefix(':')
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(default_port);
            (h.to_ascii_lowercase(), p)
        } else if let Some((h, p_str)) = host_port.rsplit_once(':') {
            let p = p_str.parse::<u16>().ok()?;
            (h.to_ascii_lowercase(), p)
        } else {
            (host_port.to_ascii_lowercase(), default_port)
        };
        Some(Origin {
            scheme: scheme.to_string(),
            host,
            port,
        })
    }

    pub fn is_loopback(&self) -> bool {
        matches!(self.host.as_str(), "127.0.0.1" | "localhost" | "[::1]")
    }

    pub fn is_allowed_scheme(&self) -> bool {
        self.scheme == "https" || (self.scheme == "http" && self.is_loopback())
    }
}

/// Resolve a relative URL (`Location` header or `<a href>`) against a base URL.
pub fn resolve_relative_url(base: &str, rel: &str) -> Option<String> {
    let r = rel.trim();
    if r.is_empty() {
        return None;
    }
    if r.starts_with("http://") || r.starts_with("https://") {
        return Some(r.to_string());
    }
    let orig = Origin::parse(base)?;
    let port_suffix = if (orig.scheme == "https" && orig.port == 443)
        || (orig.scheme == "http" && orig.port == 80)
    {
        String::new()
    } else {
        format!(":{}", orig.port)
    };
    let origin_str = format!("{}://{}{}", orig.scheme, orig.host, port_suffix);
    if r.starts_with("//") {
        return Some(format!("{}:{}", orig.scheme, r));
    }
    if r.starts_with('/') {
        return Some(format!("{origin_str}{r}"));
    }
    let base_no_q = base.split(['?', '#']).next().unwrap_or(base);
    let prefix = match base_no_q.rfind('/') {
        Some(idx) if idx > origin_str.len() => &base_no_q[..=idx],
        _ => &origin_str,
    };
    let sep = if prefix.ends_with('/') { "" } else { "/" };
    Some(format!("{prefix}{sep}{r}"))
}

pub fn percent_encode_rfc3986(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Expand URL template with RFC 3986 encoding, pruning query params whose single placeholder expands empty (`04 §3.2.2`).
pub fn expand_url_template(
    template: &str,
    base_url: Option<&str>,
    tokens: &HashMap<String, String>,
    allow_offsite_tokens: bool,
) -> Result<String, String> {
    let resolved_tpl = if template.starts_with('/') {
        let base = base_url.ok_or("Relative URL requires web.baseUrl.")?;
        resolve_relative_url(base, template).ok_or("Invalid web.baseUrl.")?
    } else {
        template.to_string()
    };

    // Direct passthrough for pure `{attUrl}` or `{photoUrl}` tokens (`EM-18`, `§8.5`)
    if allow_offsite_tokens && (resolved_tpl == "{attUrl}" || resolved_tpl == "{photoUrl}") {
        let key = &resolved_tpl[1..resolved_tpl.len() - 1];
        let val = tokens.get(key).cloned().unwrap_or_default();
        if val.is_empty() {
            return Err(format!("Missing {key}."));
        }
        let orig = Origin::parse(&val).ok_or("Invalid attachment/photo URL.")?;
        if !orig.is_allowed_scheme() {
            return Err("Only https URLs are allowed (http only on localhost).".into());
        }
        return Ok(val);
    }

    let expected_origin = Origin::parse(base_url.unwrap_or(&resolved_tpl))
        .ok_or("Web URL must be a valid http(s) URL.")?;
    if !expected_origin.is_allowed_scheme() {
        return Err("Only https URLs are allowed (http only on localhost).".into());
    }

    let (base_part, query_part) = match resolved_tpl.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (resolved_tpl.as_str(), None),
    };

    let expanded_base = substitute_placeholders(base_part, tokens, true)?;
    let final_url = if let Some(q) = query_part {
        let mut kept = Vec::new();
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            if let Some((k, v)) = pair.split_once('=') {
                if v.starts_with('{') && v.ends_with('}') && !v[1..v.len() - 1].contains('{') {
                    let tok = &v[1..v.len() - 1];
                    let val = tokens.get(tok).map(|s| s.as_str()).unwrap_or("");
                    if val.is_empty() {
                        continue; // Remove optional empty query param (§3.2.2)
                    }
                    kept.push(format!("{k}={}", percent_encode_rfc3986(val)));
                    continue;
                }
            }
            kept.push(substitute_placeholders(pair, tokens, true)?);
        }
        if kept.is_empty() {
            expanded_base
        } else {
            format!("{expanded_base}?{}", kept.join("&"))
        }
    } else {
        expanded_base
    };

    let final_origin = Origin::parse(&final_url).ok_or("Expanded URL is invalid.")?;
    if final_origin != expected_origin {
        return Err("Expanded URL left the connector's allowed origin.".into());
    }
    Ok(final_url)
}

fn substitute_placeholders(
    input: &str,
    tokens: &HashMap<String, String>,
    url_encode: bool,
) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                out.push('{');
                i += 2;
                continue;
            }
            let Some(rel_end) = input[i + 1..].find('}') else {
                return Err(format!("Unclosed '{{' in '{input}'."));
            };
            let key = &input[i + 1..i + 1 + rel_end];
            let val = tokens.get(key).map(|s| s.as_str()).unwrap_or("");
            if url_encode {
                out.push_str(&percent_encode_rfc3986(val));
            } else {
                out.push_str(val);
            }
            i = i + 1 + rel_end + 1;
        } else if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            out.push('}');
            i += 2;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 3. Native HTTP Client via Windows curl.exe (§3.2.1, WB-08..13, EM-15..18)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    pub final_url: String,
}

fn find_curl_exe() -> String {
    let sys_curl = PathBuf::from(r"C:\Windows\System32\curl.exe");
    if sys_curl.is_file() {
        sys_curl.to_string_lossy().to_string()
    } else {
        "curl".to_string()
    }
}

fn parse_retry_after(val: &str) -> u64 {
    val.trim().parse::<u64>().unwrap_or(0)
}

fn parse_http_headers(raw: &str) -> (u16, HashMap<String, String>) {
    let mut status = 0u16;
    let mut map = HashMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let l = line.trim_end_matches('\r');
        if idx == 0 {
            let parts: Vec<&str> = l.split_whitespace().collect();
            if parts.len() >= 2 {
                status = parts[1].parse::<u16>().unwrap_or(0);
            }
        } else if let Some((k, v)) = l.split_once(':') {
            map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    (status, map)
}

/// Check if an origin redirect is an `https -> http` downgrade (`WB-10`).
pub fn check_redirect_safety(from_url: &str, to_url: &str) -> Result<bool, String> {
    let from_o = Origin::parse(from_url).ok_or("Invalid source URL.")?;
    let to_o = Origin::parse(to_url).ok_or("Invalid redirect URL.")?;
    if from_o.scheme == "https" && to_o.scheme == "http" {
        return Err("The site redirected to an insecure address.".into());
    }
    if !to_o.is_allowed_scheme() {
        return Err("The site redirected to an insecure address.".into());
    }
    Ok(from_o != to_o)
}

/// Perform a single HTTP request with manual redirect loop (up to 5 hops), secret-header stripping on cross-origin
/// redirects (`WB-09`), `https -> http` refusal (`WB-10`), 10 MB/custom streaming cap (`WB-13`, `EM-15`),
/// and 429/503 `Retry-After` <= 10s single retry (`WB-11`, `WB-12`).
pub fn http_request(
    type_id: &str,
    method: &str,
    url: &str,
    headers: &[(String, String, bool)], // (name, value, is_secret)
    body: Option<&str>,
    max_bytes: usize,
    budget_sec: u64,
    dest_file: Option<&Path>,
) -> Result<HttpResponse, Value> {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(budget_sec.max(5));
    let mut retried_rate_limit = false;

    loop {
        let mut cur_url = url.to_string();
        let mut drop_secrets = false;
        let mut hops = 0usize;

        let resp_result = loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err(web_err("timeout", "Request timed out.", true, None));
            }
            let cur_orig = Origin::parse(&cur_url).ok_or_else(|| {
                web_err("bad_args", "Invalid request URL.", false, None)
            })?;
            if !cur_orig.is_allowed_scheme() {
                return Err(web_err(
                    "unavailable",
                    "The site redirected to an insecure address.",
                    false,
                    None,
                ));
            }

            let hdr_file = std::env::temp_dir().join(format!(
                "sh-curl-hdr-{}-{}.tmp",
                std::process::id(),
                now_epoch_ms()
            ));

            // Build curl config via stdin so headers/secrets never appear in argv (03 §7.2)
            let mut cfg = String::new();
            cfg.push_str(&format!("url = \"{}\"\n", cur_url.replace('"', "\\\"")));
            cfg.push_str(&format!("request = \"{}\"\n", method));
            cfg.push_str(&format!(
                "user-agent = \"OmegaAgent/{} (+connector {})\"\n",
                env!("CARGO_PKG_VERSION"),
                type_id
            ));
            for (k, v, is_sec) in headers {
                if drop_secrets && (*is_sec || k.eq_ignore_ascii_case("authorization")) {
                    continue;
                }
                if k.contains('\r') || k.contains('\n') || v.contains('\r') || v.contains('\n') {
                    return Err(web_err("bad_args", "Header contains CR/LF.", false, None));
                }
                let esc = format!("{k}: {v}").replace('\\', "\\\\").replace('"', "\\\"");
                cfg.push_str(&format!("header = \"{esc}\"\n"));
            }

            let mut cmd = Command::new(find_curl_exe());
            cmd.args([
                "-sS",
                "--compressed",
                "--max-redirs",
                "0",
                "--connect-timeout",
                "15",
                "--max-time",
                &rem.as_secs().max(1).to_string(),
                "-D",
                &hdr_file.to_string_lossy(),
                "-K",
                "-",
            ]);
            if let Some(b) = body {
                cmd.args(["--data-raw", b]);
            }
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let mut child = cmd.spawn().map_err(|e| {
                web_err("unavailable", &format!("Could not run curl: {e}"), true, None)
            })?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(cfg.as_bytes());
            }

            // Stream stdout enforcing max_bytes cap in real time (WB-13, EM-15)
            let mut body_bytes = Vec::new();
            let mut file_handle = if let Some(df) = dest_file {
                if let Some(p) = df.parent() {
                    let _ = fs::create_dir_all(p);
                }
                Some(
                    fs::File::create(df).map_err(|e| {
                        web_err("internal", &format!("create temp file: {e}"), false, None)
                    })?,
                )
            } else {
                None
            };

            let mut total_read = 0usize;
            let mut too_large = false;
            if let Some(mut out) = child.stdout.take() {
                let mut buf = [0u8; 32768];
                loop {
                    match out.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            total_read += n;
                            if total_read > max_bytes {
                                too_large = true;
                                let _ = child.kill();
                                break;
                            }
                            if let Some(ref mut f) = file_handle {
                                let _ = f.write_all(&buf[..n]);
                            } else {
                                body_bytes.extend_from_slice(&buf[..n]);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
            drop(file_handle);
            let output_status = child.wait();
            let raw_hdrs = fs::read_to_string(&hdr_file).unwrap_or_default();
            let _ = fs::remove_file(&hdr_file);

            if too_large {
                if let Some(df) = dest_file {
                    let _ = fs::remove_file(df);
                }
                let mb = max_bytes / (1024 * 1024);
                return Err(web_err(
                    "too_large",
                    &format!("The file is larger than {mb} MB."),
                    false,
                    None,
                ));
            }

            let exit_code = output_status.ok().and_then(|s| s.code()).unwrap_or(1);
            if exit_code == 28 {
                if let Some(df) = dest_file {
                    let _ = fs::remove_file(df);
                }
                return Err(web_err("timeout", "Request timed out.", true, None));
            }

            let (status, hdr_map) = parse_http_headers(&raw_hdrs);
            if status == 0 {
                if let Some(df) = dest_file {
                    let _ = fs::remove_file(df);
                }
                return Err(web_err(
                    "unavailable",
                    "Could not reach the web address.",
                    true,
                    None,
                ));
            }

            // Redirect loop (up to 5 hops)
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if hops >= MAX_REDIRECTS {
                    return Err(web_err("unavailable", "Too many redirects.", false, None));
                }
                let Some(loc) = hdr_map.get("location") else {
                    break HttpResponse {
                        status,
                        headers: hdr_map,
                        body: body_bytes,
                        final_url: cur_url,
                    };
                };
                let next_url = resolve_relative_url(&cur_url, loc).ok_or_else(|| {
                    web_err("unavailable", "Invalid redirect location.", false, None)
                })?;
                let cross_origin = check_redirect_safety(&cur_url, &next_url).map_err(|m| {
                    web_err("unavailable", &m, false, None)
                })?;
                if cross_origin {
                    drop_secrets = true;
                }
                cur_url = next_url;
                hops += 1;
                continue;
            }

            break HttpResponse {
                status,
                headers: hdr_map,
                body: body_bytes,
                final_url: cur_url,
            };
        };

        // 429 / 503 with Retry-After (WB-11, WB-12)
        if matches!(resp_result.status, 429 | 503) {
            let ra = resp_result
                .headers
                .get("retry-after")
                .map(|s| parse_retry_after(s))
                .unwrap_or(0);
            let rem = deadline.saturating_duration_since(Instant::now()).as_secs();
            if !retried_rate_limit && ra > 0 && ra <= 10 && ra + 1 < rem {
                retried_rate_limit = true;
                thread::sleep(Duration::from_secs(ra));
                continue;
            }
            if resp_result.status == 429 {
                return Err(web_err(
                    "rate_limited",
                    "The site asked Omega Agent to slow down.",
                    true,
                    if ra > 0 { Some(ra) } else { None },
                ));
            }
        }

        return Ok(resp_result);
    }
}

pub fn map_http_status_error(status: u16, verb: &str) -> Option<Value> {
    if (200..300).contains(&status) {
        return None;
    }
    let err = match status {
        401 | 403 => web_err("auth", "Sign-in needed.", false, None),
        404 | 410 => {
            if verb == "list" {
                web_err("unavailable", "The address returned 404.", true, None)
            } else {
                web_err("not_found", "Item not found.", false, None)
            }
        }
        408 | 504 => web_err("timeout", "Request timed out.", true, None),
        429 => web_err("rate_limited", "Rate limited.", true, None),
        500..=599 => web_err("unavailable", &format!("Server returned HTTP {status}."), true, None),
        _ => web_err("bad_args", &format!("Request returned HTTP {status}."), false, None),
    };
    Some(err)
}

fn web_err(code: &str, message: &str, retryable: bool, retry_after: Option<u64>) -> Value {
    let mut e = json!({
        "code": code,
        "message": message,
        "retryable": retryable
    });
    if let Some(ra) = retry_after {
        e["retryAfterSeconds"] = json!(ra);
    }
    json!({ "ok": false, "error": e })
}

// ---------------------------------------------------------------------------
// 4. Response Extractors: CSV (WB-05), HTML Table (WB-06), HTML Links (WB-07)
// ---------------------------------------------------------------------------

/// Parse RFC 4180 CSV with UTF-8 BOM stripping and auto-delimiter detection (`04 §3.2.5`, `WB-05`).
pub fn extract_csv_rows(raw: &str, delim_cfg: &str, has_header: bool) -> (Vec<Value>, Vec<String>) {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let delim = match delim_cfg {
        "," => ',',
        ";" => ';',
        "\t" | "tab" => '\t',
        "|" => '|',
        _ => detect_csv_delimiter(text),
    };

    let records = parse_csv_records(text, delim);
    if records.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut notices = Vec::new();
    let (headers, data_rows): (Vec<String>, &[Vec<String>]) = if has_header {
        let mut counts: HashMap<String, usize> = HashMap::new();
        let hdrs = records[0]
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let base = if h.trim().is_empty() {
                    format!("c{}", i + 1)
                } else {
                    h.trim().to_string()
                };
                let c = counts.entry(base.clone()).or_insert(0);
                *c += 1;
                if *c == 1 {
                    base
                } else {
                    format!("{base} ({c})")
                }
            })
            .collect();
        (hdrs, &records[1..])
    } else {
        let width = records.iter().map(|r| r.len()).max().unwrap_or(0);
        let hdrs = (1..=width).map(|i| format!("c{i}")).collect();
        (hdrs, &records[..])
    };

    let mut extra_dropped = false;
    let mut rows = Vec::new();
    for rec in data_rows {
        if rec.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        if rec.len() > headers.len() {
            extra_dropped = true;
        }
        let mut obj = Map::new();
        for (i, h) in headers.iter().enumerate() {
            let val = rec.get(i).cloned().unwrap_or_default();
            obj.insert(h.clone(), Value::String(val));
        }
        rows.push(Value::Object(obj));
    }
    if extra_dropped {
        notices.push("Some rows had extra columns that were skipped.".into());
    }
    (rows, notices)
}

fn detect_csv_delimiter(text: &str) -> char {
    let sample: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(20).collect();
    if sample.is_empty() {
        return ',';
    }
    let candidates = [',', ';', '\t', '|'];
    let mut best = ',';
    let mut best_score = 0usize;
    for d in candidates {
        let counts: Vec<usize> = sample.iter().map(|l| parse_csv_line(l, d).len()).collect();
        if counts.iter().all(|&c| c <= 1) {
            continue;
        }
        let first = counts[0];
        let consistent = counts.iter().filter(|&&c| c == first).count();
        let score = consistent * 100 + first;
        if score > best_score {
            best_score = score;
            best = d;
        }
    }
    best
}

fn parse_csv_records(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut cur_row = Vec::new();
    let mut cur_cell = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur_cell.push('"');
                    i += 2;
                    continue;
                } else {
                    in_quotes = false;
                }
            } else {
                cur_cell.push(c);
            }
        } else if c == '"' && cur_cell.is_empty() {
            in_quotes = true;
        } else if c == delim {
            cur_row.push(std::mem::take(&mut cur_cell));
        } else if c == '\r' || c == '\n' {
            if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
            }
            cur_row.push(std::mem::take(&mut cur_cell));
            rows.push(std::mem::take(&mut cur_row));
        } else {
            cur_cell.push(c);
        }
        i += 1;
    }
    if !cur_cell.is_empty() || !cur_row.is_empty() {
        cur_row.push(cur_cell);
        rows.push(cur_row);
    }
    rows
}

fn parse_csv_line(line: &str, delim: char) -> Vec<String> {
    parse_csv_records(line, delim).into_iter().next().unwrap_or_default()
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn strip_tags_collapse(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    html_unescape(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr(tag_open: &str, attr_name: &str) -> Option<String> {
    let low = tag_open.to_ascii_lowercase();
    let needle = format!("{attr_name}=");
    let pos = low.find(&needle)?;
    let rest = &tag_open[pos + needle.len()..].trim_start();
    if let Some(q) = rest.chars().next() {
        if q == '"' || q == '\'' {
            let inner = &rest[1..];
            let end = inner.find(q)?;
            return Some(html_unescape(&inner[..end]));
        }
    }
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '>')
        .unwrap_or(rest.len());
    Some(html_unescape(&rest[..end]))
}

fn find_tag_blocks<'a>(html: &'a str, tag: &str) -> Vec<&'a str> {
    let low = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = low[cursor..].find(&open) {
        let start = cursor + rel;
        let after = start + open.len();
        if let Some(ch) = low.as_bytes().get(after) {
            if !matches!(ch, b'>' | b' ' | b'\t' | b'\r' | b'\n') {
                cursor = after;
                continue;
            }
        }
        if let Some(end_rel) = low[after..].find(&close) {
            let end = after + end_rel + close.len();
            out.push(&html[start..end]);
            cursor = end;
        } else {
            break;
        }
    }
    out
}

fn extract_first_href(cell_html: &str, page_url: &str) -> Option<String> {
    let low = cell_html.to_ascii_lowercase();
    let a_pos = low.find("<a")?;
    let end = cell_html[a_pos..].find('>')? + a_pos;
    let href = extract_attr(&cell_html[a_pos..=end], "href")?;
    if href.to_ascii_lowercase().starts_with("javascript:")
        || href.to_ascii_lowercase().starts_with("mailto:")
    {
        return None;
    }
    resolve_relative_url(page_url, &href)
}

/// Extract rows from an HTML table (`04 §3.2.5`, `WB-06`).
pub fn extract_html_table_rows(
    html: &str,
    page_url: &str,
    match_mode: &str,
) -> Result<Vec<Value>, String> {
    let tables = find_tag_blocks(html, "table");
    if tables.is_empty() {
        return Err("No table found on the page.".into());
    }

    let mut parsed_tables: Vec<Vec<Value>> = Vec::new();
    for tbl in &tables {
        let trs = find_tag_blocks(tbl, "tr");
        if trs.is_empty() {
            continue;
        }
        let mut headers: Vec<String> = Vec::new();
        let mut body_rows: Vec<Value> = Vec::new();
        for (r_idx, tr) in trs.iter().enumerate() {
            let ths = find_tag_blocks(tr, "th");
            let tds = find_tag_blocks(tr, "td");
            if r_idx == 0 && !ths.is_empty() {
                for th in ths {
                    let colspan = extract_attr(th, "colspan")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 20);
                    let txt = strip_tags_collapse(th);
                    for _ in 0..colspan {
                        headers.push(txt.clone());
                    }
                }
                continue;
            }
            if headers.is_empty() && r_idx == 0 && !tds.is_empty() {
                headers = tds.iter().map(|td| strip_tags_collapse(td)).collect();
                continue;
            }
            if tds.is_empty() {
                continue;
            }
            let mut obj = Map::new();
            let mut col_idx = 0usize;
            for td in tds {
                let colspan = extract_attr(td, "colspan")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 20);
                let txt = strip_tags_collapse(td);
                let href = extract_first_href(td, page_url);
                for _ in 0..colspan {
                    let col_name = headers
                        .get(col_idx)
                        .cloned()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| format!("c{}", col_idx + 1));
                    obj.insert(col_name.clone(), Value::String(txt.clone()));
                    if let Some(ref u) = href {
                        obj.insert(format!("{col_name}.href"), Value::String(u.clone()));
                    }
                    col_idx += 1;
                }
            }
            body_rows.push(Value::Object(obj));
        }
        parsed_tables.push(body_rows);
    }

    if parsed_tables.is_empty() {
        return Err("No table found on the page.".into());
    }

    let chosen = if let Ok(idx) = match_mode.parse::<usize>() {
        parsed_tables.get(idx).cloned().unwrap_or_default()
    } else {
        // `auto`: pick the table with the most rows
        parsed_tables
            .into_iter()
            .max_by_key(|rows| rows.len())
            .unwrap_or_default()
    };
    Ok(chosen)
}

/// Extract links inside `within` (default `main`, else `body`) deduplicated by href (`04 §3.2.5`, `WB-07`).
pub fn extract_html_links_rows(
    html: &str,
    page_url: &str,
    within: &str,
    same_origin: bool,
) -> Vec<Value> {
    let scope_tag = if within.is_empty() { "main" } else { within };
    let blocks = find_tag_blocks(html, scope_tag);
    let region = if !blocks.is_empty() {
        blocks.join("\n")
    } else {
        let body = find_tag_blocks(html, "body");
        if !body.is_empty() {
            body.join("\n")
        } else {
            html.to_string()
        }
    };

    let page_orig = Origin::parse(page_url);
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for a_block in find_tag_blocks(&region, "a") {
        let Some(end_open) = a_block.find('>') else {
            continue;
        };
        let Some(href_raw) = extract_attr(&a_block[..=end_open], "href") else {
            continue;
        };
        let low_h = href_raw.trim().to_ascii_lowercase();
        if low_h.starts_with("javascript:") || low_h.starts_with("mailto:") || low_h.starts_with('#') {
            continue;
        }
        let Some(abs_url) = resolve_relative_url(page_url, &href_raw) else {
            continue;
        };
        if same_origin {
            if Origin::parse(&abs_url) != page_orig {
                continue;
            }
        }
        let text = strip_tags_collapse(a_block);
        if text.is_empty() || !seen.insert(abs_url.clone()) {
            continue;
        }
        rows.push(json!({
            "id": abs_url,
            "title": text,
            "url": abs_url,
            "text": text,
            "href": abs_url
        }));
    }
    rows
}

// ---------------------------------------------------------------------------
// 5. Field Selector Evaluation (§2.6, §3.2.8)
// ---------------------------------------------------------------------------

pub fn eval_selector(row: &Value, sel: &Value) -> Value {
    match sel {
        Value::String(path) => eval_jsonpath_first(row, path).cloned().unwrap_or(Value::Null),
        Value::Object(obj) => {
            if let Some(when_obj) = obj.get("when").and_then(|v| v.as_object()) {
                let cond_path = when_obj.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let expected = when_obj.get("equals");
                let actual = eval_jsonpath_first(row, cond_path);
                if actual != expected {
                    return Value::Null;
                }
            }
            let path = obj.get("path").and_then(|v| v.as_str()).unwrap_or("$");
            let val = eval_jsonpath_first(row, path).cloned().unwrap_or(Value::Null);

            // Array mapping (`items`)
            if let Some(items_map) = obj.get("items").and_then(|v| v.as_object()) {
                let mut out = Vec::new();
                if let Some(arr) = val.as_array() {
                    for el in arr {
                        let mut item_obj = Map::new();
                        for (k, sub_sel) in items_map {
                            set_dotted_key(&mut item_obj, k, eval_selector(el, sub_sel));
                        }
                        out.push(Value::Object(item_obj));
                    }
                }
                return Value::Array(out);
            }

            // Boolean truth inversion (`truth: ["false"]`)
            if let Some(truth_arr) = obj.get("truth").and_then(|v| v.as_array()) {
                let s = value_to_plain_string(&val).to_ascii_lowercase();
                let matched = truth_arr.iter().any(|t| {
                    value_to_plain_string(t).to_ascii_lowercase() == s
                });
                return Value::Bool(matched);
            }

            // Translation map (`map: { "room": "group", "direct": "chat" }`)
            if let Some(map_obj) = obj.get("map").and_then(|v| v.as_object()) {
                let s = value_to_plain_string(&val);
                if let Some(mapped) = map_obj.get(&s) {
                    return mapped.clone();
                }
                if let Some(def) = obj.get("default") {
                    return def.clone();
                }
            }

            val
        }
        _ => Value::Null,
    }
}

fn value_to_plain_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn set_dotted_key(target: &mut Map<String, Value>, key: &str, val: Value) {
    if val.is_null() {
        return;
    }
    if let Some((head, tail)) = key.split_once('.') {
        let entry = target
            .entry(head.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(sub) = entry.as_object_mut() {
            set_dotted_key(sub, tail, val);
        }
    } else {
        target.insert(key.to_string(), val);
    }
}

fn apply_field_map(row: &Value, map_obj: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for (k, sel) in map_obj {
        let v = eval_selector(row, sel);
        set_dotted_key(&mut out, k, v);
    }
    Value::Object(out)
}

// ---------------------------------------------------------------------------
// 6. Auth Header Preparation & Web Validation (§3.2.3, §3.2.8, WB-17, EM-19)
// ---------------------------------------------------------------------------

pub fn prepare_headers(
    def: &WorkTypeDef,
    extra_headers: Option<&Map<String, Value>>,
    allow_secrets: bool,
) -> Result<Vec<(String, String, bool)>, Value> {
    let web = def.web.as_ref().and_then(|v| v.as_object());
    let auth_mode = web
        .and_then(|w| w.get("auth"))
        .and_then(|v| v.as_str())
        .unwrap_or("none");

    let mut merged: HashMap<String, String> = HashMap::new();
    if let Some(wh) = web.and_then(|w| w.get("headers")).and_then(|v| v.as_object()) {
        for (k, v) in wh {
            if let Some(s) = v.as_str() {
                merged.insert(k.clone(), s.to_string());
            }
        }
    }
    if let Some(eh) = extra_headers {
        for (k, v) in eh {
            if let Some(s) = v.as_str() {
                merged.insert(k.clone(), s.to_string());
            }
        }
    }

    let mut resolved = Vec::new();
    for (k, tpl) in merged {
        let has_secret = tpl.contains("{secret:");
        if has_secret && (!allow_secrets || auth_mode != "header") {
            continue;
        }
        let mut out_val = tpl.clone();
        while let Some(pos) = out_val.find("{secret:") {
            let Some(end_rel) = out_val[pos..].find('}') else {
                return Err(web_err("bad_args", "Unclosed secret template.", false, None));
            };
            let sec_name = out_val[pos + 8..pos + end_rel].to_string();
            let sec_label = def
                .secrets
                .iter()
                .find(|s| s.name == sec_name)
                .map(|s| if s.label.is_empty() { s.name.clone() } else { s.label.clone() })
                .unwrap_or_else(|| sec_name.clone());
            let Some(sec_val) = secrets::read_secret(&def.id, &sec_name) else {
                return Err(web_err(
                    "auth",
                    &format!("Sign-in needed: {sec_label} is not set."),
                    false,
                    None,
                ));
            };
            out_val.replace_range(pos..pos + end_rel + 1, &sec_val);
        }
        resolved.push((k, out_val, has_secret));
    }
    Ok(resolved)
}

/// Validate a web connector definition at save time (`04 §3.2.8`, `EM-18`, `EM-19`, `WB-17`).
pub fn validate_web_def(def: &WorkTypeDef) -> Result<(), String> {
    if def.hide_site_chrome_css.to_ascii_lowercase().contains("@import") {
        return Err("hideSiteChromeCss cannot contain @import.".into());
    }
    let Some(web) = def.web.as_ref().and_then(|v| v.as_object()) else {
        return Err("Web work type requires a 'web' configuration object.".into());
    };
    let auth = web.get("auth").and_then(|v| v.as_str()).unwrap_or("none");
    if auth == "browser" {
        if let Some(hdrs) = web.get("headers").and_then(|v| v.as_object()) {
            for v in hdrs.values() {
                if v.as_str().map(|s| s.contains("{secret:")).unwrap_or(false) {
                    return Err("Headers containing secrets are not allowed with auth: 'browser'.".into());
                }
            }
        }
    }

    if def.kind == "list" {
        let url = web
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or("Web list requires web.url.")?;
        let orig = Origin::parse(url).ok_or("web.url must be a valid http(s) URL.")?;
        if !orig.is_allowed_scheme() {
            return Err("Only https URLs are allowed (http only on localhost).".into());
        }
        if let Some(rp) = web.get("rowsPath").and_then(|v| v.as_str()) {
            parse_jsonpath(rp)?;
        }
        return Ok(());
    }

    // Per-verb validation for web email / web messaging (`EM-18`, `EM-19`)
    let base_url = web
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .ok_or("Web email/messaging requires web.baseUrl.")?;
    let base_orig = Origin::parse(base_url).ok_or("web.baseUrl must be a valid http(s) URL.")?;
    if !base_orig.is_allowed_scheme() {
        return Err("Only https URLs are allowed (http only on localhost).".into());
    }

    let req_verbs: &[(&str, &[&str])] = if def.kind == "email" {
        &[("list", &["id", "subject", "received"]), ("get", &[])]
    } else {
        &[
            ("conversations", &["id", "title"]),
            ("messages", &["id", "time", "from.name"]),
        ]
    };

    for (verb, required_keys) in req_verbs {
        let verb_obj = def
            .verbs
            .get(*verb)
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{verb}: missing request definition."))?;
        let req = verb_obj
            .get("request")
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{verb}: missing request block."))?;
        let url = req
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{verb}: missing request.url."))?;
        if !url.starts_with('/') && url != "{attUrl}" && url != "{photoUrl}" {
            let uo = Origin::parse(url).ok_or_else(|| format!("{verb}: invalid request.url."))?;
            if uo != base_orig {
                return Err(format!("{verb}: request.url must match web.baseUrl origin."));
            }
        }
        let map_obj = req
            .get("map")
            .and_then(|v| v.as_object())
            .ok_or_else(|| format!("{verb}: missing request.map."))?;
        for rk in *required_keys {
            if !map_obj.contains_key(*rk) {
                return Err(format!("{verb}: map {rk} to a field of the response."));
            }
        }
        if def.kind == "email" && *verb == "get" {
            if !map_obj.contains_key("html") && !map_obj.contains_key("text") {
                return Err("get: map html or text to a field of the response.".into());
            }
        }
        if def.kind == "messages" && *verb == "messages" {
            if !map_obj.contains_key("text") && !map_obj.contains_key("html") {
                return Err("messages: map text or html to a field of the response.".into());
            }
        }
    }
    Ok(())
}

/// Validate hidden WebView2 navigation target (`WB-14`, `WB-15`).
pub fn is_browser_auth_nav_allowed(
    def_origin_url: &str,
    target_url: &str,
    lock_allow: &[String],
) -> bool {
    let Some(def_o) = Origin::parse(def_origin_url) else {
        return false;
    };
    let Some(tgt_o) = Origin::parse(target_url) else {
        return false;
    };
    if def_o == tgt_o {
        return true;
    }
    lock_allow.iter().any(|prefix| target_url.starts_with(prefix))
}

/// Whether extraction script may be injected into `current_url` (`WB-14`: NEVER on foreign login origin).
pub fn may_inject_browser_extractor(def_origin_url: &str, current_url: &str) -> bool {
    Origin::parse(def_origin_url) == Origin::parse(current_url)
}

// ---------------------------------------------------------------------------
// 7. Web List Execution with Pagination (WB-01..13)
// ---------------------------------------------------------------------------

pub fn call_web_list(def: &WorkTypeDef) -> Value {
    let Some(web) = def.web.as_ref().and_then(|v| v.as_object()) else {
        return web_err("bad_args", "Missing web configuration.", false, None);
    };
    let url_tpl = web.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let method = web.get("method").and_then(|v| v.as_str()).unwrap_or("GET");
    let format = web.get("format").and_then(|v| v.as_str()).unwrap_or("json");
    let rows_path = web.get("rowsPath").and_then(|v| v.as_str()).unwrap_or("$");
    let min_interval = web.get("minIntervalMs").and_then(|v| v.as_u64()).unwrap_or(0);
    let max_rows = web
        .get("maxRows")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).min(MAX_WEB_ROWS))
        .unwrap_or(MAX_WEB_ROWS);

    let pag = web.get("pagination").and_then(|v| v.as_object());
    let pag_mode = pag.and_then(|p| p.get("mode")).and_then(|v| v.as_str()).unwrap_or("none");
    let page_size = pag.and_then(|p| p.get("pageSize")).and_then(|v| v.as_u64()).unwrap_or(50) as usize;
    let max_pages = pag.and_then(|p| p.get("maxPages")).and_then(|v| v.as_u64()).unwrap_or(10).clamp(1, 50) as usize;
    let start_num = pag
        .and_then(|p| p.get("start"))
        .and_then(|v| v.as_u64())
        .unwrap_or(if pag_mode == "offset" { 0 } else { 1 }) as usize;
    let next_path = pag.and_then(|p| p.get("nextPath")).and_then(|v| v.as_str()).unwrap_or("");
    let cursor_path = pag.and_then(|p| p.get("cursorPath")).and_then(|v| v.as_str()).unwrap_or("");

    let headers = match prepare_headers(def, None, true) {
        Ok(h) => h,
        Err(e) => return e,
    };

    let base_origin = Origin::parse(url_tpl);
    let mut all_rows: Vec<Value> = Vec::new();
    let mut notices: Vec<String> = Vec::new();
    let mut truncated = false;
    let mut seen_cursors: HashSet<String> = HashSet::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut cur_cursor = String::new();
    let mut next_override_url: Option<String> = None;

    for page_idx in 0..max_pages {
        if page_idx > 0 && min_interval > 0 {
            thread::sleep(Duration::from_millis(min_interval));
        }
        let req_url = if let Some(nu) = next_override_url.take() {
            nu
        } else {
            let mut toks = HashMap::new();
            toks.insert("page".into(), (start_num + page_idx).to_string());
            toks.insert("pageSize".into(), page_size.to_string());
            toks.insert("offset".into(), (start_num + page_idx * page_size).to_string());
            toks.insert("cursor".into(), cur_cursor.clone());
            toks.insert("typeId".into(), def.id.clone());
            match expand_url_template(url_tpl, None, &toks, false) {
                Ok(u) => u,
                Err(m) => return web_err("bad_args", &m, false, None),
            }
        };

        let resp = match http_request(
            &def.id,
            method,
            &req_url,
            &headers,
            None,
            MAX_TEXT_RESPONSE_BYTES,
            def.budget_seconds.clamp(10, 600),
            None,
        ) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Some(err) = map_http_status_error(resp.status, "list") {
            return err;
        }
        let body_str = String::from_utf8_lossy(&resp.body).to_string();

        let (page_rows, doc_opt) = match format {
            "csv" => {
                let d = web.get("delimiter").and_then(|v| v.as_str()).unwrap_or("auto");
                let hdr = web.get("header").and_then(|v| v.as_bool()).unwrap_or(true);
                let (r, ns) = extract_csv_rows(&body_str, d, hdr);
                notices.extend(ns);
                (r, None)
            }
            "html-table" => {
                let mm = web
                    .get("table")
                    .and_then(|t| t.get("match"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto");
                match extract_html_table_rows(&body_str, &resp.final_url, mm) {
                    Ok(r) => (r, None),
                    Err(m) => return web_err("protocol", &m, false, None),
                }
            }
            "html-links" => {
                let within = web
                    .get("links")
                    .and_then(|l| l.get("within"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("main");
                let same_orig = web
                    .get("links")
                    .and_then(|l| l.get("sameOrigin"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                (extract_html_links_rows(&body_str, &resp.final_url, within, same_orig), None)
            }
            _ => {
                let Ok(doc) = serde_json::from_str::<Value>(&body_str) else {
                    return web_err("protocol", "Response was not valid JSON.", false, None);
                };
                match select_json_rows(&doc, rows_path) {
                    Ok(r) => (r, Some(doc)),
                    Err(m) => return web_err("protocol", &m, false, None),
                }
            }
        };

        let page_count = page_rows.len();
        all_rows.extend(page_rows);

        if all_rows.len() >= max_rows {
            if all_rows.len() > max_rows || page_count >= page_size {
                truncated = true;
            }
            all_rows.truncate(max_rows);
            notices.push(format!("Showing the first {max_rows} rows."));
            break;
        }
        if page_count == 0 || pag_mode == "none" {
            break;
        }
        if (pag_mode == "page" || pag_mode == "offset") && page_count < page_size {
            break;
        }
        if pag_mode == "cursor" {
            let next_cur = doc_opt
                .as_ref()
                .and_then(|d| eval_jsonpath_first(d, cursor_path))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if next_cur.is_empty() || !seen_cursors.insert(next_cur.clone()) {
                break;
            }
            cur_cursor = next_cur;
        } else if pag_mode == "nextLink" {
            let next_raw = if next_path == "header" {
                resp.headers
                    .get("link")
                    .and_then(|l| parse_link_rel_next(l))
            } else {
                doc_opt
                    .as_ref()
                    .and_then(|d| eval_jsonpath_first(d, next_path))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            };
            let Some(nr) = next_raw.filter(|s| !s.is_empty()) else {
                break;
            };
            let Some(resolved) = resolve_relative_url(&resp.final_url, &nr) else {
                break;
            };
            if Origin::parse(&resolved) != base_origin {
                notices.push("Stopped at a link to another site.".into());
                break;
            }
            if !seen_urls.insert(resolved.clone()) {
                break;
            }
            next_override_url = Some(resolved);
        }
    }

    // Apply optional fields mapping & itemUrl template
    let mapped_rows: Vec<Value> = all_rows
        .into_iter()
        .enumerate()
        .map(|(idx, raw_row)| normalize_web_list_row(def, raw_row, idx))
        .collect();

    json!({
        "ok": true,
        "rows": mapped_rows,
        "truncated": truncated,
        "notices": notices
    })
}

fn parse_link_rel_next(link_hdr: &str) -> Option<String> {
    for part in link_hdr.split(',') {
        if part.contains("rel=\"next\"") || part.contains("rel=next") {
            let start = part.find('<')?;
            let end = part[start + 1..].find('>')?;
            return Some(part[start + 1..start + 1 + end].to_string());
        }
    }
    None
}

fn normalize_web_list_row(def: &WorkTypeDef, raw: Value, idx: usize) -> Value {
    let mapped = if let Some(fm) = def.fields.as_ref().and_then(|v| v.as_object()) {
        apply_field_map(&raw, fm)
    } else {
        raw.clone()
    };
    let obj = mapped.as_object();
    let id = obj
        .and_then(|o| o.get("id").or_else(|| o.get("ID")).or_else(|| o.get("key")))
        .map(value_to_plain_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("row-{}", idx + 1));
    let title = obj
        .and_then(|o| {
            o.get("title")
                .or_else(|| o.get("Title"))
                .or_else(|| o.get("name"))
                .or_else(|| o.get("text"))
        })
        .map(value_to_plain_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());
    let mut url = obj
        .and_then(|o| o.get("url").or_else(|| o.get("href")))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if url.is_none() {
        if let Some(ref tpl) = def.item_url {
            let mut toks = HashMap::new();
            toks.insert("id".into(), id.clone());
            toks.insert("typeId".into(), def.id.clone());
            if let Some(ro) = raw.as_object() {
                for (k, v) in ro {
                    toks.insert(format!("field.{k}"), value_to_plain_string(v));
                }
            }
            if let Ok(u) = substitute_placeholders(tpl, &toks, true) {
                if u.starts_with("http://") || u.starts_with("https://") {
                    url = Some(u);
                }
            }
        }
    }
    json!({
        "id": id,
        "title": title,
        "url": url,
        "fields": raw
    })
}

// ---------------------------------------------------------------------------
// 8. Per-Verb Web Email & Web Messaging (EM-13..20, MS-10..14)
// ---------------------------------------------------------------------------

pub fn call_web_verb(
    sh_home: &Path,
    def: &WorkTypeDef,
    verb: &str,
    params: &Value,
) -> Value {
    if def.kind == "list" && verb == "list" {
        return call_web_list(def);
    }
    let Some(web) = def.web.as_ref().and_then(|v| v.as_object()) else {
        return web_err("bad_args", "Missing web configuration.", false, None);
    };
    let base_url = web.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("");
    let min_interval = web.get("minIntervalMs").and_then(|v| v.as_u64()).unwrap_or(0);

    // Directory minimum query length guard (`MS-13`)
    if def.kind == "messages" && verb == "directory" {
        let q = params.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
        if q.chars().count() < 2 {
            return json!({ "ok": true, "entries": [] });
        }
    }

    let Some(req) = def
        .verbs
        .get(verb)
        .and_then(|v| v.get("request"))
        .and_then(|v| v.as_object())
    else {
        if verb == "health" {
            let fallback = if def.kind == "messages" { "conversations" } else { "list" };
            return call_web_verb(sh_home, def, fallback, params);
        }
        return web_err("unsupported", &format!("Verb '{verb}' is not configured."), false, None);
    };

    let url_tpl = req.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("GET");
    let response_kind = req
        .get("response")
        .and_then(|v| v.as_str())
        .unwrap_or(if verb == "attachment" || verb == "photo" { "binary" } else { "json" });
    let extra_hdrs = req.get("headers").and_then(|v| v.as_object());

    // Offsite `{attUrl}` / `{photoUrl}` must be fetched WITHOUT credentials (`EM-18`, `§8.5`)
    let is_offsite_binary = (verb == "attachment" || verb == "photo")
        && (url_tpl == "{attUrl}" || url_tpl == "{photoUrl}");

    let mut tokens: HashMap<String, String> = HashMap::new();
    tokens.insert("typeId".into(), def.id.clone());
    if let Some(pobj) = params.as_object() {
        for (k, v) in pobj {
            tokens.insert(k.clone(), value_to_plain_string(v));
        }
    }
    if let Some(since_fmt) = req.get("sinceFormat").and_then(|v| v.as_str()) {
        if !tokens.contains_key("since") && params.get("sinceDays").is_some() {
            let days = params.get("sinceDays").and_then(|v| v.as_u64()).unwrap_or(14);
            let ts_ms = now_epoch_ms().saturating_sub(days * 86_400_000);
            let formatted = match since_fmt {
                "epoch-s" => (ts_ms / 1000).to_string(),
                "epoch-ms" => ts_ms.to_string(),
                "iso-date" => "2026-12-01".to_string(),
                _ => "2026-12-01T00:00:00Z".to_string(),
            };
            tokens.insert("since".into(), formatted);
        }
    }

    // Check if offsite binary URL differs from baseUrl origin
    let allow_secrets = if is_offsite_binary {
        let target_u = tokens
            .get(if verb == "attachment" { "attUrl" } else { "photoUrl" })
            .map(|s| s.as_str())
            .unwrap_or("");
        Origin::parse(target_u) == Origin::parse(base_url)
    } else {
        true
    };

    let headers = match prepare_headers(def, extra_hdrs, allow_secrets) {
        Ok(h) => h,
        Err(e) => return e,
    };

    // Binary attachment (`EM-15`) or json-base64 attachment (`EM-16`)
    if verb == "attachment" {
        let req_url = match expand_url_template(url_tpl, Some(base_url), &tokens, true) {
            Ok(u) => u,
            Err(m) => return web_err("bad_args", &m, false, None),
        };
        let cap = req
            .get("maxBytes")
            .and_then(|v| v.as_u64())
            .map(|n| (n as usize).min(MAX_ATTACHMENT_BYTES))
            .unwrap_or(MAX_ATTACHMENT_BYTES);

        if response_kind == "json-base64" {
            let b64_cap = (cap * 14) / 10 + 65536;
            let resp = match http_request(&def.id, method, &req_url, &headers, None, b64_cap, def.budget_seconds, None) {
                Ok(r) => r,
                Err(e) => return e,
            };
            if let Some(err) = map_http_status_error(resp.status, verb) {
                return err;
            }
            let Ok(doc) = serde_json::from_slice::<Value>(&resp.body) else {
                return web_err("protocol", "Invalid json-base64 attachment response.", false, None);
            };
            let data_path = req.get("dataPath").and_then(|v| v.as_str()).unwrap_or("contentBytes");
            let b64 = eval_jsonpath_first(&doc, data_path)
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let decoded = match base64_decode(b64) {
                Ok(b) => b,
                Err(m) => return web_err("protocol", &m, false, None),
            };
            if decoded.len() > cap {
                return web_err("too_large", &format!("The file is larger than {} MB.", cap / (1024 * 1024)), false, None);
            }
            let raw_name = params
                .get("name")
                .and_then(|v| v.as_str())
                .or_else(|| doc.get("name").and_then(|v| v.as_str()))
                .unwrap_or("attachment");
            let dest_dir = params
                .get("destDir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .unwrap_or_else(|| sh_home.join("downloads"));
            let saved = match save_attachment_no_overwrite(&dest_dir, raw_name, &decoded) {
                Ok(p) => p,
                Err(m) => return web_err("internal", &m, false, None),
            };
            // Cache attachment bytes (WC-09)
            if let (Some(mid), Some(aid)) = (
                params.get("id").and_then(|v| v.as_str()),
                params.get("attId").and_then(|v| v.as_str()),
            ) {
                let _ = workcache::write_attachment(
                    sh_home,
                    &def.id,
                    mid,
                    aid,
                    &decoded,
                    if def.cache_days == 0 { 30 } else { def.cache_days },
                    if def.cache_max_mb == 0 { 200 } else { def.cache_max_mb },
                    None,
                );
            }
            return json!({
                "ok": true,
                "path": saved.to_string_lossy().to_string(),
                "name": sanitize_attachment_name(raw_name),
                "size": decoded.len()
            });
        } else {
            let tmp_bin = sh_home
                .join("tmp")
                .join(format!("att-{}-{}.bin", def.id, now_epoch_ms()));
            let resp = match http_request(
                &def.id,
                method,
                &req_url,
                &headers,
                None,
                cap,
                def.budget_seconds,
                Some(&tmp_bin),
            ) {
                Ok(r) => r,
                Err(e) => return e,
            };
            if let Some(err) = map_http_status_error(resp.status, verb) {
                let _ = fs::remove_file(&tmp_bin);
                return err;
            }
            let bytes = fs::read(&tmp_bin).unwrap_or_default();
            let _ = fs::remove_file(&tmp_bin);
            let cd_name = resp
                .headers
                .get("content-disposition")
                .and_then(|cd| parse_content_disposition_filename(cd));
            let raw_name = params
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or(cd_name.as_deref())
                .unwrap_or("attachment");
            let dest_dir = params
                .get("destDir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .unwrap_or_else(|| sh_home.join("downloads"));
            let saved = match save_attachment_no_overwrite(&dest_dir, raw_name, &bytes) {
                Ok(p) => p,
                Err(m) => return web_err("internal", &m, false, None),
            };
            if let (Some(mid), Some(aid)) = (
                params.get("id").and_then(|v| v.as_str()),
                params.get("attId").and_then(|v| v.as_str()),
            ) {
                let _ = workcache::write_attachment(
                    sh_home,
                    &def.id,
                    mid,
                    aid,
                    &bytes,
                    if def.cache_days == 0 { 30 } else { def.cache_days },
                    if def.cache_max_mb == 0 { 200 } else { def.cache_max_mb },
                    None,
                );
            }
            return json!({
                "ok": true,
                "path": saved.to_string_lossy().to_string(),
                "name": sanitize_attachment_name(raw_name),
                "size": bytes.len()
            });
        }
    }

    // Messaging avatar photo (`MS-14`)
    if verb == "photo" {
        let uid = params.get("userId").and_then(|v| v.as_str()).unwrap_or("unknown");
        let avatar_dir = sh_home.join("cache").join("avatars").join(&def.id);
        let _ = fs::create_dir_all(&avatar_dir);
        let req_url = match expand_url_template(url_tpl, Some(base_url), &tokens, true) {
            Ok(u) => u,
            Err(m) => return web_err("bad_args", &m, false, None),
        };
        let resp = match http_request(&def.id, method, &req_url, &headers, None, MAX_PHOTO_BYTES, 30, None) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if resp.status == 404 || resp.status == 410 || resp.body.is_empty() {
            let _ = fs::write(avatar_dir.join(format!("{uid}.none")), b"1");
            return json!({ "ok": true, "none": true, "cacheDays": 7 });
        }
        if let Some(err) = map_http_status_error(resp.status, verb) {
            let _ = fs::write(avatar_dir.join(format!("{uid}.fail")), b"1");
            return err;
        }
        let Some(ext) = detect_image_magic(&resp.body) else {
            let _ = fs::write(avatar_dir.join(format!("{uid}.fail")), b"not-image");
            return web_err("protocol", "Photo response was not a valid image.", false, None);
        };
        let out_path = avatar_dir.join(format!("{uid}.{ext}"));
        let _ = fs::write(&out_path, &resp.body);
        return json!({
            "ok": true,
            "path": out_path.to_string_lossy().to_string(),
            "ext": ext
        });
    }

    // JSON verbs: health, get, list, conversations, messages, directory
    if verb == "health" {
        let req_url = match expand_url_template(url_tpl, Some(base_url), &tokens, false) {
            Ok(u) => u,
            Err(m) => return web_err("bad_args", &m, false, None),
        };
        let resp = match http_request(&def.id, method, &req_url, &headers, None, MAX_TEXT_RESPONSE_BYTES, 30, None) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Some(err) = map_http_status_error(resp.status, verb) {
            return err;
        }
        let doc = serde_json::from_slice::<Value>(&resp.body).unwrap_or_else(|_| json!({}));
        return json!({ "ok": true, "data": doc });
    }

    if verb == "get" {
        let req_url = match expand_url_template(url_tpl, Some(base_url), &tokens, false) {
            Ok(u) => u,
            Err(m) => return web_err("bad_args", &m, false, None),
        };
        let resp = match http_request(&def.id, method, &req_url, &headers, None, MAX_TEXT_RESPONSE_BYTES, def.budget_seconds, None) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Some(err) = map_http_status_error(resp.status, verb) {
            if resp.status == 404 || resp.status == 410 {
                if let Some(mid) = params.get("id").and_then(|v| v.as_str()) {
                    workcache::delete_entry(sh_home, &def.id, mid, false);
                }
            }
            return err;
        }
        let Ok(doc) = serde_json::from_slice::<Value>(&resp.body) else {
            return web_err("protocol", "Response was not valid JSON.", false, None);
        };
        let obj_path = req.get("objectPath").and_then(|v| v.as_str()).unwrap_or("$");
        let target_obj = eval_jsonpath_first(&doc, obj_path).cloned().unwrap_or(doc);
        let mapped = if let Some(m) = req.get("map").and_then(|v| v.as_object()) {
            apply_field_map(&target_obj, m)
        } else {
            target_obj
        };
        // Write to DPAPI work cache (WC-01 / WC-10)
        if let Some(mid) = params.get("id").and_then(|v| v.as_str()) {
            let _ = workcache::write_entry(
                sh_home,
                &def.id,
                mid,
                &def.kind,
                false,
                &mapped,
                if def.cache_days == 0 { 30 } else { def.cache_days },
                if def.cache_max_mb == 0 { 200 } else { def.cache_max_mb },
                None,
            );
        }
        return json!({ "ok": true, "item": mapped });
    }

    // Paginated array verbs: list (email), conversations, messages, directory
    let rows_path = req.get("rowsPath").and_then(|v| v.as_str()).unwrap_or("$");
    let map_obj = req.get("map").and_then(|v| v.as_object());
    let doc_map = req.get("docMap").and_then(|v| v.as_object());
    let pag = req.get("pagination").and_then(|v| v.as_object());
    let pag_mode = pag.and_then(|p| p.get("mode")).and_then(|v| v.as_str()).unwrap_or("none");
    let cursor_path = pag.and_then(|p| p.get("cursorPath")).and_then(|v| v.as_str()).unwrap_or("");
    let max_pages = pag.and_then(|p| p.get("maxPages")).and_then(|v| v.as_u64()).unwrap_or(10).clamp(1, 50) as usize;

    let mut all_mapped: Vec<Value> = Vec::new();
    let mut doc_extras = Map::new();
    let mut cur_cursor = String::new();
    let mut seen_cursors = HashSet::new();
    let mut truncated = false;
    let mut notices: Vec<String> = Vec::new();
    let per_req_budget = params
        .get("perConversationSeconds")
        .and_then(|v| v.as_u64())
        .unwrap_or(def.budget_seconds);

    for page_idx in 0..max_pages {
        if page_idx > 0 && min_interval > 0 {
            thread::sleep(Duration::from_millis(min_interval));
        }
        tokens.insert("cursor".into(), cur_cursor.clone());
        tokens.insert("page".into(), (page_idx + 1).to_string());
        let req_url = match expand_url_template(url_tpl, Some(base_url), &tokens, false) {
            Ok(u) => u,
            Err(m) => return web_err("bad_args", &m, false, None),
        };
        let resp = match http_request(&def.id, method, &req_url, &headers, None, MAX_TEXT_RESPONSE_BYTES, per_req_budget, None) {
            Ok(r) => r,
            Err(e) => return e,
        };
        if let Some(err) = map_http_status_error(resp.status, verb) {
            return err;
        }
        let Ok(doc) = serde_json::from_slice::<Value>(&resp.body) else {
            return web_err("protocol", "Response was not valid JSON.", false, None);
        };
        if page_idx == 0 {
            if let Some(dm) = doc_map {
                for (k, sel) in dm {
                    set_dotted_key(&mut doc_extras, k, eval_selector(&doc, sel));
                }
            }
        }
        let raw_rows = match select_json_rows(&doc, rows_path) {
            Ok(r) => r,
            Err(m) => return web_err("protocol", &m, false, None),
        };
        for r in raw_rows {
            let m = if let Some(mo) = map_obj {
                apply_field_map(&r, mo)
            } else {
                r
            };
            all_mapped.push(m);
        }
        if all_mapped.len() >= MAX_WEB_ROWS {
            if all_mapped.len() > MAX_WEB_ROWS {
                truncated = true;
            }
            all_mapped.truncate(MAX_WEB_ROWS);
            notices.push("Showing the newest 500 messages.".into());
            break;
        }
        if pag_mode == "cursor" {
            let nxt = eval_jsonpath_first(&doc, cursor_path)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if nxt.is_empty() || !seen_cursors.insert(nxt.clone()) {
                break;
            }
            cur_cursor = nxt;
        } else {
            break;
        }
    }

    // Write list/conversations/messages to DPAPI work cache (WC-01, WC-05, WC-10)
    let cdays = if def.cache_days == 0 { 30 } else { def.cache_days };
    let cmax = if def.cache_max_mb == 0 { 200 } else { def.cache_max_mb };
    if def.kind == "email" && verb == "list" {
        let _ = workcache::write_entry(
            sh_home,
            &def.id,
            "__list__",
            "email",
            false,
            &json!({ "rows": all_mapped, "meta": doc_extras }),
            cdays,
            cmax,
            None,
        );
    } else if def.kind == "messages" && verb == "conversations" {
        let _ = workcache::write_entry(
            sh_home,
            &def.id,
            "__list__",
            "messages",
            true,
            &json!({ "rows": all_mapped, "meta": doc_extras }),
            cdays,
            cmax,
            None,
        );
    } else if def.kind == "messages" && verb == "messages" {
        if let Some(cid) = params.get("convId").and_then(|v| v.as_str()) {
            let _ = workcache::write_entry(
                sh_home,
                &def.id,
                cid,
                "messages",
                true,
                &json!({ "messages": all_mapped }),
                cdays,
                cmax,
                None,
            );
        }
    }

    json!({
        "ok": true,
        "rows": all_mapped,
        "meta": Value::Object(doc_extras),
        "truncated": truncated,
        "notices": notices
    })
}

fn parse_content_disposition_filename(cd: &str) -> Option<String> {
    for part in cd.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("filename=").or_else(|| p.strip_prefix("FILENAME=")) {
            let trimmed = rest.trim().trim_matches('"').trim_matches('\'');
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Detect PNG, JPEG, GIF, WebP, or BMP signature regardless of Content-Type (`MS-14`).
pub fn detect_image_magic(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 3 && &bytes[..3] == b"\xff\xd8\xff" {
        return Some("jpg");
    }
    if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        return Some("bmp");
    }
    None
}

/// Minimal standard base64 decoder (zero external crate dependency).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("Invalid base64 character.".into()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    fn repo_web_stub() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("e2e")
            .join("stubs")
            .join("web_stub.py")
    }

    struct StubGuard {
        child: std::process::Child,
        port1: u16,
        port2: u16,
    }

    impl StubGuard {
        fn start() -> Self {
            let py = if cfg!(windows) { "python" } else { "python3" };
            let mut child = Command::new(py)
                .arg(repo_web_stub())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn web_stub.py");
            let stdout = child.stdout.take().unwrap();
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            reader.read_line(&mut line).expect("read web_stub ports");
            let info: Value = serde_json::from_str(&line).expect("parse web_stub ports");
            Self {
                child,
                port1: info["port"].as_u64().unwrap() as u16,
                port2: info["port2"].as_u64().unwrap() as u16,
            }
        }
    }

    impl Drop for StubGuard {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn base_web_list_def(id: &str, web: Value) -> WorkTypeDef {
        serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": id,
            "label": id,
            "kind": "list",
            "source": "web",
            "enabled": true,
            "budgetSeconds": 30,
            "web": web
        }))
        .unwrap()
    }

    #[test]
    fn wb_01_to_18_and_em_13_to_20_and_ms_10_to_14_and_wc_10_live_web_stub() {
        std::env::set_var("SH_TEST_MEMORY_SECRETS", "1");
        let stub = StubGuard::start();
        let base = format!("http://127.0.0.1:{}", stub.port1);
        let home = std::env::temp_dir().join(format!("sh-webconn-{}", now_epoch_ms()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();

        // WB-18: JSONPath validation & rows auto-detect
        assert!(parse_jsonpath("$.data[?(@.id==1)]").is_err());
        assert!(parse_jsonpath("$..items").is_err());
        let sample = json!({ "meta": { "tags": ["a"] }, "data": { "rows": [{"id": 1}, {"id": 2}, {"id": 3}] } });
        let auto = auto_detect_rows_paths(&sample);
        assert_eq!(auto[0].0, "$.data.rows");
        assert_eq!(auto[0].1, 3);

        // WB-01: json + page pagination (25 + 25 + 10 = 60 rows)
        let d1 = base_web_list_def(
            "wb-paged",
            json!({
                "url": format!("{base}/list/paged?page={{page}}&pageSize={{pageSize}}"),
                "format": "json",
                "rowsPath": "$.items",
                "pagination": { "mode": "page", "start": 1, "pageSize": 25, "maxPages": 10 }
            }),
        );
        let r1 = call_web_list(&d1);
        assert_eq!(r1["ok"], true);
        assert_eq!(r1["rows"].as_array().unwrap().len(), 60);

        // WB-02: nextLink stops at offsite link with notice
        let d2 = base_web_list_def(
            "wb-next",
            json!({
                "url": format!("{base}/list/nextlink?p=1"),
                "format": "json",
                "rowsPath": "$.items",
                "pagination": { "mode": "nextLink", "nextPath": "$.next", "maxPages": 5 }
            }),
        );
        let r2 = call_web_list(&d2);
        assert_eq!(r2["rows"].as_array().unwrap().len(), 1);
        assert!(r2["notices"].to_string().contains("Stopped at a link to another site."));

        // WB-03: cursor stops on repeat
        let d3 = base_web_list_def(
            "wb-cursor",
            json!({
                "url": format!("{base}/list/cursor?cursor={{cursor}}&repeat=1"),
                "format": "json",
                "rowsPath": "$.items",
                "pagination": { "mode": "cursor", "cursorPath": "$.nextCursor", "maxPages": 10 }
            }),
        );
        let r3 = call_web_list(&d3);
        assert_eq!(r3["rows"].as_array().unwrap().len(), 2);

        // WB-04: 500-row cap + truncated notice
        let d4 = base_web_list_def(
            "wb-many",
            json!({
                "url": format!("{base}/list/many?page={{page}}"),
                "format": "json",
                "rowsPath": "$.items",
                "pagination": { "mode": "page", "start": 1, "pageSize": 25, "maxPages": 50 }
            }),
        );
        let r4 = call_web_list(&d4);
        assert_eq!(r4["rows"].as_array().unwrap().len(), 500);
        assert_eq!(r4["truncated"], true);

        // WB-05: CSV semicolon + BOM + quotes
        let d5 = base_web_list_def(
            "wb-csv",
            json!({ "url": format!("{base}/list/csv"), "format": "csv", "delimiter": "auto", "header": true }),
        );
        let r5 = call_web_list(&d5);
        assert_eq!(r5["rows"].as_array().unwrap().len(), 2);
        assert_eq!(r5["rows"][0]["title"], "Quoted; Title");
        assert_eq!(r5["rows"][1]["title"], "Second \"Item\"");

        // WB-06: html-table auto picks largest (second) table + resolves .href
        let d6 = base_web_list_def(
            "wb-table",
            json!({ "url": format!("{base}/list/tables"), "format": "html-table", "table": { "match": "auto" } }),
        );
        let r6 = call_web_list(&d6);
        assert_eq!(r6["rows"].as_array().unwrap().len(), 3);
        assert_eq!(r6["rows"][0]["fields"]["Title.href"], format!("{base}/items/TB-1"));

        // WB-07: html-links keeps 3 same-origin deduped rows (drops offsite, javascript:, dup)
        let d7 = base_web_list_def(
            "wb-links",
            json!({ "url": format!("{base}/list/links"), "format": "html-links", "links": { "within": "main", "sameOrigin": true } }),
        );
        let r7 = call_web_list(&d7);
        assert_eq!(r7["rows"].as_array().unwrap().len(), 3);

        // WB-08: auth header missing secret -> auth without request; set secret -> ok
        let mut d8 = base_web_list_def(
            "wb-auth",
            json!({
                "url": format!("{base}/auth/check"),
                "format": "json",
                "rowsPath": "$.items",
                "auth": "header",
                "headers": { "Authorization": "Bearer {secret:API_TOK}" }
            }),
        );
        d8.secrets = vec![crate::connectors::SecretDecl {
            name: "API_TOK".into(),
            label: "API Token".into(),
            required: true,
        }];
        let r8_miss = call_web_list(&d8);
        assert_eq!(r8_miss["error"]["code"], "auth");
        secrets::write_secret("wb-auth", "API_TOK", "secret-ok").unwrap();
        let r8_ok = call_web_list(&d8);
        assert_eq!(r8_ok["ok"], true);

        // WB-09: Cross-origin redirect drops Authorization header
        let d9 = base_web_list_def(
            "wb-auth",
            json!({
                "url": format!("{base}/redirect/cross-origin"),
                "format": "json",
                "rowsPath": "$.items",
                "auth": "header",
                "headers": { "Authorization": "Bearer {secret:API_TOK}" }
            }),
        );
        let r9 = call_web_list(&d9);
        assert_eq!(r9["ok"], true);
        assert_eq!(r9["rows"][0]["fields"]["sawAuth"], false, "secret header must be dropped cross-origin");

        // WB-10: https -> http redirect refused
        assert!(check_redirect_safety("https://corp.example/api", "http://corp.example/api").is_err());

        // WB-11: 429 Retry-After 1 waits and succeeds
        let d11 = base_web_list_def(
            "wb-r2",
            json!({ "url": format!("{base}/rate/retry2"), "format": "json", "rowsPath": "$.items" }),
        );
        let r11 = call_web_list(&d11);
        assert_eq!(r11["ok"], true);
        assert_eq!(r11["rows"][0]["id"], "R-1");

        // WB-12: 429 Retry-After 120 -> rate_limited with retryAfterSeconds=120
        let d12 = base_web_list_def(
            "wb-r120",
            json!({ "url": format!("{base}/rate/retry120"), "format": "json", "rowsPath": "$.items" }),
        );
        let r12 = call_web_list(&d12);
        assert_eq!(r12["error"]["code"], "rate_limited");
        assert_eq!(r12["error"]["retryAfterSeconds"], 120);

        // WB-13: 12 MB response -> too_large
        let d13 = base_web_list_def(
            "wb-huge",
            json!({ "url": format!("{base}/huge"), "format": "json", "rowsPath": "$.items" }),
        );
        let r13 = call_web_list(&d13);
        assert_eq!(r13["error"]["code"], "too_large");

        // WB-14 / WB-15 / WB-17: browser auth origin rules + hideSiteChromeCss @import refusal
        assert!(!may_inject_browser_extractor("https://app.example/x", "https://login.idp.example/auth"));
        assert!(!is_browser_auth_nav_allowed("https://app.example/x", "https://evil.example/y", &[]));
        let mut d17 = base_web_list_def("wb-css", json!({ "url": format!("{base}/list/paged") }));
        d17.hide_site_chrome_css = "@import url(https://evil.test/x.css);".into();
        assert!(validate_web_def(&d17).is_err());

        // EM-13..20 + WC-10: Web email list, get, binary attachment, >50 MB cap, json-base64, offsite att no-auth, DPAPI cache
        let email_def: WorkTypeDef = serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": "web-mail",
            "label": "Web mail",
            "kind": "email",
            "source": "web",
            "enabled": true,
            "budgetSeconds": 30,
            "cacheDays": 30,
            "cacheMaxMB": 200,
            "web": {
                "baseUrl": base,
                "auth": "header",
                "headers": { "Authorization": "Bearer {secret:MAIL_TOK}", "X-Require-Auth": "1" }
            },
            "secrets": [{ "name": "MAIL_TOK", "label": "Mail token", "required": true }],
            "verbs": {
                "list": {
                    "request": {
                        "url": "/mail/messages?cursor={cursor}&since={since}",
                        "rowsPath": "$.messages",
                        "sinceFormat": "iso",
                        "docMap": { "me.addresses": "$.me.addresses" },
                        "pagination": { "mode": "cursor", "cursorPath": "$.nextCursor", "maxPages": 5 },
                        "map": {
                            "id": "$.id",
                            "subject": "$.subject",
                            "received": "$.receivedAt",
                            "from.name": "$.sender.name",
                            "from.address": "$.sender.email",
                            "unread": { "path": "$.isRead", "truth": ["false"] }
                        }
                    }
                },
                "get": {
                    "request": {
                        "url": "/mail/messages/{id}",
                        "map": {
                            "id": "$.id",
                            "subject": "$.subject",
                            "html": "$.body.html",
                            "text": "$.body.text",
                            "to": { "path": "$.to", "items": { "name": "$.name", "address": "$.address" } },
                            "attachments": { "path": "$.attachments", "items": { "id": "$.id", "name": "$.name", "url": "$.url" } }
                        }
                    }
                },
                "attachment": {
                    "request": { "url": "/mail/attachments/bin", "response": "binary" }
                }
            }
        }))
        .unwrap();
        assert!(validate_web_def(&email_def).is_ok());

        // EM-17: missing secret -> auth without request
        let em_no_sec = call_web_verb(&home, &email_def, "list", &json!({ "sinceDays": 14 }));
        assert_eq!(em_no_sec["error"]["code"], "auth");
        secrets::write_secret("web-mail", "MAIL_TOK", "secret-ok").unwrap();

        // EM-13: cursor-paged web email list + isRead inversion
        let em_list = call_web_verb(&home, &email_def, "list", &json!({ "sinceDays": 14 }));
        assert_eq!(em_list["ok"], true);
        assert_eq!(em_list["rows"].as_array().unwrap().len(), 3);
        assert_eq!(em_list["rows"][0]["unread"], true);
        assert_eq!(em_list["rows"][2]["unread"], false);

        // EM-14 + WC-10: web email get + DPAPI cache written + 404 -> not_found
        let em_get = call_web_verb(&home, &email_def, "get", &json!({ "id": "m-1" }));
        assert_eq!(em_get["ok"], true);
        assert!(em_get["item"]["html"].as_str().unwrap().contains("Hello team!"));
        assert!(workcache::read_entry(&home, "web-mail", "m-1", false, false, None).is_some());
        let em_404 = call_web_verb(&home, &email_def, "get", &json!({ "id": "missing" }));
        assert_eq!(em_404["error"]["code"], "not_found");

        // EM-15: binary attachment sanitises CON.txt -> _CON.txt without overwriting
        let dl_dir = home.join("dl");
        let a1 = call_web_verb(&home, &email_def, "attachment", &json!({ "id": "m-1", "attId": "a1", "destDir": dl_dir.to_string_lossy() }));
        assert_eq!(a1["ok"], true);
        assert_eq!(a1["name"], "_CON.txt");
        let a2 = call_web_verb(&home, &email_def, "attachment", &json!({ "id": "m-1", "attId": "a1", "destDir": dl_dir.to_string_lossy() }));
        assert!(a2["path"].as_str().unwrap().ends_with("_CON (1).txt"));

        // EM-15 huge (>50 MB) -> too_large
        let mut huge_mail = email_def.clone();
        huge_mail.verbs.insert("attachment".into(), json!({ "request": { "url": "/mail/attachments/huge", "response": "binary" } }));
        let ah = call_web_verb(&home, &huge_mail, "attachment", &json!({ "id": "m-1", "attId": "big", "destDir": dl_dir.to_string_lossy() }));
        assert_eq!(ah["error"]["code"], "too_large");

        // EM-16: json-base64 attachment
        let mut b64_mail = email_def.clone();
        b64_mail.verbs.insert("attachment".into(), json!({ "request": { "url": "/mail/attachments/b64", "response": "json-base64", "dataPath": "$.contentBytes" } }));
        let ab = call_web_verb(&home, &b64_mail, "attachment", &json!({ "id": "m-1", "attId": "b64", "destDir": dl_dir.to_string_lossy() }));
        assert_eq!(ab["ok"], true);
        assert_eq!(fs::read(ab["path"].as_str().unwrap()).unwrap(), b"DECODED-B64-PAYLOAD");

        // EM-18: offsite {attUrl} fetched WITHOUT Authorization header
        let mut off_mail = email_def.clone();
        off_mail.verbs.insert("attachment".into(), json!({ "request": { "url": "{attUrl}", "response": "binary" } }));
        let ao = call_web_verb(
            &home,
            &off_mail,
            "attachment",
            &json!({ "id": "m-1", "attId": "off", "attUrl": format!("http://127.0.0.1:{}/offsite-att", stub.port2), "destDir": dl_dir.to_string_lossy() }),
        );
        assert_eq!(ao["ok"], true);
        assert_eq!(fs::read(ao["path"].as_str().unwrap()).unwrap(), b"OFFSITE-OK-NO-AUTH");

        // EM-19: validation refuses missing required get mapping
        let mut bad_mail = email_def.clone();
        bad_mail.verbs.insert("get".into(), json!({ "request": { "url": "/mail/messages/{id}", "map": { "id": "$.id" } } }));
        assert_eq!(
            validate_web_def(&bad_mail).unwrap_err(),
            "get: map html or text to a field of the response."
        );

        // MS-10..14: Web messaging conversations, messages, 404, directory >=2 chars, photo magic/404/fail
        let msg_def: WorkTypeDef = serde_json::from_value(json!({
            "schemaVersion": 1,
            "id": "web-msg",
            "label": "Web chat",
            "kind": "messages",
            "source": "web",
            "enabled": true,
            "budgetSeconds": 20,
            "web": { "baseUrl": base, "auth": "none" },
            "verbs": {
                "conversations": {
                    "request": {
                        "url": "/msg/conversations",
                        "rowsPath": "$.conversations",
                        "docMap": { "me.id": "$.me.id", "complete": "$.complete" },
                        "map": {
                            "id": "$.id",
                            "title": "$.title",
                            "type": { "path": "$.kind", "map": { "room": "group", "direct": "chat" }, "default": "group" }
                        }
                    }
                },
                "messages": {
                    "request": {
                        "url": "/msg/conversations/{convId}/messages",
                        "rowsPath": "$.messages",
                        "map": { "id": "$.id", "time": "$.time", "from.name": "$.from.name", "from.id": "$.from.id", "text": "$.text" }
                    }
                },
                "directory": {
                    "request": { "url": "/msg/directory?q={query}", "rowsPath": "$.entries" }
                },
                "photo": {
                    "request": { "url": "/msg/photos/{userId}", "response": "binary" }
                }
            }
        }))
        .unwrap();
        assert!(validate_web_def(&msg_def).is_ok());

        let mc = call_web_verb(&home, &msg_def, "conversations", &json!({}));
        assert_eq!(mc["ok"], true);
        assert_eq!(mc["meta"]["me"]["id"], "u-me");
        assert_eq!(mc["rows"][0]["type"], "group");
        assert_eq!(mc["rows"][1]["type"], "chat");

        let mm1 = call_web_verb(&home, &msg_def, "messages", &json!({ "convId": "c-1" }));
        assert_eq!(mm1["ok"], true);
        assert_eq!(mm1["rows"].as_array().unwrap().len(), 2);
        assert!(workcache::read_entry(&home, "web-msg", "c-1", true, false, None).is_some());

        let mm44 = call_web_verb(&home, &msg_def, "messages", &json!({ "convId": "c-44" }));
        assert_eq!(mm44["error"]["code"], "not_found");

        // MS-13: directory < 2 chars returns empty without calling
        let md_short = call_web_verb(&home, &msg_def, "directory", &json!({ "query": "a" }));
        assert_eq!(md_short["entries"].as_array().unwrap().len(), 0);
        let md_ok = call_web_verb(&home, &msg_def, "directory", &json!({ "query": "ada" }));
        assert_eq!(md_ok["rows"].as_array().unwrap().len(), 1);

        // MS-14: photo PNG valid, 404 -> none, text -> protocol (.fail)
        let p2 = call_web_verb(&home, &msg_def, "photo", &json!({ "userId": "u-2" }));
        assert_eq!(p2["ok"], true);
        assert_eq!(p2["ext"], "png");
        let p3 = call_web_verb(&home, &msg_def, "photo", &json!({ "userId": "u-3" }));
        assert_eq!(p3["none"], true);
        let p4 = call_web_verb(&home, &msg_def, "photo", &json!({ "userId": "u-4" }));
        assert_eq!(p4["error"]["code"], "protocol");

        let _ = fs::remove_dir_all(&home);
    }
}
