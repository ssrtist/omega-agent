//! Offline hybrid streaming voice dictation manager (`voice_start`, `voice_stop`, `voice_status`).
//!
//! Engine chain (`Auto` mode):
//!   1. Local `faster-whisper` streaming sidecar (CUDA / CPU INT8 auto-detect, kept warm after first start)
//!   2. OS native fallback:
//!      - Windows: offline `System.Speech.Recognition` (`MS-1033-80-DESK`, zero Internet / privacy toggle)
//!      - macOS: Apple `Speech.framework` (`SFSpeechRecognizer`, on-device when supported) via bundled `omega-speech`
//!   3. UI falls back to WebView `SpeechRecognition` / platform dictation toast only if local engines fail.

use crate::core::EmitFn;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(windows))]
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const WHISPER_STREAM_PY: &str = r#"import json
import os
import queue
import sys
import threading
import time
import numpy as np
import sounddevice as sd
from faster_whisper import WhisperModel

if sys.platform == "win32":
    import io
    sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", errors="replace", line_buffering=True)
    sys.stdin = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", errors="replace")

SAMPLE_RATE = 16000
BLOCK_FRAMES = 1600  # 100 ms
PARTIAL_INTERVAL_S = 0.55
SILENCE_COMMIT_S = 1.45
MAX_UTTERANCE_S = 18.0
SPEECH_RMS_THRESH = 0.004

write_lock = threading.Lock()
def emit(obj):
    with write_lock:
        sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
        sys.stdout.flush()

