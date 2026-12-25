//! File & folder previews, Antigravity `brain/<cid>` artifact discovery, Git repo summary,
//! and safe artifact downloads (`FVW-01..03`, `RPN-04..06`, `LNK-03..04`).

use crate::config::user_home;
use crate::sessions;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use crc32fast::Hasher as Crc32;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_TEXT_PREVIEW: u64 = 2 * 1024 * 1024; // 2 MB (`FVW-01`)
const MAX_MEDIA_PREVIEW: u64 = 40 * 1024 * 1024; // 40 MB (`FVW-01`)

const PROGRAM_EXTS: &[&str] = &[
    "exe", "msi", "com", "scr", "lnk", "dll", "cpl", "msc", "pif", "jar",
];
const SCRIPT_EXTS: &[&str] = &[
    "ps1", "psm1", "psd1", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "wsh", "py", "pyw",
    "sh", "rb", "pl",
];
const CODE_EXTS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "svelte", "py", "ps1", "psm1", "json", "toml", "yaml", "yml",
    "xml", "css", "scss", "sql", "c", "h", "cpp", "hpp", "cs", "go", "java", "kt", "swift", "sh",
    "bat", "cmd", "vbs", "ini", "cfg", "dockerfile",
];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico"];
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "ogg", "m4a", "flac", "aac"];
const VIDEO_EXTS: &[&str] = &["mp4", "webm", "mov", "mkv", "avi", "mts", "m2ts"];
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn is_program_ext(ext: &str) -> bool {
    PROGRAM_EXTS.contains(&ext)
}

pub fn is_script_ext(ext: &str) -> bool {
    SCRIPT_EXTS.contains(&ext)
}

