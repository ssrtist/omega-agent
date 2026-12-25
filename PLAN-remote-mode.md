# Omega Agent 鈥?Remote Mode Plan

> **Status:** Saved for later (planning only, no code changes yet)  
> **Created:** 2026-12-24  
> **Target Repository:** [`C:\working\git-repos\agent-omega`](file:///C:/working/git-repos/agent-omega)  
> **Primary Reference Workload:** TrueNAS SCALE `agy-hub` (`truenas-agy`, [`k3s-agy-hub.yaml`](file:///C:/working/git-repos/antigravity-skills/container-ops/workloads/agy-hub/k3s-agy-hub.yaml)) + SSH hosts (Mac Mini M4, Arch Linux, GAMING2)

---

## 1. Goal & Mental Model

Add a **Remote Mode** to Omega Agent so you can connect directly to an Antigravity CLI (`agy`) instance running on another machine or container鈥攕tarting with **`truenas-agy`** on TrueNAS SCALE (`192.168.3.5`, `k3s` namespace `agy-hub`), and generalizing cleanly to **Mac Mini M4** (`192.168.3.103`), **Arch Linux** (`192.168.3.68`), and **GAMING2** (`192.168.3.76`).

### Why this fits Omega Agent natively
Omega Agent already drives Antigravity via two stdio protocols:
- **Primary:** `agy acp --stdio` (JSON-RPC 2.0 over stdin/stdout in [`acp.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/acp.rs))
- **Secondary:** `agy -p --output-format stream-json` (NDJSON in [`engine/agy.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/engine/agy.rs))

And on TrueNAS, the `agy-hub` pod mounts `/mnt/nasroot/apps/agy-hub/gemini` to `/home/agyuser/.gemini`. That means an `agy acp --stdio` session tunneled into `deploy/agy-hub` shares the **exact same `brain/` conversations, credentials, skills, and `/workspace`** as PID 1 `agy remote-control serve` (`truenas-agy`). Conversations started on your phone via Mobile Remote Control can be viewed and resumed in Omega Agent, and conversations started in Omega Agent appear on your phone.

---

## 2. Transport Architecture (Zero Remote Daemons)

Instead of deploying a custom HTTP/WebSocket daemon or reverse-engineering Google's undocumented Remote Control cloud relay, Omega Agent tunnels standard `agy` protocols over **OpenSSH** (and `k3s kubectl exec -i` over SSH for TrueNAS).

```mermaid
flowchart LR
    subgraph Local["Omega Agent (Windows / macOS)"]
        UI["Svelte 5 UI<br/>(Remote Mode Chrome)"]
        Core["Rust Core<br/>(TargetTransport)"]
        Pool["Remote AcpPool<br/>(cap: 2鈥?)"]
        HelperClient["Control Helper Client<br/>(persistent JSON-RPC)"]
    end

    subgraph Transport["SSH / k3s Exec Tunnel (BatchMode=yes)"]
        T1["Dedicated stdio pipes<br/>(1 per warm ACP session)"]
        T2["1 persistent stdio pipe<br/>(fast metadata & files)"]
    end

    subgraph Remote["Remote Host / TrueNAS agy-hub Pod"]
        ACP["agy acp --stdio"]
        Helper["Embedded Python helper<br/>(brain/, artifacts, skills, stat)"]
        Brain["~/.gemini/antigravity-cli/brain/<br/>(shared with agy remote-control serve)"]
    end

    UI --> Core
    Core --> Pool --> T1 --> ACP --> Brain
    Core --> HelperClient --> T2 --> Helper --> Brain
```

### Supported Transport Presets
1. **`ssh-k8s` (TrueNAS SCALE `k3s` / Kubernetes Pod)** 鈥?primary target for `truenas-agy`:
   ```text
   ssh -o BatchMode=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=3 \
     ssrtist@192.168.3.5 -- \
     k3s kubectl --kubeconfig /mnt/nasroot/home/ssrtist/.kube/agy-hub.yaml \
     -n agy-hub exec -i deploy/agy-hub -- <command...>
   ```
   *(Zero `sudo`, uses the existing scoped non-root kubeconfig.)*
2. **`ssh` (Direct SSH Host)** 鈥?Mac Mini M4, Arch Linux, GAMING2, Linux VMs:
   ```text
   ssh -o BatchMode=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=3 \
     kenny@192.168.3.103 -- <command...>
   ```
3. **`ssh-docker` (Remote Docker Container)** 鈥?optional 3rd preset:
   ```text
   ssh ... <user>@<host> -- docker exec -i <container> <command...>
   ```
4. **Extensible trait (`TargetTransport`)**: Clean Rust boundary so a future WebSocket/Tailscale/HTTP transport can be added without touching UI or session logic.

### Why a Persistent Control Helper Matters (Especially on Windows)
Windows OpenSSH (`ssh.exe`) does not support `ControlMaster` Unix domain sockets. Spawning a new `ssh` + `kubectl exec` process for every UI poll (`list_sessions`, `read_events`, `context_usage`, artifact checks) would add ~0.5鈥?.5 s latency per call.

**Solution:** Maintain **one persistent stdin/stdout JSON-RPC helper** per connected remote target (a tiny embedded Python 3 script run via `python3 -u -`, already present in `agy-hub`, macOS, and Linux) handling:
- `list_sessions` (scan remote `brain/`, extract mtime/size/first-turn label)
- `read_events` (windowed tail & byte-offset incremental reads of remote `transcript.jsonl`)
- `search_sessions` (server-side text search across remote transcripts)
- `list_artifacts` & `read_file` (capped at e.g. 10 MiB for Right Pane previews & `vdi_xvfb.png` screenshots)
- `list_skills` (scan remote `~/.gemini/skills/*/SKILL.md`)
- `stat_paths` / `list_dir` (remote folder browser & CWD validation)
- `health_ping` (heartbeat, latency, `agy login --status`, remote memory/pod status)

Meanwhile, each active chat turn uses a dedicated warm `agy acp --stdio` tunnel in `AcpPool`, governed by a per-target `acpCap` (default **`2`** for the 2 GiB TrueNAS pod, **`4`** for full SSH hosts) plus an idle reaper (default 10 min) so remote RAM is never exhausted.

---

## 3. User Experience & Mode Design

### Recommended Scope: Whole-Window Remote Mode (+ Multi-Window Side-by-Side)
When connected to a remote target, the entire Omega window operates in that target's context鈥攋ust like VS Code Remote鈥攚hile allowing you to open **both** a Local window and a Remote window side-by-side (`omega.exe --remote truenas-agy`).

### Visual Indicators (No Accidental Cross-Host Actions)
- **Status Bar Target Pill (left zone, next to folder):**
  - Local: `馃捇 Local`
  - Remote: `馃寪 truenas-agy 路 Connected` (tinted accent pill with live green/amber/red status dot + latency tooltip).
  - Click to open the **Target Switcher Menu**:
    - Switch to Local
    - Saved remote targets (with status indicator)
    - **Open in New Window鈥?* (launch a second Omega window on that target)
    - **Reconnect / Disconnect**
    - **Manage Remote Targets鈥?*
- **Window Title:** `truenas-agy [Remote] 路 Omega Agent`
- **Composer:** Remote CWD selector (e.g. `/workspace`), remote `!` shell badge (`remote !`) so quick commands are clearly remote.
- **Disconnect / Reconnect Banner:** Non-destructive top banner if SSH drops; preserves loaded conversation history and re-syncs remote `transcript.jsonl` upon reconnect to catch turns that finished while offline.

### Single-Instance Lock Update
Currently [`workspace.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/workspace.rs) enforces one Omega instance per local workspace folder. In Remote Mode, key the instance lock on **`(workspace, targetId)`** (or `remote:<targetId>`) so Local Omega and Remote `truenas-agy` Omega run cleanly side-by-side.

---

## 4. Feature Compatibility Matrix

| Feature Area | Remote Mode Behavior |
|---|---|
| **Interactive Chat (`agy acp --stdio`)** | **Full parity:** streaming text/thought deltas, tool calls, model & effort switching, queue/steer/cancel, warm pool (capped per target). |
| **Stream-JSON Fallback (`agy -p`)** | **Full parity** over remote exec with `--conversation`, `--model`, `--effort`, `--mode`. |
| **Session History & Mobile Sync** | **Full parity + cross-device:** lists remote `brain/` sessions; resumes conversations started from mobile `truenas-agy` Remote Control and vice versa. |
| **Permission Cards (`permask` + `shellperm`)** | **Full parity:** `session/request_permission` flows back over ACP JSON-RPC into local Permission Cards. Extend [`shellperm.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/shellperm.rs) to parse POSIX `bash`/`sh` commands cleanly alongside PowerShell. |
| **Question Cards (`omega-ask`)** | **MVP:** zero-install read-only fallback question parser works immediately. **Phase 4b:** optional remote Python `omega-ask` shim bridged over the control helper. |
| **Models & Quota Chip** | **Full parity:** fetches remote `agy models` and remote `agy usage`, reflecting the remote agent's Google account & quota. |
| **Accounts Menu** | Shows remote `agy login --status` + **"Sign in on remote鈥?** (opens interactive remote terminal running `agy login --no-browser`). Local Windows Credential Manager account switching is hidden/disabled while in Remote Mode. |
| **Right Pane Artifacts & Previews** | **Full parity (cached):** surfaces remote `brain/<cid>/` artifacts and remote paths (e.g. `/workspace/vdi_xvfb.png`), fetches bytes via helper into `~/.omega/remote-cache/<targetId>/`, with **"Save local copy鈥?**. |
| **Integrated Terminals (`pty.rs`)** | **Full parity:** opens `ssh -t` / `kubectl exec -it` shell tabs and remote `agy --resume <cid>` tabs. |
| **Voice Input (Local Whisper)** | **Works automatically:** recorded & transcribed locally, sent as text to the remote agent. |
| **Skills Hub & Instructions** | Lists remote `~/.gemini/skills/` (read-only initially). Per-target `injectLocalStanding` defaults to `false` so local Windows instructions do not conflict with remote `GEMINI.truenas.md`. |
| **Attachments (Drag & Drop)** | **Phase 4:** uploads local file over helper stream into remote `/workspace/.omega-attachments/` and passes the remote path to the agent. |
| **Work Connectors & Local Folder Picker** | Local-only Work Connectors are cleanly hidden (or labeled Local-only) in Remote Mode; folder picker becomes a remote path editor + saved remote presets. |

---

## 5. Configuration Schema (`~/.omega/remotes.json`)

Stored in `<omegaHome>/remotes.json` with **strict zero-secret hygiene** (relies on existing SSH keys / `ssh-agent` / non-root kubeconfig; never stores passwords or private keys):

```json
{
  "version": 1,
  "lastTargetId": null,
  "targets": [
    {
      "id": "truenas-agy",
      "name": "TrueNAS AGY Hub",
      "transport": "ssh-k8s",
      "host": "192.168.3.5",
      "user": "ssrtist",
      "port": 22,
      "identityFile": "",
      "kubeconfig": "/mnt/nasroot/home/ssrtist/.kube/agy-hub.yaml",
      "namespace": "agy-hub",
      "workload": "deploy/agy-hub",
      "container": "agy-hub",
      "agyPath": "/home/agyuser/.local/bin/agy",
      "defaultCwd": "/workspace",
      "brainDir": "/home/agyuser/.gemini/antigravity-cli/brain",
      "skillsDir": "/home/agyuser/.gemini/skills",
      "acpCap": 2,
      "idleTimeoutSec": 600,
      "injectLocalStanding": false,
      "accent": "teal"
    },
    {
      "id": "mac-mini",
      "name": "Mac Mini M4",
      "transport": "ssh",
      "host": "192.168.3.103",
      "user": "kenny",
      "port": 22,
      "agyPath": "~/.local/bin/agy",
      "defaultCwd": "~",
      "acpCap": 4,
      "idleTimeoutSec": 900,
      "injectLocalStanding": false,
      "accent": "indigo"
    }
  ]
}
```

### Security & Safety Guardrails
- **Zero shell interpolation of prompts or user strings:** Prompts travel exclusively over JSON-RPC stdin; file paths and session IDs are sent as structured JSON params to the helper.
- **No `sudo`, no stored passwords:** Always passes `BatchMode=yes` to `ssh` so auth fails fast with a helpful diagnostic rather than hanging on an invisible password prompt.
- **Pod OOM & orphan protection:** Strict per-target `acpCap`, idle ACP teardown, and EOF-triggered exit so disconnecting never leaks `agy` processes inside `agy-hub`.
- **UI compliance:** Preserve Omega's existing `PRD-13` zero-em-dash UI guard and Simple/Power layout compatibility.

---

## 6. Phased Implementation Plan

### Phase 0 鈥?Live Wire Verification Spike *(read-only verification before writing code)*
1. Verify `ssh ssrtist@192.168.3.5 "k3s kubectl --kubeconfig /mnt/nasroot/home/ssrtist/.kube/agy-hub.yaml -n agy-hub exec -i deploy/agy-hub -- agy acp --stdio"` completes `initialize` -> `session/list` -> `session/load` / `session/new` -> `session/prompt` -> `session/cancel` cleanly while `agy remote-control serve` is running as PID 1.
2. Verify memory footprint inside `agy-hub` (confirm 1鈥? warm ACP hosts stay comfortably under the `2Gi` pod limit) and confirm remote `agy` exits immediately when stdin closes.
3. Verify direct SSH transport against Mac Mini M4 (`kenny@192.168.3.103`).

### Phase 1 鈥?Rust Remote Target Registry, Transport & Control Helper
- **New module:** `src-tauri/src/remote/`
  - `config.rs`: `RemoteTarget` schema, `remotes.json` atomic load/save, built-in templates (`ssh-k8s`, `ssh`, `ssh-docker`).
  - `transport.rs`: `TargetTransport` command builder (Local vs `ssh` vs `ssh-k8s` vs `ssh-docker`), safe argv quoting, connection health/test probe.
  - `helper.rs` + embedded `helper.py`: persistent stdio JSON-RPC helper for `list_sessions`, `read_events`, `search_sessions`, `list_artifacts`, `read_file`, `list_skills`, `stat_paths`, `health_ping`.
- **Tests (`cargo test`):** command builder quoting, `remotes.json` migration/validation, mock stdio helper round-trip & reconnect behavior.

### Phase 2 鈥?Engine, ACP Pool & Core Routing
- Update [`acp.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/acp.rs): parameterize `AcpHost::spawn` on `CommandSpec` (local binary or remote tunnel), add per-target `acpCap` + idle reaper + clean remote disconnect handling.
- Update [`engine/agy.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/engine/agy.rs) & [`core.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/core.rs):
  - New IPC commands: `remote_list`, `remote_save`, `remote_delete`, `remote_test`, `remote_connect`, `remote_disconnect`, `remote_status`, `remote_open_window`.
  - Route `list_sessions`, `read_events`, `search_sessions`, `send_prompt`, `models`, `auth_quota`, `context_usage`, `list_skills`, and `!` quick shell through the active target (`Local` vs `Remote`).
  - Add `--remote <targetId>` CLI startup arg and update [`workspace.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/workspace.rs) single-instance lock to key by `(workspace, targetId)`.
- Update [`shellperm.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/shellperm.rs): add POSIX/bash command parsing rules for Scoped mode on Linux/macOS remote targets.
- **Tests:** unit tests for POSIX `shellperm`, remote `core.rs` dispatch routing, and live integration test against `truenas-agy`.

### Phase 3 鈥?Remote Mode UI & Target Manager
- **Status Bar ([`StatusBar.svelte`](file:///C:/working/git-repos/agent-omega/ui/src/components/StatusBar.svelte)):** target pill (`Local` / `<remote-name>`), connection state dot, switcher popover (Switch in-place, Open in new window, Manage targets).
- **Window Chrome & Banners:** subtle Remote accent strip on status bar, window title `[Remote: <name>]`, Disconnect/Reconnect banner with transcript resync.
- **Manage Remote Targets UI (Modal / Settings page):** add/edit/delete targets, 1-click preset templates ("TrueNAS k3s (`agy-hub`)", "Direct SSH Host", "Remote Docker"), and **"Test connection"** showing SSH status, pod readiness, `agy` version, signed-in email, and latency.
- **Remote-aware panes:** remote CWD presets in Composer, remote account status / "Sign in on remote鈥? in Accounts menu, hide local-only Work Connectors cleanly in Remote Mode.
- **Tests:** `node --test` for remote store/UI state & `PRD-13` zero-em-dash compliance + Playwright E2E for switching Local <-> Remote and target management.

### Phase 4 鈥?Remote Terminals, Artifacts, Attachments & Polish
- **Terminals ([`pty.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/pty.rs)):** add `remote-shell`, `remote-resume`, and `remote-login` PTY kinds (`ssh -t` / `kubectl exec -it`).
- **Right Pane Artifacts & Previews ([`preview.rs`](file:///C:/working/git-repos/agent-omega/src-tauri/src/preview.rs)):** fetch remote `brain/<cid>/` artifacts and remote files (e.g. `/workspace/vdi_xvfb.png`) via helper into `~/.omega/remote-cache/<targetId>/` with "Save local copy鈥?.
- **Attachments:** upload local attachments into remote `/workspace/.omega-attachments/` via helper stream.
- **Phase 4b (Optional):** remote Python `omega-ask` shim bridged to Omega's Question Cards, plus Remote diagnostics in DoctorView.

---

## 7. Open Design Decisions to Confirm Before Building

1. **Mode Scope:** Whole-window Remote Mode (switchable in-place OR open in a separate Omega window side-by-side with Local 鈥?**recommended**), vs. mixing Local + Remote sessions in one shared left pane?
2. **Initial Transport Presets:** Start with **`ssh-k8s`** (TrueNAS `agy-hub`) + direct **`ssh`** (Mac Mini M4, Arch Linux, GAMING2) (**recommended**), or also include **`ssh-docker`** in Phase 1?
3. **Standing Instructions on Remote:** Default `injectLocalStanding: false` so the remote host's own `GEMINI.md` / `GEMINI.truenas.md` stays authoritative (**recommended**), vs. merging local Omega standing instructions?
4. **Remote `omega-ask` Question Cards:** Use the zero-install fallback question block for MVP and defer a remote Python `omega-ask` shim to Phase 4b (**recommended**), or prioritize full remote `omega-ask` parity in Phase 2?