def load_model(model_name):
    emit({"type": "state", "state": "loading", "engine": "whisper", "detail": f"Loading Whisper {model_name}..."})
    candidates = []
    try:
        import ctranslate2
        if ctranslate2.get_cuda_device_count() > 0:
            candidates.append(("cuda", "float16"))
            candidates.append(("cuda", "int8_float16"))
    except Exception:
        pass
    candidates.append(("cpu", "int8"))
    last_err = None
    for dev, ctype in candidates:
        try:
            m = WhisperModel(model_name, device=dev, compute_type=ctype)
            # Warm-up micro check on CUDA to catch missing cublas/cudnn early
            if dev == "cuda":
                dummy = np.zeros(SAMPLE_RATE // 4, dtype=np.float32)
                list(m.transcribe(dummy, beam_size=1, language="en")[0])
            return m, dev
        except Exception as e:
            last_err = e
    raise RuntimeError(f"Could not initialize faster-whisper: {last_err}")

class StreamSession:
    def __init__(self, model, device, model_name):
        self.model = model
        self.device = device
        self.model_name = model_name
        self.lock = threading.Lock()
        self.active = False
        self.sid = ""
        self.stream = None
        self.q = queue.Queue()
        self.worker = None

    def _audio_cb(self, indata, frames, time_info, status):
        if self.active:
            self.q.put(indata[:, 0].copy())

    def _transcribe_buf(self, audio, beam_size=1):
        if audio.size < SAMPLE_RATE // 5:
            return ""
        rms = float(np.sqrt(np.mean(audio * audio)))
        if rms < 0.0012:
            return ""
        segs, _ = self.model.transcribe(
            audio,
            beam_size=beam_size,
            language="en",
            vad_filter=True,
            vad_parameters=dict(min_silence_duration_ms=280),
            condition_on_previous_text=False,
        )
        return " ".join(s.text.strip() for s in segs if s.text and s.text.strip()).strip()

    def _loop(self, sid):
        chunks = []
        has_speech = False
        last_speech_t = time.monotonic()
        last_infer_t = 0.0
        last_partial = ""
        utt_start_t = time.monotonic()

        while True:
            with self.lock:
                is_active = self.active and self.sid == sid
            # Drain queued audio blocks
            drained = []
            while True:
                try:
                    drained.append(self.q.get_nowait())
                except queue.Empty:
                    break

            now = time.monotonic()
            for blk in drained:
                chunks.append(blk)
                blk_rms = float(np.sqrt(np.mean(blk * blk)))
                if blk_rms >= SPEECH_RMS_THRESH:
                    if not has_speech:
                        utt_start_t = now
                    has_speech = True
                    last_speech_t = now

            if not is_active:
                # Finalize any unemitted speech cleanly
                if chunks and has_speech:
                    audio = np.concatenate(chunks)
                    try:
                        txt = self._transcribe_buf(audio, beam_size=2)
                        if txt:
                            emit({"type": "final", "sid": sid, "text": txt, "engine": "whisper"})
                    except Exception as e:
                        emit({"type": "state", "state": "error", "sid": sid, "engine": "whisper", "detail": str(e)})
                emit({"type": "state", "state": "idle", "sid": sid, "engine": "whisper", "device": self.device})
                return

            if chunks and has_speech:
                silence_s = now - last_speech_t
                utt_s = now - utt_start_t
                if silence_s >= SILENCE_COMMIT_S or utt_s >= MAX_UTTERANCE_S:
                    audio = np.concatenate(chunks)
                    chunks = []
                    has_speech = False
                    last_partial = ""
                    try:
                        txt = self._transcribe_buf(audio, beam_size=2)
                        if txt:
                            emit({"type": "final", "sid": sid, "text": txt, "engine": "whisper"})
                    except Exception as e:
                        emit({"type": "state", "state": "error", "sid": sid, "engine": "whisper", "detail": str(e)})
                    last_infer_t = time.monotonic()
                elif (now - last_infer_t) >= PARTIAL_INTERVAL_S:
                    audio = np.concatenate(chunks)
                    try:
                        txt = self._transcribe_buf(audio, beam_size=1)
                        if txt and txt != last_partial:
                            last_partial = txt
                            emit({"type": "partial", "sid": sid, "text": txt, "engine": "whisper"})
                    except Exception:
                        pass
                    last_infer_t = time.monotonic()
            else:
                # Trim silent lead-in so buffer stays tiny
                if len(chunks) > 5:
                    chunks = chunks[-5:]

            time.sleep(0.05)

    def start(self, sid):
        with self.lock:
            if self.active:
                self._stop_stream_locked()
            self.sid = sid
            while not self.q.empty():
                try:
                    self.q.get_nowait()
                except queue.Empty:
                    break
            try:
                self.stream = sd.InputStream(
                    samplerate=SAMPLE_RATE,
                    channels=1,
                    dtype="float32",
                    blocksize=BLOCK_FRAMES,
                    callback=self._audio_cb,
                )
                self.stream.start()
            except Exception as e:
                self.active = False
                emit({"type": "state", "state": "error", "sid": sid, "engine": "whisper", "detail": f"Microphone open failed: {e}"})
                return
            self.active = True
            self.worker = threading.Thread(target=self._loop, args=(sid,), daemon=True)
            self.worker.start()
            emit({"type": "state", "state": "listening", "sid": sid, "engine": "whisper", "device": self.device})

    def _stop_stream_locked(self):
        self.active = False
        if self.stream is not None:
            try:
                self.stream.stop()
                self.stream.close()
            except Exception:
                pass
            self.stream = None

    def stop(self):
        worker = None
        with self.lock:
            self._stop_stream_locked()
            worker = self.worker
            self.worker = None
        if worker is not None and worker.is_alive():
            worker.join(timeout=6.0)

def main():
    model_name = os.environ.get("OMEGA_WHISPER_MODEL", "small.en")
    try:
        model, device = load_model(model_name)
    except Exception as e:
        emit({"type": "state", "state": "error", "engine": "whisper", "detail": str(e)})
        sys.exit(1)

    emit({"type": "ready", "engine": "whisper", "device": device, "model": model_name})
    sess = StreamSession(model, device, model_name)

    for raw in sys.stdin:
        line = raw.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except Exception:
            continue
        cmd = msg.get("cmd", "")
        if cmd == "start":
            sess.start(str(msg.get("sid", "")))
        elif cmd == "stop":
            sess.stop()
        elif cmd == "quit":
            sess.stop()
            break

if __name__ == "__main__":
    main()
"#;

const WIN_SPEECH_STREAM_PS1: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Speech

function Emit-Json($obj) {
    $line = ($obj | ConvertTo-Json -Compress)
    [Console]::Out.WriteLine($line)
    [Console]::Out.Flush()
}

try {
    $rec = New-Object System.Speech.Recognition.SpeechRecognitionEngine
    $rec.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
    $rec.SetInputToDefaultAudioDevice()
} catch {
    Emit-Json @{ type = 'state'; state = 'error'; engine = 'windows'; detail = $_.Exception.Message }
    exit 1
}

$script:currentSid = ''
$script:isListening = $false

$hypHandler = Register-ObjectEvent -InputObject $rec -EventName SpeechHypothesized -Action {
    $txt = $Event.SourceEventArgs.Result.Text
    if ($txt -and $script:isListening) {
        $line = (@{ type = 'partial'; sid = $script:currentSid; text = $txt; engine = 'windows' } | ConvertTo-Json -Compress)
        [Console]::Out.WriteLine($line)
        [Console]::Out.Flush()
    }
}
$recHandler = Register-ObjectEvent -InputObject $rec -EventName SpeechRecognized -Action {
    $txt = $Event.SourceEventArgs.Result.Text
    if ($txt -and $script:isListening) {
        $line = (@{ type = 'final'; sid = $script:currentSid; text = $txt; engine = 'windows' } | ConvertTo-Json -Compress)
        [Console]::Out.WriteLine($line)
        [Console]::Out.Flush()
    }
}

Emit-Json @{ type = 'ready'; engine = 'windows'; device = 'offline-sapi' }

while ($true) {
    $raw = [Console]::In.ReadLine()
    if ($null -eq $raw) { break }
    $trimmed = $raw.Trim()
    if (-not $trimmed) { continue }
    try { $msg = $trimmed | ConvertFrom-Json } catch { continue }
    $cmd = [string]$msg.cmd
    if ($cmd -eq 'start') {
        $script:currentSid = [string]$msg.sid
        if (-not $script:isListening) {
            try {
                $rec.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
                $script:isListening = $true
                Emit-Json @{ type = 'state'; state = 'listening'; sid = $script:currentSid; engine = 'windows'; device = 'offline-sapi' }
            } catch {
                Emit-Json @{ type = 'state'; state = 'error'; sid = $script:currentSid; engine = 'windows'; detail = $_.Exception.Message }
            }
        }
    } elseif ($cmd -eq 'stop') {
        if ($script:isListening) {
            $script:isListening = $false
            try { $rec.RecognizeAsyncCancel() } catch {}
        }
        Emit-Json @{ type = 'state'; state = 'idle'; sid = $script:currentSid; engine = 'windows'; device = 'offline-sapi' }
    } elseif ($cmd -eq 'quit') {
        if ($script:isListening) {
            $script:isListening = $false
            try { $rec.RecognizeAsyncCancel() } catch {}
        }
        break
    }
}

try { Unregister-Event -SubscriptionId $hypHandler.Id -ErrorAction SilentlyContinue } catch {}
try { Unregister-Event -SubscriptionId $recHandler.Id -ErrorAction SilentlyContinue } catch {}
try { $rec.Dispose() } catch {}
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceEngineKind {
    Whisper,
    Windows,
    MacOS,
}

impl VoiceEngineKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            VoiceEngineKind::Whisper => "whisper",
            VoiceEngineKind::Windows => "windows",
            VoiceEngineKind::MacOS => "macos",
        }
    }
}