fn detect_binary_sample(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let n = f.read(&mut buf).unwrap_or(0);
    buf[..n].contains(&0)
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn normalize_file_ref(raw: &str) -> String {
    let mut s = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`').trim().to_string();
    if let Some(rest) = s.strip_prefix("file:///").or_else(|| s.strip_prefix("FILE:///")) {
        s = percent_decode(rest);
    } else if let Some(rest) = s.strip_prefix("file://").or_else(|| s.strip_prefix("FILE://")) {
        s = percent_decode(rest);
    }
    if cfg!(windows) {
        if let Some(rest) = s.strip_prefix('/') {
            if rest.as_bytes().get(1) == Some(&b':') {
                s = rest.to_string();
            }
        }
        if s.as_bytes().get(1) == Some(&b':') {
            s = s.replace('/', "\\");
        }
    }
    s
}

/// Resolve an absolute, relative, or bare filename reference against `cwd` and `brain/<conv_id>`.
pub fn resolve_artifact_path(
    raw_path: &str,
    cwd: Option<&str>,
    conv_id: Option<&str>,
) -> PathBuf {
    let normalized = normalize_file_ref(raw_path);
    if normalized.is_empty() {
        return PathBuf::from(raw_path);
    }
    let direct = PathBuf::from(&normalized);
    if direct.exists() {
        return direct;
    }

    let rel_clean = normalized
        .trim_start_matches(".\\")
        .trim_start_matches("./")
        .replace('/', "\\");

    if let Some(base) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
        let base_path = Path::new(base);
        let joined = base_path.join(&rel_clean);
        if joined.exists() {
            return joined;
        }
    }

    let file_name = Path::new(&rel_clean)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    if let Some(cid) = conv_id.map(str::trim).filter(|s| !s.is_empty()) {
        if !file_name.is_empty() {
            if let Some(brain_dir) = sessions::resolve_session_dir(cid) {
                let brain_candidate = brain_dir.join(&file_name);
                if brain_candidate.exists() {
                    return brain_candidate;
                }
            }
        }
    }

    if let Some(base) = cwd.map(str::trim).filter(|s| !s.is_empty()) {
        let root = PathBuf::from(base);
        if root.is_dir() && !file_name.is_empty() {
            let target_suffix = format!("\\{}", rel_clean.to_ascii_lowercase());
            let target_name = file_name.to_ascii_lowercase();
            let mut queue = VecDeque::new();
            queue.push_back((root, 0usize));
            let mut visited = 0usize;
            while let Some((dir, depth)) = queue.pop_front() {
                if depth > 5 || visited >= 4000 {
                    break;
                }
                let Ok(rd) = fs::read_dir(&dir) else {
                    continue;
                };
                for ent in rd.flatten() {
                    visited += 1;
                    if visited >= 4000 {
                        break;
                    }
                    let p = ent.path();
                    let name = ent.file_name().to_string_lossy().to_string();
                    let low_name = name.to_ascii_lowercase();
                    if p.is_dir() {
                        if matches!(
                            low_name.as_str(),
                            ".git" | "node_modules" | "target" | ".venv" | "__pycache__" | "dist" | "build"
                        ) {
                            continue;
                        }
                        queue.push_back((p, depth + 1));
                    } else if p.is_file() {
                        if rel_clean.contains('\\') {
                            let full_low = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
                            if full_low.ends_with(&target_suffix) {
                                return p;
                            }
                        } else if low_name == target_name {
                            return p;
                        }
                    }
                }
            }
        }
    }

    direct
}

/// Preview a local file (`FVW-01`): resolves relative/bare filenames when context is provided.
pub fn preview_file_in_context(
    raw_path: &str,
    cwd: Option<&str>,
    conv_id: Option<&str>,
) -> Value {
    let resolved = resolve_artifact_path(raw_path, cwd, conv_id);
    preview_file_path(&resolved, raw_path)
}

/// Preview a local file (`FVW-01`): detects kind, caps text at 2 MB and inline images at 8 MB.
pub fn preview_file(raw_path: &str) -> Value {
    let path = PathBuf::from(normalize_file_ref(raw_path));
    preview_file_path(&path, raw_path)
}

fn preview_file_path(path: &Path, raw_path: &str) -> Value {
    let path = path.to_path_buf();
    if !path.exists() {
        return json!({
            "exists": false,
            "path": raw_path,
            "kind": "missing",
            "error": "Path not found on disk."
        });
    }
    if path.is_dir() {
        return json!({
            "exists": true,
            "isDir": true,
            "path": path.to_string_lossy().to_string(),
            "kind": "folder"
        });
    }

    let meta = match fs::metadata(&path) {
        Ok(m) => m,
        Err(e) => {
            return json!({
                "exists": false,
                "path": raw_path,
                "kind": "error",
                "error": e.to_string()
            });
        }
    };
    let size = meta.len();
    let ext = ext_lower(&path);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(raw_path)
        .to_string();
    let mime = mime_guess::from_path(&path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();

    let is_program = is_program_ext(&ext);
    let is_script = is_script_ext(&ext);

    if is_program {
        return json!({
            "exists": true,
            "path": path.to_string_lossy().to_string(),
            "name": name,
            "size": size,
            "ext": ext,
            "kind": "program",
            "isProgram": true,
            "isScript": false
        });
    }

    // Binary `.ts` is MPEG-TS video; text `.ts` is TypeScript (`FVW-01`)
    let kind = if IMAGE_EXTS.contains(&ext.as_str()) {
        "image"
    } else if ext == "pdf" {
        "pdf"
    } else if VIDEO_EXTS.contains(&ext.as_str()) || (ext == "ts" && detect_binary_sample(&path)) {
        "video"
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        "audio"
    } else if ext == "html" || ext == "htm" {
        "html"
    } else if ext == "md" || ext == "markdown" {
        "markdown"
    } else if ext == "csv" || ext == "tsv" {
        "csv"
    } else if CODE_EXTS.contains(&ext.as_str()) {
        "code"
    } else if detect_binary_sample(&path) {
        "binary"
    } else {
        "text"
    };

    if matches!(kind, "image" | "pdf" | "video" | "audio") {
        let too_large = matches!(kind, "pdf") && size > MAX_MEDIA_PREVIEW;
        if too_large {
            return json!({
                "exists": true,
                "path": path.to_string_lossy().to_string(),
                "name": name,
                "size": size,
                "ext": ext,
                "mime": mime,
                "kind": kind,
                "tooLarge": true,
                "isProgram": false,
                "isScript": false
            });
        }
        // Inline data URI for images up to 8 MB; larger images, audio, and video stream via omega-media://
        let data_url = if kind == "image" && size <= 8 * 1024 * 1024 {
            fs::read(&path)
                .ok()
                .map(|bytes| format!("data:{mime};base64,{}", B64.encode(&bytes)))
        } else {
            None
        };
        return json!({
            "exists": true,
            "path": path.to_string_lossy().to_string(),
            "name": name,
            "size": size,
            "ext": ext,
            "mime": mime,
            "kind": kind,
            "dataUrl": data_url,
            "tooLarge": false,
            "isProgram": false,
            "isScript": false
        });
    }

    if kind == "binary" {
        return json!({
            "exists": true,
            "path": path.to_string_lossy().to_string(),
            "name": name,
            "size": size,
            "ext": ext,
            "mime": mime,
            "kind": "binary",
            "isProgram": false,
            "isScript": false
        });
    }

    // Text / Markdown / Code / CSV / HTML capped at 2 MB (`FVW-01`)
    let truncated = size > MAX_TEXT_PREVIEW;
    let to_read = size.min(MAX_TEXT_PREVIEW) as usize;
    let mut buf = vec![0u8; to_read];
    let text = match File::open(&path).and_then(|mut f| {
        let n = f.read(&mut buf)?;
        buf.truncate(n);
        Ok(String::from_utf8_lossy(&buf).to_string())
    }) {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "exists": true,
                "path": path.to_string_lossy().to_string(),
                "kind": "error",
                "error": e.to_string()
            });
        }
    };

    if kind == "csv" {
        let delim = if ext == "tsv" { '\t' } else { ',' };
        let parsed = parse_delimited_preview(&text, delim, 200);
        return json!({
            "exists": true,
            "path": path.to_string_lossy().to_string(),
            "name": name,
            "size": size,
            "ext": ext,
            "kind": "csv",
            "truncated": truncated,
            "rows": parsed.rows,
            "totalRows": parsed.total_rows,
            "totalCols": parsed.total_cols,
            "text": text,
            "isProgram": false,
            "isScript": false
        });
    }

    json!({
        "exists": true,
        "path": path.to_string_lossy().to_string(),
        "name": name,
        "size": size,
        "ext": ext,
        "mime": mime,
        "kind": kind,
        "truncated": truncated,
        "text": text,
        "isProgram": false,
        "isScript": is_script
    })
}

struct CsvPreview {
    rows: Vec<Vec<String>>,
    total_rows: usize,
    total_cols: usize,
}

fn parse_delimited_preview(text: &str, delim: char, max_rows: usize) -> CsvPreview {
    let mut rows = Vec::new();
    let mut total_rows = 0usize;
    let mut total_cols = 0usize;

    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        total_rows += 1;
        if rows.len() < max_rows {
            let cols = split_csv_line(line, delim);
            if cols.len() > total_cols {
                total_cols = cols.len();
            }
            rows.push(cols);
        }
    }
    CsvPreview {
        rows,
        total_rows,
        total_cols,
    }
}

fn split_csv_line(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if in_q {
            if ch == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                in_q = false;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_q = true;
        } else if ch == delim {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
        i += 1;
    }
    out.push(cur.trim().to_string());
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: u64,
    pub ext: String,
    pub is_program: bool,
    pub is_script: bool,
    pub hidden: bool,
}

/// List a folder for the Right Pane Folder Manager (`FVW-02`).
pub fn list_folder(raw_path: &str, show_hidden: bool) -> Value {
    let path = PathBuf::from(raw_path);
    if !path.is_dir() {
        return json!({
            "exists": false,
            "path": raw_path,
            "entries": [],
            "error": "Folder not found."
        });
    }

    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(&path) {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            let hidden = is_hidden_entry(&p, &name);
            if hidden && !show_hidden {
                continue;
            }
            let meta = ent.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = if is_dir {
                0
            } else {
                meta.as_ref().map(|m| m.len()).unwrap_or(0)
            };
            let modified_ms = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let ext = if is_dir { String::new() } else { ext_lower(&p) };
            let is_program = !is_dir && is_program_ext(&ext);
            let is_script = !is_dir && is_script_ext(&ext);
            entries.push(FolderEntry {
                name,
                path: p.to_string_lossy().to_string(),
                is_dir,
                size,
                modified_ms,
                ext,
                is_program,
                is_script,
                hidden,
            });
        }
    }

    // Folders first, then files, Name ascending (FVW-02)
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let parent = path.parent().map(|p| p.to_string_lossy().to_string());
    json!({
        "exists": true,
        "path": path.to_string_lossy().to_string(),
        "parent": parent,
        "entries": entries
    })
}

fn is_hidden_entry(#[allow(unused_variables)] path: &Path, name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = fs::metadata(path) {
            let attrs = meta.file_attributes();
            // FILE_ATTRIBUTE_HIDDEN (0x2) | FILE_ATTRIBUTE_SYSTEM (0x4)
            if (attrs & 0x6) != 0 {
                return true;
            }
        }
    }
    false
}

/// Auto-surface native Antigravity artifacts written to `brain/<cid>/` (`RPN-04`).
pub fn list_brain_artifacts(conv_id: &str) -> Vec<Value> {
    if conv_id.trim().is_empty() {
        return Vec::new();
    }
    let Some(dir) = sessions::resolve_session_dir(conv_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "scratch" || name.ends_with(".metadata.json") {
                continue;
            }
            let p = ent.path();
            if p.is_file() {
                out.push(json!({
                    "kind": "file",
                    "label": name,
                    "value": p.to_string_lossy().to_string(),
                    "origin": "Antigravity artifact"
                }));
            }
        }
    }
    out
}

/// Git repository summary for Right Pane Repo view (`FVW-03`).
pub fn repo_summary(raw_path: &str) -> Value {
    let path = PathBuf::from(raw_path);
    if !path.is_dir() {
        return json!({ "ok": false, "error": "Repository folder not found." });
    }
    let run_git = |args: &[&str]| -> String {
        let mut cmd = Command::new("git");
        cmd.args(args)
            .current_dir(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };

    let branch = run_git(&["rev-parse", "--abbrev-ref", "HEAD"]);
    let status = run_git(&["status", "--short"]);
    let commits_raw = run_git(&["log", "-n", "8", "--pretty=format:%h|%s|%cr"]);
    let remotes_raw = run_git(&["remote", "-v"]);

    let commits: Vec<Value> = commits_raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut sp = l.splitn(3, '|');
            json!({
                "hash": sp.next().unwrap_or(""),
                "subject": sp.next().unwrap_or(""),
                "when": sp.next().unwrap_or("")
            })
        })
        .collect();
    let remotes: Vec<String> = remotes_raw
        .lines()
        .filter(|l| l.contains("(fetch)"))
        .map(|l| l.trim().to_string())
        .collect();

    json!({
        "ok": true,
        "path": path.to_string_lossy().to_string(),
        "branch": branch,
        "statusLines": status.lines().map(String::from).collect::<Vec<_>>(),
        "commits": commits,
        "remotes": remotes
    })
}

/// Sanitize a download filename (`RPN-06`, `03 §10.1`): <= 120 chars, reserved names prefixed `_`.
pub fn sanitize_download_name(raw: &str) -> String {
    let mut clean: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    clean = clean.trim_matches('.').trim().to_string();
    if clean.is_empty() {
        clean = "download".to_string();
    }
    if clean.chars().count() > 120 {
        clean = clean.chars().take(120).collect();
    }
    let stem = Path::new(&clean)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&clean)
        .to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        clean.insert(0, '_');
    }
    clean
}

pub fn downloads_dir() -> PathBuf {
    if let Ok(d) = std::env::var("SH_DOWNLOADS_DIR") {
        let t = d.trim();
        if !t.is_empty() {
            return PathBuf::from(t);
        }
    }
    user_home().join("Downloads")
}

/// Allocate a unique non-overwriting file path (`name.ext`, `name (1).ext`, ...) (`RPN-06`).
pub fn unique_download_path(dir: &Path, filename: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let safe = sanitize_download_name(filename);
    let p = Path::new(&safe);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = p.extension().and_then(|e| e.to_str());

    for n in 0u32..1000 {
        let candidate_name = match (n, ext) {
            (0, Some(e)) => format!("{stem}.{e}"),
            (0, None) => stem.to_string(),
            (k, Some(e)) => format!("{stem} ({k}).{e}"),
            (k, None) => format!("{stem} ({k})"),
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err("Could not allocate unique download filename.".to_string())
}

/// Download a file, folder (as uncompressed STORE zip), or text snippet into Downloads (`RPN-06`).
pub fn download_artifact(
    source_kind: &str,
    source_value: &str,
    suggested_name: &str,
    dest_override: Option<&Path>,
) -> Result<Value, String> {
    let dir = dest_override
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(downloads_dir);

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u32;

    match source_kind {
        "text" => {
            let final_path = match dest_override {
                Some(p) => p.to_path_buf(),
                None => unique_download_path(&dir, suggested_name)?,
            };
            let part = final_path.with_file_name(format!(".harness-partial-{nonce:08x}"));
            let bytes = source_value.as_bytes();
            fs::write(&part, bytes).map_err(|e| e.to_string())?;
            fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
            Ok(json!({
                "path": final_path.to_string_lossy().to_string(),
                "bytes": bytes.len(),
                "kind": "text"
            }))
        }
        "path" => {
            let src = PathBuf::from(source_value);
            if !src.exists() {
                return Err("Source file or folder does not exist.".to_string());
            }
            if src.is_dir() {
                let zip_name = if suggested_name.to_ascii_lowercase().ends_with(".zip") {
                    suggested_name.to_string()
                } else {
                    format!("{suggested_name}.zip")
                };
                let final_path = match dest_override {
                    Some(p) => p.to_path_buf(),
                    None => unique_download_path(&dir, &zip_name)?,
                };
                let part = final_path.with_file_name(format!(".harness-partial-{nonce:08x}"));
                let bytes = write_folder_zip(&src, &part)?;
                fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
                Ok(json!({
                    "path": final_path.to_string_lossy().to_string(),
                    "bytes": bytes,
                    "kind": "zip"
                }))
            } else {
                let final_path = match dest_override {
                    Some(p) => p.to_path_buf(),
                    None => unique_download_path(&dir, suggested_name)?,
                };
                let part = final_path.with_file_name(format!(".harness-partial-{nonce:08x}"));
                let bytes = fs::copy(&src, &part).map_err(|e| e.to_string())?;
                fs::rename(&part, &final_path).map_err(|e| e.to_string())?;
                Ok(json!({
                    "path": final_path.to_string_lossy().to_string(),
                    "bytes": bytes,
                    "kind": "file"
                }))
            }
        }
        _ => Err(format!("Unsupported download source kind '{source_kind}'.")),
    }
}

/// Minimal in-process STORE ZIP writer for folder downloads (`RPN-06`).
fn write_folder_zip(root: &Path, out_path: &Path) -> Result<u64, String> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    collect_files_recursive(root, root, &mut files, 500);

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out_path)
        .map_err(|e| e.to_string())?;

    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;

    for (rel, full) in &files {
        let Ok(data) = fs::read(full) else { continue };
        let name_bytes = rel.as_bytes();
        let mut hasher = Crc32::new();
        hasher.update(&data);
        let crc = hasher.finalize();
        let size = data.len() as u32;

        // Local file header (STORE method = 0)
        let mut lh = Vec::with_capacity(30 + name_bytes.len());
        lh.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        lh.extend_from_slice(&20u16.to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(&crc.to_le_bytes());
        lh.extend_from_slice(&size.to_le_bytes());
        lh.extend_from_slice(&size.to_le_bytes());
        lh.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes());
        lh.extend_from_slice(name_bytes);
        out.write_all(&lh).map_err(|e| e.to_string())?;
        out.write_all(&data).map_err(|e| e.to_string())?;

        // Central directory header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = offset.saturating_add(lh.len() as u32 + size);
    }

    let cd_size = central.len() as u32;
    let count = files.len() as u16;
    out.write_all(&central).map_err(|e| e.to_string())?;

    // End of central directory
    let mut eocd = Vec::with_capacity(22);
    eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&cd_size.to_le_bytes());
    eocd.extend_from_slice(&offset.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    out.write_all(&eocd).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;

    Ok(fs::metadata(out_path).map(|m| m.len()).unwrap_or(0))
}

fn collect_files_recursive(
    base: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        if out.len() >= limit {
            break;
        }
        let p = ent.path();
        if p.is_dir() {
            collect_files_recursive(base, &p, out, limit);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                out.push((rel_str, p));
            }
        }
    }
}

/// Read a media file slice for HTTP 206 Range streaming (`omega-media://` custom protocol).
pub struct MediaSlice {
    pub status: u16,
    pub mime: String,
    pub total_len: u64,
    pub start: u64,
    pub end: u64,
    pub bytes: Vec<u8>,
}

pub fn read_media_range(raw_uri_path: &str, range_header: Option<&str>) -> Result<MediaSlice, (u16, String)> {
    let trimmed = raw_uri_path.trim_start_matches('/');
    let decoded = percent_decode(trimmed);
    let normalized = if cfg!(windows) && decoded.as_bytes().get(1) == Some(&b':') {
        decoded.replace('/', "\\")
    } else if cfg!(not(windows)) && !decoded.starts_with('/') {
        format!("/{decoded}")
    } else {
        decoded
    };
    let path = PathBuf::from(&normalized);
    if !path.is_file() {
        return Err((404, "File not found".to_string()));
    }
    let ext = ext_lower(&path);
    let allowed = IMAGE_EXTS.contains(&ext.as_str())
        || AUDIO_EXTS.contains(&ext.as_str())
        || VIDEO_EXTS.contains(&ext.as_str())
        || ext == "ts"
        || ext == "pdf";
    if !allowed {
        return Err((403, "Unsupported media type".to_string()));
    }
    let meta = fs::metadata(&path).map_err(|e| (500, e.to_string()))?;
    let total_len = meta.len();
    let mime = mime_guess::from_path(&path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();

    if total_len == 0 {
        return Ok(MediaSlice {
            status: 200,
            mime,
            total_len: 0,
            start: 0,
            end: 0,
            bytes: Vec::new(),
        });
    }

    let max_chunk: u64 = 4 * 1024 * 1024;
    let (status, start, end) = if let Some(rh) = range_header.and_then(|s| s.strip_prefix("bytes=")) {
        let first_range = rh.split(',').next().unwrap_or("").trim();
        let (s_str, e_str) = first_range.split_once('-').unwrap_or((first_range, ""));
        if s_str.is_empty() {
            let suffix = e_str.trim().parse::<u64>().unwrap_or(0).min(total_len);
            let start = total_len.saturating_sub(suffix);
            let end = (total_len - 1).min(start + max_chunk - 1);
            (206, start, end)
        } else {
            let start = s_str.trim().parse::<u64>().unwrap_or(0);
            if start >= total_len {
                return Err((416, "Range Not Satisfiable".to_string()));
            }
            let req_end = if e_str.trim().is_empty() {
                (total_len - 1).min(start + max_chunk - 1)
            } else {
                e_str.trim().parse::<u64>().unwrap_or(total_len - 1).min(total_len - 1).min(start + max_chunk - 1)
            };
            (206, start, req_end.max(start))
        }
    } else if total_len <= 64 * 1024 * 1024 {
        (200, 0, total_len - 1)
    } else {
        (206, 0, max_chunk - 1)
    };

    let len = (end - start + 1) as usize;
    let mut f = File::open(&path).map_err(|e| (500, e.to_string()))?;
    f.seek(SeekFrom::Start(start)).map_err(|e| (500, e.to_string()))?;
    let mut buf = vec![0u8; len];
    let n = f.read(&mut buf).map_err(|e| (500, e.to_string()))?;
    buf.truncate(n);
    let actual_end = if n == 0 { start } else { start + (n as u64) - 1 };

    Ok(MediaSlice {
        status,
        mime,
        total_len,
        start,
        end: actual_end,
        bytes: buf,
    })
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let p = PathBuf::from(path);
        let mut cmd = Command::new("explorer.exe");
        if p.is_file() {
            cmd.arg(format!("/select,{}", p.display()));
        } else {
            cmd.arg(p.display().to_string());
        }
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        let p = PathBuf::from(path);
        let mut cmd = Command::new("/usr/bin/open");
        if p.is_file() {
            cmd.arg("-R").arg(&p);
        } else {
            cmd.arg(&p);
        }
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = path;
    }
    Ok(())
}

fn percent_decode_str(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

/// Normalize `file:///` and `file://` URIs to native OS paths,
/// leaving `http://`, `https://`, `mailto:`, and native paths intact.
pub fn normalize_external_target(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("file:///") {
        let rest = &trimmed[8..];
        let without_frag = rest.split(['#', '?']).next().unwrap_or(rest);
        let decoded = percent_decode_str(without_frag);
        #[cfg(windows)]
        return decoded.replace('/', "\\");
        #[cfg(not(windows))]
        {
            if decoded.starts_with('/') {
                return decoded;
            }
            return format!("/{decoded}");
        }
    }
    if lower.starts_with("file://") {
        let rest = &trimmed[7..];
        let without_frag = rest.split(['#', '?']).next().unwrap_or(rest);
        let decoded = percent_decode_str(without_frag);
        #[cfg(windows)]
        {
            if decoded.starts_with('/') {
                return decoded.trim_start_matches('/').replace('/', "\\");
            }
            return format!("\\\\{}", decoded.replace('/', "\\"));
        }
        #[cfg(not(windows))]
        return decoded;
    }
    trimmed.to_string()
}

pub fn is_program_or_script(target: &str) -> bool {
    let norm = normalize_external_target(target);
    let lower = norm.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return false;
    }
    let clean = lower.split(['#', '?']).next().unwrap_or(&lower);
    let ext = Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    PROGRAM_EXTS.contains(&ext) || SCRIPT_EXTS.contains(&ext)
}

pub fn open_external(target: &str) -> Result<(), String> {
    let normalized = normalize_external_target(target);
    if normalized.is_empty() {
        return Err("Empty target.".to_string());
    }
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let op: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = OsStr::new(&normalized)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `op` and `file` are valid NUL-terminated UTF-16 buffers for the duration of the call.
        let rc = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if rc <= 32 {
            return Err(format!("ShellExecuteW failed (code {rc}) for '{normalized}'."));
        }
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg(&normalized)
            .spawn()
            .map_err(|e| format!("open failed for '{normalized}': {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fvw_01_02_rpn_06_preview_csv_folder_and_safe_download() {
        let root = std::env::temp_dir().join(format!(
            "sh-prev-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sub")).unwrap();
        let csv_path = root.join("data.csv");
        fs::write(&csv_path, "name,score\nAlice,95\nBob,88\n").unwrap();
        fs::write(root.join("sub").join("note.txt"), "hello").unwrap();

        let p = preview_file(&csv_path.to_string_lossy());
        assert_eq!(p["kind"], "csv");
        assert_eq!(p["totalRows"], 3);
        assert_eq!(p["totalCols"], 2);

        let dir_res = list_folder(&root.to_string_lossy(), false);
        assert_eq!(dir_res["exists"], true);
        let entries = dir_res["entries"].as_array().unwrap();
        assert_eq!(entries[0]["name"], "sub"); // folder first
        assert_eq!(entries[0]["isDir"], true);

        assert_eq!(sanitize_download_name("CON.txt"), "_CON.txt");
        assert!(sanitize_download_name("a:b*c?d.md").starts_with("a_b_c_d.md"));

        let dl_dir = root.join("dl");
        std::env::set_var("SH_DOWNLOADS_DIR", &dl_dir);
        let r1 = download_artifact("text", "first", "report.txt", None).unwrap();
        let r2 = download_artifact("text", "second", "report.txt", None).unwrap();
        assert_ne!(r1["path"], r2["path"]);
        assert!(r2["path"].as_str().unwrap().contains("(1)"));

        let rz = download_artifact("path", &root.join("sub").to_string_lossy(), "sub", None).unwrap();
        assert_eq!(rz["kind"], "zip");
        assert!(Path::new(rz["path"].as_str().unwrap()).is_file());
        std::env::remove_var("SH_DOWNLOADS_DIR");

        // Resolve nested bare filename and media Range slice
        let media_dir = root.join("source").join("images");
        fs::create_dir_all(&media_dir).unwrap();
        let mp3_path = media_dir.join("song (test).mp3");
        fs::write(&mp3_path, b"ID3-TEST-AUDIO-BYTES").unwrap();
        let prev = preview_file_in_context("song (test).mp3", Some(&root.to_string_lossy()), None);
        assert_eq!(prev["exists"], true);
        assert_eq!(prev["kind"], "audio");
        let slice = read_media_range(&format!("/{}", mp3_path.to_string_lossy()), Some("bytes=4-7")).unwrap();
        assert_eq!(slice.status, 206);
        assert_eq!(slice.bytes, b"TEST");

        // External target normalization & program/script detection
        #[cfg(windows)]
        {
            assert_eq!(
                normalize_external_target("file:///C:/Users/kenny/my%20file.json"),
                r"C:\Users\kenny\my file.json"
            );
            assert_eq!(
                normalize_external_target("file:///C:/working/a.md#L10-L20"),
                r"C:\working\a.md"
            );
        }
        #[cfg(not(windows))]
        {
            assert_eq!(
                normalize_external_target("file:///Users/kenny/my%20file.json"),
                "/Users/kenny/my file.json"
            );
            assert_eq!(
                normalize_external_target("file:///Users/kenny/working/a.md#L10-L20"),
                "/Users/kenny/working/a.md"
            );
        }
        assert_eq!(
            normalize_external_target("https://console.cloud.google.com/?a=1&b=2"),
            "https://console.cloud.google.com/?a=1&b=2"
        );
        assert!(!is_program_or_script("https://example.com/run.ps1"));
        assert!(!is_program_or_script(r"C:\Users\kenny\notes.md"));
        assert!(is_program_or_script(r"C:\working\script.ps1"));
        assert!(is_program_or_script("file:///C:/working/run.py"));

        let _ = fs::remove_dir_all(&root);
    }
}