#[cfg(not(windows))]
fn probe_system_whisper_python() -> Option<PathBuf> {
    static CACHED: OnceLock<Option<PathBuf>> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let mut candidates: Vec<PathBuf> = vec![
                PathBuf::from("/opt/homebrew/bin/python3"),
                PathBuf::from("/usr/local/bin/python3"),
            ];
            if let Some(path_env) = std::env::var_os("PATH") {
                for dir in std::env::split_paths(&path_env) {
                    let p = dir.join("python3");
                    if p.is_file() && !candidates.iter().any(|c| c == &p) {
                        candidates.push(p);
                    }
                }
            }
            for cand in candidates {
                if !cand.is_file() {
                    continue;
                }
                let ok = Command::new(&cand)
                    .args(["-c", "import faster_whisper, sounddevice, numpy"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok {
                    return Some(cand);
                }
            }
            None
        })
        .clone()
}

/// Detect a usable `faster-whisper` Python executable (venv, custom path, or verified system Python).
pub fn resolve_whisper_python(sh_home: &Path, configured: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    #[cfg(windows)]
    let candidates = [
        PathBuf::from(r"C:\working\tools\whisper-small\.venv\Scripts\python.exe"),
        sh_home.join("voice").join(".venv").join("Scripts").join("python.exe"),
    ];
    #[cfg(not(windows))]
    let candidates = [
        sh_home.join("voice").join(".venv").join("bin").join("python3"),
        sh_home.join("voice").join(".venv").join("bin").join("python"),
        crate::config::user_home()
            .join("working")
            .join("tools")
            .join("whisper-small")
            .join(".venv")
            .join("bin")
            .join("python3"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    #[cfg(not(windows))]
    {
        return probe_system_whisper_python();
    }
    #[cfg(windows)]
    None
}

/// Locate the bundled macOS native `SFSpeechRecognizer` helper (`omega-speech`).
pub fn resolve_macos_speech_bin(sh_home: &Path) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("omega-speech");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }
    let home_helper = sh_home.join("voice").join("omega-speech");
    if home_helper.is_file() {
        return Some(home_helper);
    }
    None
}

/// Choose engine order given user preference (`auto` | `whisper` | `windows` | `macos` | `native`),
/// Whisper availability, and target OS flags.
pub fn select_engine_chain_for_os(
    mode: &str,
    whisper_available: bool,
    is_windows: bool,
    is_macos: bool,
) -> Vec<VoiceEngineKind> {
    let native = if is_windows {
        Some(VoiceEngineKind::Windows)
    } else if is_macos {
        Some(VoiceEngineKind::MacOS)
    } else {
        None
    };

    match mode.trim().to_ascii_lowercase().as_str() {
        "whisper" => {
            if whisper_available {
                vec![VoiceEngineKind::Whisper]
            } else {
                Vec::new()
            }
        }
        "windows" => {
            if is_windows {
                vec![VoiceEngineKind::Windows]
            } else {
                Vec::new()
            }
        }
        "macos" => {
            if is_macos {
                vec![VoiceEngineKind::MacOS]
            } else {
                Vec::new()
            }
        }
        "native" | "os" => native.into_iter().collect(),
        _ => {
            let mut chain = Vec::new();
            if whisper_available {
                chain.push(VoiceEngineKind::Whisper);
            }
            if let Some(os_eng) = native {
                chain.push(os_eng);
            }
            chain
        }
    }
}

/// Choose engine order for the current host OS.
pub fn select_engine_chain(mode: &str, whisper_available: bool) -> Vec<VoiceEngineKind> {
    select_engine_chain_for_os(
        mode,
        whisper_available,
        cfg!(windows),
        cfg!(target_os = "macos"),
    )
}

/// Parse a JSON line emitted by a voice sidecar into an Omega `sh` event payload.
pub fn parse_sidecar_event(line: &str, fallback_sid: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    let typ = v.get("type").and_then(|s| s.as_str())?;
    let engine = v.get("engine").and_then(|s| s.as_str()).unwrap_or("");
    let sid = v
        .get("sid")
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_sid);
    match typ {
        "ready" => Some(json!({
            "kind": "voice-state",
            "id": sid,
            "state": "ready",
            "engine": engine,
            "device": v.get("device").and_then(|s| s.as_str()).unwrap_or("")
        })),
        "state" => Some(json!({
            "kind": "voice-state",
            "id": sid,
            "state": v.get("state").and_then(|s| s.as_str()).unwrap_or("idle"),
            "engine": engine,
            "device": v.get("device").and_then(|s| s.as_str()).unwrap_or(""),
            "detail": v.get("detail").and_then(|s| s.as_str()).unwrap_or("")
        })),
        "partial" => Some(json!({
            "kind": "voice-partial",
            "id": sid,
            "text": v.get("text").and_then(|s| s.as_str()).unwrap_or(""),
            "engine": engine
        })),
        "final" => Some(json!({
            "kind": "voice-final",
            "id": sid,
            "text": v.get("text").and_then(|s| s.as_str()).unwrap_or(""),
            "engine": engine
        })),
        _ => None,
    }
}

struct SidecarHandle {
    kind: VoiceEngineKind,
    python_path: Option<PathBuf>,
    stdin: ChildStdin,
    child: Child,
    alive: Arc<AtomicBool>,
    device: Arc<Mutex<String>>,
}

#[derive(Clone)]
pub struct VoiceManager {
    sh_home: PathBuf,
    emit: EmitFn,
    sidecar: Arc<Mutex<Option<SidecarHandle>>>,
    active_sid: Arc<Mutex<String>>,
}

impl VoiceManager {
    pub fn new(sh_home: PathBuf, emit: EmitFn) -> Self {
        Self {
            sh_home,
            emit,
            sidecar: Arc::new(Mutex::new(None)),
            active_sid: Arc::new(Mutex::new(String::new())),
        }
    }

    pub fn status(&self, configured_python: Option<&str>) -> Value {
        let py = resolve_whisper_python(&self.sh_home, configured_python);
        let macos_avail =
            cfg!(target_os = "macos") && resolve_macos_speech_bin(&self.sh_home).is_some();
        let windows_avail = cfg!(windows);
        let (active_engine, device, alive) = self
            .sidecar
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref().map(|s| {
                    (
                        s.kind.as_str().to_string(),
                        s.device.lock().map(|d| d.clone()).unwrap_or_default(),
                        s.alive.load(Ordering::SeqCst),
                    )
                })
            })
            .unwrap_or_else(|| (String::new(), String::new(), false));
        json!({
            "whisperAvailable": py.is_some(),
            "whisperPython": py.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            "windowsAvailable": windows_avail,
            "macosAvailable": macos_avail,
            "nativeAvailable": windows_avail || macos_avail,
            "activeEngine": if alive { active_engine } else { String::new() },
            "device": if alive { device } else { String::new() },
            "warm": alive
        })
    }

    fn ensure_scripts(&self) -> Result<(PathBuf, PathBuf), String> {
        let dir = self.sh_home.join("voice");
        fs::create_dir_all(&dir).map_err(|e| format!("Could not create voice dir: {e}"))?;
        let py_script = dir.join("whisper_stream.py");
        let ps_script = dir.join("win_speech_stream.ps1");
        let _ = fs::write(&py_script, WHISPER_STREAM_PY);
        let _ = fs::write(&ps_script, WIN_SPEECH_STREAM_PS1);
        Ok((py_script, ps_script))
    }

    fn spawn_sidecar(
        &self,
        kind: VoiceEngineKind,
        python_path: Option<PathBuf>,
    ) -> Result<SidecarHandle, String> {
        let (py_script, ps_script) = self.ensure_scripts()?;
        let mut cmd = match kind {
            VoiceEngineKind::Whisper => {
                let py = python_path
                    .as_ref()
                    .ok_or_else(|| "Whisper Python path not found.".to_string())?;
                let mut c = Command::new(py);
                c.arg("-u").arg(&py_script);
                c
            }
            VoiceEngineKind::Windows => {
                #[cfg(not(windows))]
                {
                    let _ = ps_script;
                    return Err("Windows speech recognition is only available on Windows.".to_string());
                }
                #[cfg(windows)]
                {
                    let mut c = Command::new("powershell.exe");
                    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                        .arg(&ps_script);
                    c
                }
            }
            VoiceEngineKind::MacOS => {
                #[cfg(not(target_os = "macos"))]
                {
                    return Err("macOS Speech Recognition is only available on macOS.".to_string());
                }
                #[cfg(target_os = "macos")]
                {
                    let helper = resolve_macos_speech_bin(&self.sh_home).ok_or_else(|| {
                        "macOS Speech helper (omega-speech) not found in app bundle.".to_string()
                    })?;
                    Command::new(helper)
                }
            }
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start {} voice engine: {e}", kind.as_str()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to open voice stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to open voice stdout".to_string())?;

        let alive = Arc::new(AtomicBool::new(true));
        let device = Arc::new(Mutex::new(String::new()));
        let alive_r = Arc::clone(&alive);
        let device_r = Arc::clone(&device);
        let emit_r = Arc::clone(&self.emit);
        let active_sid_r = Arc::clone(&self.active_sid);
        let eng_name = kind.as_str().to_string();

        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(raw) = line else { break };
                let sid = active_sid_r
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                if let Some(ev) = parse_sidecar_event(&raw, &sid) {
                    if let Some(dev) = ev.get("device").and_then(|d| d.as_str()) {
                        if !dev.is_empty() {
                            if let Ok(mut dg) = device_r.lock() {
                                *dg = dev.to_string();
                            }
                        }
                    }
                    (emit_r)(ev);
                }
            }
            alive_r.store(false, Ordering::SeqCst);
            let sid = active_sid_r
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            (emit_r)(json!({
                "kind": "voice-state",
                "id": sid,
                "state": "idle",
                "engine": eng_name
            }));
        });

        Ok(SidecarHandle {
            kind,
            python_path,
            stdin,
            child,
            alive,
            device,
        })
    }

    pub fn start(
        &self,
        sid: &str,
        mode: &str,
        configured_python: Option<&str>,
    ) -> Result<Value, String> {
        if let Ok(mut g) = self.active_sid.lock() {
            *g = sid.to_string();
        }
        let py = resolve_whisper_python(&self.sh_home, configured_python);
        let chain = select_engine_chain(mode, py.is_some());
        if chain.is_empty() {
            #[cfg(target_os = "macos")]
            let hint = "Local faster-whisper Python environment not found. Switch Voice Engine to Auto or macOS Native Speech in Settings.";
            #[cfg(windows)]
            let hint = "Local faster-whisper Python venv not found. Switch Voice Engine to Auto or Windows Offline Speech in Settings.";
            #[cfg(all(not(windows), not(target_os = "macos")))]
            let hint = "Local faster-whisper Python environment not found. Configure Whisper Python path in Settings.";
            return Err(hint.to_string());
        }

        let mut guard = self.sidecar.lock().map_err(|_| "voice lock poisoned")?;

        // Reuse existing warm sidecar if it matches the preferred engine in `chain[0]`
        let reuse_ok = guard.as_ref().is_some_and(|s| {
            s.alive.load(Ordering::SeqCst)
                && s.kind == chain[0]
                && (s.kind != VoiceEngineKind::Whisper || s.python_path == py)
        });

        if !reuse_ok {
            if let Some(mut old) = guard.take() {
                let _ = writeln!(old.stdin, r#"{{"cmd":"quit"}}"#);
                let _ = old.stdin.flush();
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
            let mut last_err = String::from("No local speech engine available.");
            let mut spawned = None;
            for kind in &chain {
                match self.spawn_sidecar(kind.clone(), py.clone()) {
                    Ok(h) => {
                        spawned = Some(h);
                        break;
                    }
                    Err(e) => last_err = e,
                }
            }
            match spawned {
                Some(h) => *guard = Some(h),
                None => return Err(last_err),
            }
        }

        let handle = guard
            .as_mut()
            .ok_or_else(|| "Voice engine failed to initialize".to_string())?;
        let payload = json!({ "cmd": "start", "sid": sid }).to_string();
        writeln!(handle.stdin, "{payload}").map_err(|e| format!("voice write failed: {e}"))?;
        handle
            .stdin
            .flush()
            .map_err(|e| format!("voice flush failed: {e}"))?;

        Ok(json!({
            "ok": true,
            "engine": handle.kind.as_str(),
            "device": handle.device.lock().map(|d| d.clone()).unwrap_or_default()
        }))
    }

    pub fn stop(&self) -> Result<Value, String> {
        let mut guard = self.sidecar.lock().map_err(|_| "voice lock poisoned")?;
        if let Some(handle) = guard.as_mut() {
            if handle.alive.load(Ordering::SeqCst) {
                let _ = writeln!(handle.stdin, r#"{{"cmd":"stop"}}"#);
                let _ = handle.stdin.flush();
            }
        }
        Ok(json!({ "ok": true }))
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.sidecar.lock() {
            if let Some(mut old) = guard.take() {
                let _ = writeln!(old.stdin, r#"{{"cmd":"quit"}}"#);
                let _ = old.stdin.flush();
                let _ = old.child.kill();
                let _ = old.child.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_engine_chain_selection_and_event_parsing() {
        // Windows chains
        assert_eq!(
            select_engine_chain_for_os("auto", true, true, false),
            vec![VoiceEngineKind::Whisper, VoiceEngineKind::Windows]
        );
        assert_eq!(
            select_engine_chain_for_os("auto", false, true, false),
            vec![VoiceEngineKind::Windows]
        );
        assert_eq!(
            select_engine_chain_for_os("windows", true, true, false),
            vec![VoiceEngineKind::Windows]
        );
        assert_eq!(
            select_engine_chain_for_os("native", false, true, false),
            vec![VoiceEngineKind::Windows]
        );
        assert!(select_engine_chain_for_os("whisper", false, true, false).is_empty());

        // macOS chains
        assert_eq!(
            select_engine_chain_for_os("auto", true, false, true),
            vec![VoiceEngineKind::Whisper, VoiceEngineKind::MacOS]
        );
        assert_eq!(
            select_engine_chain_for_os("auto", false, false, true),
            vec![VoiceEngineKind::MacOS]
        );
        assert_eq!(
            select_engine_chain_for_os("macos", true, false, true),
            vec![VoiceEngineKind::MacOS]
        );
        assert_eq!(
            select_engine_chain_for_os("native", false, false, true),
            vec![VoiceEngineKind::MacOS]
        );
        assert!(select_engine_chain_for_os("windows", false, false, true).is_empty());

        // Event parsing
        let ev = parse_sidecar_event(
            r#"{"type":"partial","text":"hello world","engine":"whisper"}"#,
            "tab-1",
        )
        .unwrap();
        assert_eq!(ev["kind"], "voice-partial");
        assert_eq!(ev["id"], "tab-1");
        assert_eq!(ev["text"], "hello world");

        let ev2 = parse_sidecar_event(
            r#"{"type":"final","sid":"tab-2","text":"done.","engine":"macos"}"#,
            "tab-1",
        )
        .unwrap();
        assert_eq!(ev2["kind"], "voice-final");
        assert_eq!(ev2["id"], "tab-2");
        assert_eq!(ev2["text"], "done.");
        assert_eq!(ev2["engine"], "macos");
    }
}
