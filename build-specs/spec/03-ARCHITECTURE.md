# 03 — SIMPLE HARNESS ARCHITECTURE & TECHNICAL SPEC

> **Lineage.** Simple Harness is derived from CCMC 2.5.1 ("Copilot CLI Workplace"). This document keeps the CCMC
> runtime (engines, permissions, `harness-ask`, terminals, embedded browser, install/update) and replaces every
> organisation-specific integration with the generic **connector hook system** specified in **04-CONNECTOR-HOOKS.md**.
> Everything that was removed is listed in **Appendix R** ("Removed from the CCMC baseline architecture"); removed
> `call` sub-commands are listed in **Appendix S**. Behaviour changes that fix CCMC defects are listed in 01 Appendix X3.

Target: **Simple Harness v1.0.0**. Windows x64 only.
Audience: an AI coding agent that must **build the app from scratch** in a new environment.
Companion documents: **01** (feature list), **02** (UI / flow spec) and **04** (connector hooks: work-type definitions,
source adapters, verbs, runtime rules, security, conformance). This document covers the runtime: processes, modules,
IPC, engines, permissions, the `harness-ask` protocol, the connector runtime, persistence, install/update, platform
integration, tests, and the non-obvious constraints. UI layout / wording lives in 02 and is not repeated here; connector
contracts live in 04 and are not repeated here.

Conventions
- Paths: `~` = `%USERPROFILE%`; `<shHome>` = `%SH_HOME%` else `~\.simple-harness`; `<copilotHome>` = `%COPILOT_HOME%`
  else `~\.copilot`; `<ws>` = the project ("workspace") folder a window is bound to; `<exe>` = folder of the running
  `harness.exe`.
- Source paths are relative to `src-tauri\src\` unless stated. File names are a recommended layout, not a requirement.
- "MUST" = behaviour the build has to reproduce; "measured" = an empirical Copilot-CLI fact (see §12).
- A *work type* is a user-configured connector definition (04 §1, §2); `<typeId>` is its `id`.
- No secrets appear in this document; credential targets are named, never their contents.

---------------------------------------------------------------------------------------------------------------

## 1. Tech stack, toolchain, binaries, prerequisites

### 1.1 Stack summary

| Layer | Technology | Version |
|---|---|---|
| Shell / native core | **Tauri 2** (Rust) | `tauri 2.12.1` with feature **`unstable`** (child webviews — needed for the embedded browser), `tauri-build 2.7.1` |
| Rust toolchain | **`stable-x86_64-pc-windows-msvc`** (default; needs the MSVC Build Tools / Windows SDK). Optional no-admin alternative: `stable-x86_64-pc-windows-gnullvm` + **llvm-mingw** (see below) | `rust-version = "1.90"`, edition 2021 |
| Web view | Microsoft **WebView2** (Evergreen runtime) | GUID `{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}` |
| UI | **Svelte 5** (runes) + **Vite** + **TypeScript** | svelte ^5.57.0, vite ^8.3.0, typescript ~6.0.2, @sveltejs/vite-plugin-svelte ^7.3.0, svelte-check ^4.7.6 |
| UI libs | `@tauri-apps/api ^2.12.1`, `@xterm/xterm ^6.0.0` + addons `fit ^0.11.0`, `search ^0.16.0`, `unicode11 ^0.9.0`, `web-links ^0.12.0`; `marked ^18.1.0` (Markdown), `dompurify ^3.4.16` (sanitise), `highlight.js ^11.12.0` (code, run in a Web Worker `hl.worker.ts`), `@fluentui/svg-icons ^1.1.343` (icons) | |
| UI dev/test | `@tauri-apps/cli ^2.12.1`, `jsdom ^30.1.3`, `@types/node ^24.13.3`, `node --test tests/*.test.ts` | |
| Connectors | **Generic connector runtime in Rust** (`connectors\*`, §7, 04 §3/§5/§6). A `cli` work type runs whatever executable its definition names (any language); a `web` work type is read by Rust (HTTP or hidden WebView2). No interpreter is bundled or required by the app itself. | |
| Agent runtime | **GitHub Copilot CLI** (`copilot`) — `-p` (Classic) and `--acp` (ACP) modes | ≥ **1.0.80** (must be on `PATH` or set in Settings; not bundled) |

**Toolchain.** The MSVC target is the default and produces self-contained binaries (static CRT for
`harness-setup.exe`: `-C target-feature=+crt-static`). The **gnullvm + llvm-mingw** toolchain is an optional
alternative for build machines without admin rights / MSVC Build Tools. Only when that toolchain is used: the binaries
depend on **`libunwind.dll`** (copied from `<llvm>\x86_64-w64-mingw32\bin` next to `harness.exe` and shipped in the
package), and the **library crate type MUST be `rlib` only** (`[lib] name="harness_lib" crate-type=["rlib"]`) because
cdylib/staticlib outputs fail to link on that toolchain. `rlib` only is harmless on MSVC, so keep it for both.

### 1.2 Cargo manifest (exact)

```
[package] name="simple-harness" version="1.0.0" description="Simple Harness" edition="2021"
          default-run="harness" rust-version="1.90"
[lib]     name="harness_lib" crate-type=["rlib"]
[[bin]]   name="harness"       path="src/main.rs"
[[bin]]   name="harness-ask"   path="src/bin/harness-ask.rs"
[[bin]]   name="harness-setup" path="src/bin/harness-setup.rs"
[build-dependencies] tauri-build = "2.7.1"
[dependencies]
tauri = { version="2.12.1", features=["unstable"] }      serde = { "1.0", features=["derive"] }   serde_json = "1.0"
uuid = { "1", features=["v4"] }   base64 = "0.22"   regex = "1"   rfd = { "0.15", default-features=false }
mime_guess = "2"   webview2-com = "0.39"  (ICoreWebView2 PrintToPdf etc.)   windows-core = "0.62"
flate2 = "1"   crc32fast = "1"
rusqlite = { "0.37", features=["bundled"] }   (session-store.db: context gauge, conversation search, probe purge — §7.4)
windows-sys = "0.59" features: Win32_Foundation, Win32_Graphics_Dwm, Win32_Security, Win32_Security_Credentials,
   Win32_Security_Cryptography, Win32_Storage_FileSystem, Win32_System_Com, Win32_System_Console,
   Win32_System_JobObjects, Win32_System_Pipes, Win32_System_Registry, Win32_System_Diagnostics_ToolHelp,
   Win32_System_Environment, Win32_System_SystemInformation, Win32_System_Threading, Win32_UI_Shell,
   Win32_UI_WindowsAndMessaging
windows = "0.62" features: Win32_UI_Shell, Win32_System_Com, Win32_Storage_FileSystem, Foundation,
   UI_Notifications, Data_Xml_Dom
[features] default=["custom-protocol"]  custom-protocol=["tauri/custom-protocol"]
[profile.release] opt-level="s" lto=true codegen-units=1 strip=true
```
The former Python helpers for the context gauge, conversation search, views and probe purge are **ported to Rust**
(§7.4), which is why Python is no longer a prerequisite. Deliberately **no** zip / HTTP / registry / sha crates: the zip reader (flate2 + crc32fast), HTTP (`curl.exe` child
process with headers on stdin — also used by the `web` connector adapter, so secrets never appear on a command line),
SHA-256 (Windows CNG BCrypt) and registry (windows-sys) are hand-rolled. A build MAY swap in crates (e.g. an HTTP client)
as long as the rules of §7 and 04 §6/§8 (secrets never on a command line, never logged) still hold.

`build.rs`: `tauri_build` with an explicit **app command manifest** `COMMANDS = [call, embed, zoom, pick, webread,
titlebar, setup, pty_open, pty_write, pty_resize, pty_close, pty_attach, pty_list, shell_run, shell_stop, notify]`, and
embeds into every exe a Windows manifest: Common-Controls v6 dependency + `requestedExecutionLevel level="asInvoker"
uiAccess="false"` (never elevates). Adding a command requires: `build.rs` COMMANDS + `generate_handler!` in lib.rs + a
capability grant (unit test `acl::manifest_matches_handlers_and_capabilities` enforces all three agree).
Dead code is not built: modules that exist only for removed features (Appendix R) MUST NOT be carried over.

### 1.3 tauri.conf.json (exact essentials)

`productName "Simple Harness"`, `version "1.0.0"`, `identifier "app.simpleharness"`; build: `frontendDist "../../ui/dist"`,
`devUrl "http://localhost:5173"`, `beforeDevCommand "npm --prefix ../ui run dev"`, `beforeBuildCommand "npm --prefix
../ui run build"`. Single window: `label "main"`, title "Simple Harness", 1600×960, min 1000×600,
resizable, **`visible:false`** (code shows it after theming the title bar), **`dragDropEnabled:false`** (HTML5 drag/drop
must reach the page). `security.csp = null`. `bundle.active = false` (no MSI/NSIS — packaging is a PowerShell script,
§9.1); icons `32x32.png, 128x128.png, 128x128@2x.png, icon.icns, icon.ico` (neutral "SH" monogram tile placeholder; the
brand colours are a token set the build may restyle). No resources/externalBin/plugins.

Capabilities (`capabilities\*.json`):
- `default.json` — `windows:["main"]`: `core:default, core:window:allow-destroy, core:window:allow-close,
  core:window:allow-request-user-attention, core:window:allow-set-focus, allow-call, allow-embed, allow-zoom, allow-pick,
  allow-webread, allow-titlebar, allow-setup`.
- `terminal.json` — `webviews:["main"]` only (the artifact child webview / remote pages get nothing):
  `allow-pty-open/write/resize/close/attach/list, allow-shell-run, allow-shell-stop, allow-notify`.

### 1.4 Binaries and processes

| Process | Built from | Role |
|---|---|---|
| `harness.exe` | `main.rs` + crate `harness_lib` (`lib.rs`) | The app; `windows_subsystem="windows"` in release. **One window per workspace folder.** Also hosts headless CLI modes (§9.3). CLI modes call `AttachConsole(ATTACH_PARENT_PROCESS)`. |
| `harness-ask.exe` | `src\bin\harness-ask.rs` (console) | Helper agents run from their shell tool: ask the user, read the cooperative inbox, register/poll relays (§6). Its folder is **prepended to `PATH`** of every copilot child the app starts. |
| `harness-setup.exe` | `src\bin\harness-setup.rs` (GUI subsystem, static CRT) | Optional single-file bootstrapper = stub exe + appended package zip; verifies SHA-256, unpacks to `%TEMP%`, runs `harness.exe --setup` (§9.4). Distributed only when code-signed; the zip + `Setup Simple Harness.cmd` is the default channel. |
| connector `cli` children | the executable a work-type definition names (04 §3.1) | Short-lived, one per verb call, JSON on stdout; started by the connector runtime with budgets, a Job Object and secrets injected via environment (§7, 04 §6). |
| `copilot -p …` | GitHub Copilot CLI | **Classic** engine: one process per turn (§4.2). |
| `copilot --acp …` | Copilot CLI | **ACP** engine: one warm long-lived process per session, JSON-RPC over stdio (§4.4). |
| `copilot --resume <id>` (ConPTY) | Copilot CLI | Embedded terminal tabs (`pty.rs`) and "Open in terminal" (new console). |
| hidden `copilot --acp` probe | `models.rs` | Model-list discovery (§4.8). |
| `powershell`/`pwsh` | `shellrun.rs` | `!` PowerShell blocks from the composer. |
| hidden WebView2 windows | `webread.rs`, `embed.rs`, `download.rs` | Web-page reader (My items web pages and `web` work types with `auth:"browser"`); embedded artifact browser; downloads. |
| `curl.exe` (System32) | `update.rs`, `quota.rs`, `connectors\web.rs` | All HTTP (update feed, Copilot quota, `web` work types with header/secret auth). |

Size reference (approximate lines in the reference implementation the design is taken from): core.rs ≈ 3900, shellperm.rs
≈ 2100, installer.rs ≈ 1800, pty.rs ≈ 900, doctor.rs ≈ 800, setup.rs ≈ 800, update.rs ≈ 700, acp.rs ≈ 730,
skillinstall.rs ≈ 680, download.rs ≈ 670, ask.rs ≈ 660, harness-ask.rs ≈ 610, models.rs ≈ 560, permask.rs ≈ 540,
embed.rs ≈ 530, workspace.rs ≈ 390, lib.rs ≈ 310, backup.rs ≈ 310, extract.js ≈ 260, webread.rs ≈ 230, skills.rs ≈ 220,
quota.rs ≈ 210, shellrun.rs ≈ 190, zipread.rs ≈ 180, lockcheck.rs ≈ 160, notify.rs ≈ 160, titlebar.rs ≈ 110. The new
`connectors\` module is expected at ≈ 1500-2000 lines. UI: `ui\src\App.svelte`, `main.ts`, ~66 components, ~85
`lib\*.ts` modules; the central store is large (≈ 4000 lines) and SHOULD be split by area in the build.

### 1.5 Shipped files (package `SimpleHarness\` folder)

`harness.exe, harness-ask.exe, WebView2Loader.dll, README.md, INSTALL.txt, install.ps1, INSTALLER,
INSTALLER.files (written at install), docs\USER-GUIDE.md, docs\FEATURES.md, docs\CHANGELOG.md, docs\guide-img\*.png,
profiles\example.json` (neutral example profile with **no** work types, §8.8) and, only for a gnullvm build,
`libunwind.dll`. **Nothing else is bundled**: no Copilot CLI, no Python, no skills, no connector executables.
`WebView2Loader.dll` is produced by the Tauri build.

### 1.6 Prerequisites on the user machine

| Prerequisite | Need | Detected by |
|---|---|---|
| Windows 10/11 x64, per-user (no admin) | required | — |
| **WebView2 Evergreen runtime** | required | registry `pv` under `…\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}` (HKLM WOW6432Node, then HKCU) |
| **GitHub Copilot CLI ≥ 1.0.80**, signed in | required | `resolve_copilot` (config `copilotPath` → PATH `copilot`); version via `copilot --version` |
| **git** | optional (Git repos work type) | `git --version` |
| **Python** | optional — only if a configured work type's `cli` source or an installed skill uses it | `resolve_python` (§9.6; config `pythonExe` → PATH `python`/`py -3`, Store stub rejected) |
| Executables named by `cli` work types | per work type | the type's `health` verb (04 §5) |
| `curl.exe` | required for update / quota / `web` work types | Windows built-in |

### 1.7 Companion skills

**None required.** Simple Harness does not call any Copilot skill itself. Skills are the user's own: the Skills hub lists,
installs (folder / zip), uninstalls and backs them up (§9.10), and a `cli` work type MAY name a skill's command as its
executable (04 §3.1, §4.4 "Find it for me"), but no skill ships with or is assumed by the app.

---------------------------------------------------------------------------------------------------------------

## 2. Process & module architecture

### 2.1 Diagram

```
 ┌──────────────────────────── harness.exe (one per workspace folder) ────────────────────────────────────┐
 │  WebView2 "main" (Svelte 5 UI: App.svelte, lib/store*.ts, lib/api.ts …)                                 │
 │     │ invoke('call',{cmd,args})  invoke('embed'|'pty_*'|'shell_*'|'notify'|'pick'|'zoom'|'titlebar'|…)   │
 │     ▲ listen('sh')  ('sh-pty' 'sh-shell' 'sh-notify-open' 'sh-setup')  + pty Channel per terminal        │
 │  ───┼──────────────────────────────────────────────────────────────────────────────────────────────────  │
 │  lib.rs  navguard plugin · command handlers · close watchdog · OS SSO browser arg                       │
 │  core.rs  Core{ Mutex<Inner>: running turns, per-session queues(qver), holds, ACP hosts, steer… }        │
 │     dispatch(cmd,args) ──► connectors (definitions, cli/web adapters, budget, single-flight, cache,     │
 │     │                       health, secrets injection, redacted log)                                    │
 │     ├─ turns: run_turn_p (Classic) / run_turn_acp ──► acp.rs (AcpHost, JSON-RPC)                         │
 │     ├─ permissions: shellperm.rs (parser/rules) + permask.rs (Broker, cards, audit)                      │
 │     ├─ ask.rs (asks dir watcher, rule texts, inbox, relays) · lockcheck.rs · models.rs · quota.rs        │
 │     ├─ sessiondb.rs (context gauge, search, purge) · views.rs · triage.rs                               │
 │     ├─ doctor.rs · update.rs · installer.rs · backup.rs · skills.rs · skillinstall.rs · accounts.rs(*)   │
 │     └─ workspace.rs (MRU, instance.json) · zipread.rs · secrets.rs                                       │
 │  embed.rs (child webview "artifact") · webread.rs (+extract.js) · download.rs · notify.rs · titlebar.rs  │
 │  pty.rs (ConPTY + Job objects) · shellrun.rs (! PowerShell) · setup.rs (wizard, `setup` command)(*)     │
 └───────┬───────────────┬──────────────────┬──────────────────────┬─────────────────┬────────────────────┘
         │spawn per turn │stdio JSON-RPC    │ spawn per verb call  │ ConPTY          │ files
         ▼               ▼                  ▼  / curl / hidden WV2 ▼                 ▼
   copilot -p …     copilot --acp      work-type `cli` exe    copilot --resume /   <ws>\.simple-harness\asks\*.json
   stdout→file      (warm, ≤8/window)  `web` URL (curl or      pwsh / cmd           ▲
         │               │              hidden WebView2)                            │ harness-ask.exe (run by
         └──── both write ~\.copilot\session-state\<sid>\events.jsonl ◄── tailed     │ the agent's shell tool)
                         + inuse.<pid>.lock, workspace.yaml                         ─┘
```
(*) accounts and setup actions are reached through the separate `setup` Tauri command, not `call`.

### 2.2 Startup sequence (`lib.rs`)

1. `core::load_config()` — built-in defaults overlaid with `<shHome>\config.json`; newly added default keys are written back.
2. Resolve workspace (`workspace::resolve(arg, cwd, defaults, mru_last)`): no arg → MRU `last` (if dir exists) → config
   `defaultWorkspaceRoot` → `~\SimpleHarness-home\Default`; relative arg → under shell cwd (created); absolute → created.
   If `SH_WAIT_PID` is set (restart), wait ≤ 20 s for that pid to exit. **Single instance per folder:**
   `workspace::focus_existing(ws)` reads `<ws>\.simple-harness\instance.json {pid,hwnd,at}`; if pid ≠ own and the image
   ends in `harness.exe` → `ShowWindow(SW_RESTORE)` (if iconic) + `SetForegroundWindow(hwnd)` and **exit**.
3. `mru_touch(ws)`; `enable_os_sso()` appends `--enable-features=msSingleSignOnOSForPrimaryAccountIsShared` to
   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (silent sign-in with the primary Windows work/school account in every
   webview, including the hidden webviews `web` work types with `auth:"browser"` use).
4. Register navigation-guard plugin `harness-navguard`: the `main` webview may only navigate to `tauri.localhost`,
   `localhost`, `127.0.0.1` (no explicit port), `tauri:`, `about:`, `data:`, `blob:`; anything else is cancelled and
   emitted as `{"kind":"link-offer","url":…,"blocked":true}` (UI offers to open it in the artifact browser / externally).
5. `setup` hook: create `Core` with an `Emit` closure `app.emit("sh", vec![v])`; window (hidden) gets title
   `"<workspace name> - Simple Harness"`, HWND written to `instance.json`, native caption themed from the saved skin
   (`titlebar::apply`), then shown.
6. Commands registered: `call, embed, zoom, pick, webread, titlebar, setup::setup, pty::{pty_open, pty_write,
   pty_resize, pty_close, pty_attach, pty_list}, shellrun::{shell_run, shell_stop}, notify::notify`.
7. **Close watchdog:** on `CloseRequested` for `main`, a thread waits `CLOSE_GRACE` = 5 s; if the UI did not call
   `close_ack` and `core.idle_for_close()` (no running/queued/prompting turns) → `win.destroy()`. (The UI normally
   intercepts close, saves, asks about running work, then destroys.)
8. Startup error containing HRESULT `8007139F` → message box "Another Simple Harness window from a different version is
   probably still open" (WebView2 data folder in use with different environment options).
9. `RunEvent::Exit`: `core.acp_shutdown()`, `pty::shutdown_all()`, `shellrun::shutdown_all()`,
   `connectors::shutdown()` (kill in-flight `cli` children), `workspace::remove_instance` (only if pid is ours).

`Core::new` additionally: creates `<shHome>\{turns,attachments,cache,cache\work}` (work-cache eviction runs once in the background, §7.3) and `<ws>\.simple-harness\asks`, deletes the asks
`closed` marker, starts `ask::watch`, runs `acp::sweep_orphans` (ACP hosts of crashed app instances), prunes `turns\*`
older than 3 days, background `connectors::clean_orphans(15 min)` + connector-log prune (14 days), resolves copilot
(`doctor::resolve_copilot`) and, lazily, python (`doctor::runtime_python`, only when something asks for it), loads
`models.json` and starts the model-discovery thread, creates the permission broker, loads the work-type definitions
(`connectors::defs::load`, §7.1) and starts the connector scheduler (§7.3).

### 2.3 Rust module responsibilities

| Module | Responsibility |
|---|---|
| `main.rs` | argv dispatch: `--install` → `installer::cli_install`; `--uninstall` → `setup::uninstall_main`; `--setup` → `setup::setup_main`; `--doctor`/`--doctor-fix` → doctor CLI; argv[1] `backup`/`restore` → state CLI; else first non-`--` arg = project folder → `harness_lib::run`. |
| `lib.rs` | Tauri builder, navguard, native commands (`call, embed, webread, zoom (0.5–1.75), titlebar, pick (rfd)`), close watchdog, exit hooks, CLI helpers (`--doctor --out F`, `backup`, `restore`). |
| `core.rs` | `Core` + `Inner` state; `load_config`/defaults; `dispatch` (all `call` sub-commands); session listing/reading; queue/kick/turn lifecycle; Classic `run_turn_p`; ACP orchestration (`acp_ensure/acp_key/acp_setup/acp_make_room/acp_prewarm/acp_shutdown`); steer/cancel; engine-rule texts; standing instructions; context red-line. |
| `acp.rs` | `AcpHost`: spawn `copilot --acp`, JSON-RPC framing (one message per line), request/response correlation, notification sink, permission-request handling hook, handshake, gentle shutdown, orphan registry + sweep, Doctor handshake probe (result shown in Doctor, §9.6). |
| `shellperm.rs` | Shell-command parser (PowerShell/cmd/bash-ish splitting), read-only command catalogue, never-saveable list, git push detection, `ShellRules` decision algorithm, Classic `--allow-tool/--deny-tool` flag synthesis, `acp_args` (strip shell allows). |
| `permask.rs` | Permission **Broker**: open requests → UI cards, answers (once/session/deny/always-prefix), session allowances, saved rules (`permissionRules`), unattended timeout, audit JSONL. |
| `ask.rs` | Asks folder watcher (300 ms), `ask`/`ask-gone` events, answer/skip writers, inbox post/list/withdraw, relay registry/state/lineage/resume, rule texts `RULE_BRIDGE/RULE_READONLY/RULE_UNATTENDED`. |
| `bin\harness-ask.rs` | The agent-side CLI (§6). |
| `lockcheck.rs` | `inuse.<pid>.lock` liveness (pid alive + start-time ≤ lock ctime + 1 s + image is Copilot CLI). |
| `models.rs` | Model discovery probe, `models.json`, effort list, engine/sub-agent defaults, `subagent_rule` paragraph, `effective` (vanished → Auto), probe-session purge (via `sessiondb`). |
| `quota.rs` | Copilot premium-request credits (`api.github.com/copilot_internal/user`) using the Copilot CLI's own stored token (§8.7). |
| **`connectors\`** | **Generic connector runtime** replacing every built-in integration (§7; contracts in 04). Sub-modules: `defs` (work-type definition store: load/validate/save/delete, schema 04 §2, versioned, no secrets); `cli` (adapter 04 §3.1: spawn the named executable with templated args, JSON-on-stdout protocol, Job Object, kill tree at budget); `web` (adapter 04 §3.2: URL templating, `curl.exe` with headers on stdin and `{secret:<NAME>}` substitution, or `auth:"browser"` through a hidden WebView2 that reuses `webread` and the pane's sign-in; response parsing `json` rows path / `csv` / `html-table`; pagination, max 500 rows; for web email / messaging one request block per verb with its own mapping and binary downloads, 04 §3.2.8); `map` (field mapping, filters, `itemUrl`/`itemFolder` templates); `flight` (single-flight per key); `sched` (per-type refresh timer, `refreshMinutes: 0` = no timer, backoff); `cache` (per type/verb memory cache, 04 §6.8.1); `workcache` (the DPAPI-encrypted on-disk work cache of email and messages under `<shHome>\cache\work\<typeId>\`, 04 §6.8.2; avatars stay in `connectors\<typeId>\avatars\`); `fresh` (new-item detection: known sets, baseline, `notify` / `notifyFilter`, emits `work-new`, 04 §6.14); `health` (the `health` verb, Doctor rows, section state); `secrets` (declared `secrets[]` → Credential Manager `SimpleHarness:<typeId>:<name>`, injected at call time only as `SH_SECRET_<NAME>` (cli) or into web headers, 04 §2.8/§8.2); `log` (redacted JSONL); `builtin` (Git repos and the My items sources web page / folder / file / pasted text, expressed as built-in work types); `findit` ("Find it for me": one read-only `copilot -p` turn proposing a `cli` definition, 04 §7). |
| `secrets.rs` | Thin Win32 wrapper: `CredReadW` / `CredWriteW` / `CredDeleteW` / `CredEnumerateW` (generic credentials), fingerprint `len=N sha256:xxxx` (first 8 hex). Never returns a secret value over IPC. |
| `triage.rs` | Per-item triage ledger for every work type (labels from the profile; defaults Done · Not mine · No action needed · Ignore · Clear), noise overrides, seen watermarks (§8.1). |
| `sessiondb.rs` | Read-only access to the Copilot CLI's `session-store.db` (rusqlite) + `events.jsonl` tails: context gauge (`context_usage/detail`), conversation search (`search_sessions/locate`), probe-session purge (§7.4). |
| `views.rs` | Skills list, custom agents list, auth status, about (§7.4). |
| `doctor.rs` | Generic checks + fixes, copilot/python resolution, per-work-type health rows, ACP handshake row (§9.6). |
| `update.rs` | Update check against `updateUrl` (GitHub-releases-compatible), download, SHA-256 verify (required), unzip, self-install, after-restart marker. |
| `installer.rs` | Per-user install/uninstall engine (copy with rename-on-lock + rollback, PATH, shortcuts, Apps & features, deferred clean-up, sandbox). |
| `setup.rs` | Setup wizard and uninstall windows (Tauri app without Core), the `setup` command (wizard + Accounts actions). |
| `accounts.rs` | Copilot CLI sign-in job, connector-secret list/set/remove/test (through `secrets.rs` and the type's `health` verb), `accounts-status.json` cache. |
| `skills.rs` / `skillinstall.rs` | Skills hub (list / uninstall-to-backup / restore); install from folder or zip with safety checks and backups. |
| `backup.rs` | Zip backup / staged restore of `<shHome>`. |
| `workspace.rs` | `sh_home`, workspace resolve, MRU (`workspaces.json`), `instance.json`, `focus_existing`, `running_elsewhere`, item folders (`<ws>\<typeId>-<slug>`), slug. |
| `embed.rs` | Child WebView2 "artifact" browser inside the main window (per-definition `lockPaneToItemUrl` and `hideSiteChromeCss`, OS SSO, PrintToPdf). |
| `webread.rs` + `extract.js` | Hidden WebView2 page reader (My items web pages; `web` work types with `auth:"browser"`). |
| `download.rs` | Downloads/save-as from the artifact browser, folder→zip, `zip_write`. |
| `notify.rs` | WinRT toast with AUMID `SimpleHarness.App`, Open button → `sh-notify-open`; session toasts and new-work-item toasts (tag `work:<typeId>`, §10.3). |
| `titlebar.rs` | DWM caption/text/border colours per skin. |
| `pty.rs` | ConPTY terminals, Job objects, ring buffer, shell-integration hook. |
| `shellrun.rs` | `!` PowerShell one-shots (1 MiB output cap). |
| `zipread.rs` | Shared streaming zip reader + CNG SHA-256 (used by update, installer, harness-setup, skill zip install). |

### 2.4 UI module responsibilities (`ui\src`)

No `localStorage`/`sessionStorage` anywhere — **all persistence goes through the backend** (`save_global`,
`save_workspace`, `set_config`). The browser `confirm()` / `prompt()` / `alert()` functions are never used; every
confirmation or text entry uses the app's own modal dialog component (01 Appendix X3).

| Module | Responsibility |
|---|---|
| `main.ts`, `App.svelte` | Mount; layout shell; autosave effects (600 ms debounce, `JSON.stringify` of the snapshot, only after `store.ready`; `stateFrozen` blocks saves during restore). |
| `lib/store*.svelte.ts` | `class Store` (`export const store = new Store()`), recommended split by area (sessions/turns, work types, automations, settings): all app state (sessions, tabs, convs `Map` + `ver[id]` tick, queues, asks, perms, work-type sections, schedules, chains, relays, settings, layout, dialogs, busy flags), boot sequence, backend event handler `onBackend`, timers, schedule runner, chain runner, auto-continue, recovery. |
| `lib/api.ts` | `call(cmd,args)` → `invoke('call',{cmd,args})`; wrappers `closeWindow, onCloseRequested, bringToFront, requestAttention, notifyWindows, onNotifyOpen, titlebar, pick, embed, embedDl, saveAsDialog, webread (parses `signin:{json}` errors)`; listens to `sh` (batched array). |
| `lib/model.ts` | Types (`SessionInfo, Artifact, Item, Ask, Conv, SubInfo, ActState, WorkType, WorkItem …`), event→item folding, `STEER_PREFIX`, `CLI_CUTOFF_MS = 600000`. |
| `lib/errors.ts` | Error classification catalogue (02/D §3 for wording). |
| `lib/context.ts`, `credits.ts` | Context gauge policy/table; credits chip. |
| `lib/permissions.ts`, `askguard.ts`, `asktidy.ts` | Permission cards & records; ask cards; ```harness-question fallback parsing. |
| `lib/schedule.ts` | Automations (recurrence minutes/hours/daily/weekdays/cron, catch-up, history) — run by the UI via `send_prompt{ask:"unattended"}`. |
| `lib/relay.ts`, `subrecover.ts`, `recovery.ts` | Relay pills/notices; sub-agent report recovery; network-error / cutoff recovery. |
| `lib/terminals.svelte.ts`, `term*.ts`, `osc52.ts`, `shellmarks.ts` | xterm tabs, restore, key handling, OSC 52 clipboard, OSC 133/633 marks. |
| `lib/worktypes.ts`, `connectors.ts`, `itemref.ts`, `triage.ts` | Work-type sections (one per definition + Git repos + My items), polling per `refreshMinutes`, kind renderers (list / email / messages, 04 §7), filters/chips, unread, "n new" chips, triage box, `item:` link resolution. |
| `lib/uimode.ts` | Simple vs Power (`SIMPLE_HIDES` features; a work type shows in Simple only when `visibleInSimple`; new install → Simple; `uiModeWizard` wins once). |
| `lib/setupapi.ts`, `setup.ts` | Setup wizard / Accounts over the `setup` command and `sh-setup` events. |
| `lib/md.ts`, `highlight.ts`, `hl.worker.ts`, `hlasync.svelte.ts` | marked + DOMPurify rendering; highlight.js off-thread. |
| `lib/update.ts`, `whatsnew.ts`, `hints.ts`, `starthere.ts`, `profile.ts`, `instructions.ts` | Update dialog, What's New, hint cards, Start-here, profiles, standing/startup instructions (categories per work type, §6.9). |

Boot (`store.init`, summary): `get_config` → `get_global` ∥ `get_workspace` (failure → `fatal`) → listen events → 10 s
stuck/held checker → `loadAsks`, `loadPerms`, `perm_attend` (15 s) → `refreshSection('live')` → per tab `ensureConv` +
`loadQueue` → `loadEvents(active)` → zoom → `ready=true` → notify-open + focus listeners, `attnTick` (60 s) → auth,
about, presets, models, `work_types_list` → `update_after_restart` (if updated: toast + Doctor; else silent Doctor) →
accounts refresh (if > 1 day) + update check (if > 24 h and `updateUrl` set) → `pushCtxPolicy`, `pushAcpConfig`
(`acp_config{cap}`), `acp_status` → `onCloseRequested` → `refreshContext`. Timers: active tab events 1.5 s; other open
tabs 6 s; connector tick 1 s (per-section intervals: each work type its own `refreshMinutes`, **0 = no timer** (read on
open / ⟳ / F5 only); Git repos 30 min; My items no timer; live 10 s; hosted/history 30 s); schedule tick 15 s; context
refresh 10 s. No other interval is created for a section without a timer.

---------------------------------------------------------------------------------------------------------------

## 3. IPC contract

### 3.1 Native Tauri commands

| Command | Args | Notes |
|---|---|---|
| `call` | `cmd: String, args: Value` → `Result<Value,String>` | Generic dispatcher; runs `Core::dispatch` in `spawn_blocking`. |
| `embed` | `action, args` | `show, bounds, hide, nav, url` (embed.rs); `download, saveas, showfile, downloads, pagetitle` (download.rs). **MUST be `async`** — creating a webview from a sync command deadlocks on Windows. |
| `webread` | `url, timeout?` | Hidden WebView2 page reader (async). |
| `zoom` | `factor: f64` | Main webview native zoom, clamp 0.5–1.75. |
| `titlebar` | `theme` | Runs on main thread, 5 s timeout. |
| `pick` | `mode: folder|file|files|folders|zip, start?, title?` | `rfd` dialog parented to main; default dir `%USERPROFILE%`; `[]` on cancel. |
| `setup` | `action, args` | Wizard + Accounts (§9.4, §9.8); `spawn_blocking`; args never logged. |
| `pty_open` | `args{kind: shell|resume|copilot|skill, session?, cwd?, cols=120, rows=30}, on_data: Channel` | Returns `{id,pid,kind,session,shell,shellPath,fallback,program,cwd,folder}`. |
| `pty_write` / `pty_resize` / `pty_close` / `pty_attach` / `pty_list` | `id,data` / `id,cols,rows` / `id` / `id,on_data` / – | Main-webview only (`main_only` check). |
| `shell_run` / `shell_stop` | `args` / `run` | `!` PowerShell; output on `sh-shell`. |
| `notify` | `title?, body?, key?, activate?, tag?, group?` | Toast with Open button; `tag` / `group` replace an earlier toast with the same tag (new work items: `tag = work:<typeId>`, `group = work`). |

Rule: **any command that creates a webview (embed, webread, download/saveas, and the connector runtime's hidden
`auth:"browser"` reads) must run from an `async fn`** (Tauri runs sync commands on the main thread; WebView2 creation
needs the main-thread message loop → deadlock). Connector calls that need a hidden webview post the creation to the
main thread and wait on a channel from the blocking pool, never from the main thread.

### 3.2 `call` dispatcher semantics

- `dispatch` sets a thread-local **time budget** for the call (children killed at the budget, §7.2). For connector
  verbs the budget is the work type's `budgetSeconds` (default 90, max 600; 04 §2, §6) — the **only** source of truth:
  the UI reads the same value from the definition and waits `budgetSeconds + 5 s` before showing its own timeout, so the
  backend message always arrives first. Non-connector long calls (Doctor, update, skill install) use 600 s.
- **Single-flight:** identical in-flight reads (`work_read`, `work_get_item`, `work_conversations`, `work_messages`,
  `work_directory`) join the leader (key = `cmd + "\u{1}" + args JSON minus refresh`); joined calls log as
  `"<cmd> (joined)"` (04 §6).
- Errors of non-connector commands are plain strings. Connector commands (`work_*`, `secrets_test`) return the
  normalised error object of **04 §5.11** (`{ok:false, error:{code, message, retryable, retryAfterSeconds, details,
  typeId, verb, at}}`); the UI maps the code to the section state of 04 §6.4 (⊘ Unavailable / ⊘ Error, backoff
  1 → 2 → 5 → 15 min), `secret_missing` → **Add secret…** (Accounts ▸ Connector secrets), `auth` with
  `details.signin` → **Sign in…** in the artifact pane, `not_approved` → **Review…**. The My items web-page reader
  (`myitems_read`) keeps the `signin: ` + JSON string prefix.
- Unknown → `Err("unknown command: <cmd>")`.

### 3.3 `call` sub-command inventory

Sub-commands of the baseline that served only removed integrations are **not** implemented; they are listed in Appendix S.

**Config / state / workspace**

| cmd | args | behaviour |
|---|---|---|
| `get_config` | – | Effective config + `backend:"rust"`, `copilotHome`, `shHome`, `workspace`, `workspaceName`, `defaultWorkspaceRoot`, `defaultCwd` (workspace.json `newSessionCwd` if a dir, else workspace), `pid`, `version`, `copilot` (resolve info). |
| `get_global` / `save_global{state}` | | `<shHome>\global.json`. |
| `get_workspace` / `save_workspace{state}` | | `<ws>\.simple-harness\workspace.json`; save returns false if the workspace folder was deleted. |
| `list_workspaces` | | `{recent:[{path,name,at}], last}`. |
| `set_default_workspace_root{path}` | `''` = built-in | config `defaultWorkspaceRoot`. |
| `open_workspace{path}` | absolute | ensure folder, spawn detached `harness.exe <path>`. |
| `workspace_root` | | `{path, workspace, fallback}`. |
| `restart_app` | | spawn successor with `SH_WAIT_PID=<pid>`. |
| `ensure_item_folder{typeId,key,title}` | | per-work-item folder `<ws>\<typeId>-<slug>` (§8.1; Git repos use the repo folder). |
| `reveal{path}` | | `explorer.exe <path>`. |
| `set_config{values}` | only `repoRoots, updateUrl (empty or https URL), pythonExe (empty or existing file), defaultPolicy (must be a policy key)` | → `{saved, restart:true}`. |
| `engine_defaults` / `set_engine_defaults{defaults}` | | config `defaults` (sub-agent kind → model/effort), cleaned by `models::clean_defaults`; → `{defaults, builtin, efforts, kinds}`. |
| `paths_exist{paths[]}` | `~\` expanded | `[{path,dir,file}]`. |
| `profile_save{path,text}` | | writes a `{"format":"simple-harness-profile"}` JSON ≤ 1 MB to an absolute `.json` path. Refuses text that contains a `secrets` value (only names are allowed, §8.8). |
| `about_static` | | version, exe, tauri, webview2 version, workspace, shHome, copilotHome, copilotPathConfig, copilot, python (if resolved), work-type count, backend. |
| `hints_env` | | `{suppressed: SH_HINTS=="0"}`. |
| `log_note{text}` | | appends `<stamp> <text≤500>` to `<shHome>\turns\harness-notes.log`. |
| `close_ack` | | UI accepted the close request. |
| `set_closing{on, asksClosed}` | | stop starting queued turns; `asksClosed` writes `<asks>\closed` (later harness-ask calls answer NO ANSWER at once). |

There is **no `quit` in the `call` dispatcher** (it returns `unknown command: quit`); the UI closes with
`getCurrentWindow().destroy()`. `quit` exists only as a **`setup` action** in the setup/uninstall windows (§9.4;
refused in the main window). There are no legacy `get_state` / `save_state` stubs.

**Sessions / turns / queue**

| cmd | args | behaviour |
|---|---|---|
| `list_sessions{limit?, ids?, query?}` | | Scan `<copilotHome>\session-state\*\events.jsonl` newest first (default `sessionListLimit` 150); hide probe/test sessions by `sessionHideClients/Names/Cwds` regexes unless pinned in `ids`; `query` searches id/name/summary/cwd over all. Row `{id,name,cwd,createdAt,updatedAt(ms),size,live,livePids,running,queued,source,client}`; `source` ∈ `harness|vscode|sdk|terminal|other` (from `workspace.yaml client_name`). |
| `read_events{id, offset? | before?, maxBytes?}` | | Forward from `offset` (first read = last **6 MB** cut at a line boundary) or the chunk ending at `before` ("Load earlier"). Keeps only `KEEP_TYPES`, trims strings > 12000 chars, drops `transformedContent, detailedContent, encryptedContent, reasoningOpaque, supportedNativeDocumentMimeTypes`. → `{offset,start,size,events,truncated}`. |
| `send_prompt{prompt, id?, policy?, model?, cwd?, name?, engine=true, ask=on|off|unattended, askTimeout (≥5, def 1800), acp, agent, effort, context=long|default, standing?, now?, where?}` | | Enqueue a `Req` (new UUID v4 if no id), write standing instructions, refuse if another copilot process holds the session (`…read-only`), emit `queue` + `queued`, `kick()`. → `{id, position}`. |
| `cancel_turn{id}` | | ACP: `session/cancel`, kill after 5 s if still prompting; Classic: `taskkill /PID <pid> /T /F`. (The UI asks first when sub-agents are running, §4.5.) |
| `steer_turn{id,text,step,recover?}` | | §4.5 → `{sent, engine}` / `{sent:false, reason}`. |
| `turn_alive{id}` | | `{running, pids}` (own turn or live lock). |
| `get_queue{id}` / `set_queue{id,version,items[]}` / `clear_queue{id}` / `move_queue{from,to}` | | Snapshot `{id, items[{prompt,policy,model,engine,now,ask,askTimeout,acp,agent,effort}], version, running, held}`; `set_queue` optimistic (version mismatch → "the queue changed…"); `move_queue` = hand-off. |
| `release_hold{id}` | | "Send anyway" at the red line (bypass until next turn end). |
| `context_usage{ids[]}` / `context_detail{id}` | | `sessiondb::latest(ids)` / `detail(id)` (§7.4). |
| `context_policy{policy}` | `{"windows":{model:{tier:tokens}},"red":0.85}` | UI pushes gauge policy (memory only). |
| `context_mark{id,red}` | | UI's polled reading; leaving red releases a hold. |
| `runtime` | | `{running, queues (first 120 chars), maxConcurrent}`. |
| `open_terminal{id,cwd?}` | | Ends warm ACP host (refused during a turn); `copilot --resume <id>` in a NEW console with the standing dir appended to `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`. |
| `shell_blocks_get{id}` / `shell_blocks_save{id,blocks}` | key = sid or `new-<id>` | `<shHome>\shell\<key>.json`. |
| `inbox_post{id,mid,text,update}` / `inbox_list{id}` / `inbox_withdraw{id,mid}` | | cooperative inbox (§6.6). |
| `engine_rule` | | composed texts `{text, file, acp, ask:{bridge,readonly,unattended}}`. |
| `acp_config{cap}` (1–64, def 8) / `acp_status` / `acp_close{id}` / `acp_keep{id}` / `acp_end_all` | | cap; `{cap,hosts[{id,pid,running,alive,idleSecs}],runningTurns,acpTurns}`; tab-closed handling → `after-turn|none|ended`; keep; end all `{ended,kept}`. |
| `relays_list{sid?}` / `relay_lineage` / `relay_dismiss{relay}` / `relay_resume{relay}` | | §6.7. |
| `models_list` / `models_refresh` | | discovered models / force probe. |

**Questions & permissions:** `list_asks`, `answer_ask{rid,answer}`, `skip_ask{rid,reason}`,
`answer_permission{id,requestId,choice,alwaysPrefix?}`, `perm_list`, `perm_records{id}`, `perm_rules` →
`{rules, denied, classic: CLASSIC_READ_ONLY, timeoutMin}`, `perm_rule_add{rule}`, `perm_rule_remove{rule}`,
`perm_attend{ids}`, `set_perm_timeout{minutes}`.

**Work types / connectors** (contracts and payload schemas in 04 §2 and §5; the backend returns the verb's normalised
payload plus the envelope `{typeId, at, cached, ms, partial?, notices?[]}`)

| cmd | args | returns |
|---|---|---|
| `work_types_list` | – | `[{id,label,icon,kind,source,refreshMinutes,budgetSeconds,visibleInSimple,instructionCategory,builtin,health:{state,at,message?}}]` — user definitions in saved order, then the built-ins Git repos (`repos`) and My items (`other`) (the Work-mode order of 02 §2.7.5 is applied by the UI). Never includes secret values. |
| `work_types_get{id}` | | the full definition (04 §2) + `secretsState:[{name,present,fingerprint?}]`. |
| `work_types_save{def, replace?}` | | validates against 04 §2 (unknown keys preserved and ignored, 04 §2.1; `id` `^[a-z][a-z0-9-]{1,31}$`, not a reserved id, 04 §2.2; budgets 10-600); writes `global.json workTypes[]`; a save with `approve:true` (the trust checkbox, 04 §7.16 step 6) writes `trust`, otherwise a changed execution field leaves the type **Needs review** (04 §8.4); `replace:false` and an existing id → error "A work type with this id already exists". → `{saved, id, warnings[]}`. |
| `work_types_delete{id}` | | 04 §6.11: removes the definition, its caches, scheduler entry, watch lists, watermarks, failures, filters, intervals and `<shHome>\connectors\<id>\`, and deletes its Credential Manager secrets (the UI calls it when the 10 s Undo window expires); keeps triage-ledger rows 30 days. → `{deleted, secretsRemoved}`. |
| `work_types_test{def | id, verb="list", args?, sample?}` | | dry run of an unsaved or saved definition (for web email / messaging one request block, with `sample` inputs such as `{id}` / `{attId}` / `{convId}` / `{userId}` from the previous test, 04 §7.16): runs the verb with the definition's budget, returns `{ok, ms, rows (≤ 20, mapped), rawSample (≤ 4 KB, redacted), errors[], warnings[]}` (Add-work-type dialog preview, 04 §7). |
| `work_read{typeId, refresh?, since?, folder?, filters?}` | | the `list` verb (email: `list --since <iso> [--folder]`): `{items[], notices[]}` mapped through `fields`; cached per 04 §6. |
| `work_get_item{typeId, itemId, cachedFirst?}` | | the `get` verb: list rows: the item; email: `{headers, html?, text?, attachments[{id,name,size,inline}]}` (html sanitised again in the UI shadow root). Email: with `cachedFirst` the work-cache copy is returned at once (`{…, diskCachedAt}`) and the fresh result follows as a `work-item` event; on an error other than `not_found` with a cached copy → the copy with `diskCachedAt` and `error` (04 §6.8.2). Also used to resolve `item:<typeId>/<itemId>` links. |
| `work_attachment{typeId, itemId, attId, dest?}` | | the lazy attachment fetch (cli `attachment <id> <attId>`, or the web `attachment` request, 04 §3.2.8); served from the work cache when its bytes were stored at an earlier open / save; writes to `dest` or `<shHome>\attachments\<ms>-<safe name>` → `{path, size, mime}`. |
| `work_conversations{typeId, refresh?}` | | messages kind: `{conversations[{id,title,type,members,lastActivity,avatar?}]}`. |
| `work_messages{typeId, convs:[{id, since?}], last=10}` | | messages kind: per conversation `{id, ok, messages[]?, error?, diskCachedAt?}` (partial results; one conversation failing never fails the call; per-conversation timeout 04 §6; a failed conversation returns its work-cache messages with `diskCachedAt`). |
| `work_directory{typeId, query?}` | | messages kind, optional verb: people/conversation picker source. |
| `work_photo{typeId, userId}` | | messages kind, optional verb: avatar → cached `<shHome>\connectors\<typeId>\avatars\<sha256(userId)[0..16]>.{png|jpg|gif|webp|none|fail}` (04 §5.7; 7 d) → `{dataUrl?}`. |
| `work_health{typeId}` | | runs `health` (04 §5) → `{state: ok|warn|error|unknown, message?, ms}`; also used by Doctor and Accounts ▸ Test. |
| `work_cache_info{typeId?}` | | work-cache sizes `{types:[{typeId, entries, bytes}], totalBytes}` (Settings ▸ Advanced, Connectors ⋯ tooltip). Never content. |
| `work_cache_clear{typeId?}` | | deletes one type's work cache, or every type's without `typeId` (04 §6.8.2) → `{cleared, bytes}`. |
| `work_new_seen{typeId, itemIds?}` | | the UI reports that the section was opened (no ids) or items were opened, so `fresh` drops them from the unseen set it reports with later `work-new` events → `{}`. |
| `work_find_it{typeId?, goal, dir?}` | | "Find it for me": one read-only `copilot -p` turn (180 s) proposing a `cli` source (command, args, rows path, columns), then an automatic `work_types_test` preview (04 §7). |
| `triage_set{typeId, itemId, label, ref?}` | `label` = a profile label id or `clear` | writes the triage ledger (§8.1) → `{itemId, triage}`. |
| `triage_get{typeId, itemIds?}` | | ledger rows for a type. |
| `noise_set{typeId, itemId, value: noise|not-noise|clear}` | | manual noise override for email kinds (rules themselves live in the definition, 04 §4.1). |
| `seen_set{typeId, convId, at}` | | messages kind seen watermark. |
| `secrets_list` | | `[{typeId, name, label, present, fingerprint: "len=N sha256:xxxxxxxx"?}]` for every declared `secrets[]` entry. |
| `secrets_set{typeId, name, value}` | | `CredWriteW` `SimpleHarness:<typeId>:<name>`; the value travels once over IPC, is never logged or echoed → `{present, fingerprint}`. (Also reachable as a `setup` action from the Accounts window.) |
| `secrets_remove{typeId, name}` | | `CredDeleteW`. |
| `secrets_test{typeId}` | | = `work_health{typeId}` with the current secrets. |

**Built-in sources and other reads:** `repos{refresh?}` / `repo_status{path}` (Git repos built-in work type: walk
`repoRoots` depth 2 for `.git`; `git status --porcelain -b`, `git log -8`, `git remote -v`; cache 600 s);
`myitems_probe{spec}` / `myitems_read{spec}` (My items custom connectors: web page / folder / file / pasted text; a
"skill or command list" My items entry is stored as a `cli` work type, §7.5); `views{view: skills|agents|auth|about}`
(any other view → `unknown view: <v>`); `search_sessions` / `search_locate`; `read_file{path}` (dir listing ≤ 5000
entries with hidden/system flags; text ≤ 2 MB; media/pdf ≤ 40 MB base64; else `other`); `save_attachment{name,b64}` →
`<shHome>\attachments\<ms>-<safe name>`; `open_external{target}` (only `https?:|mailto:` or an existing path →
`ShellExecuteW "open"`; work-item URLs are `http`/`https` only, 04 §2.6); `guide_read{doc: guide|
features}`; `guide_img{name}` (data URL).

**Ops:** `doctor_check`, `doctor_fix{id,opts}`, `update_check`, `update_apply`, `update_after_restart`, `skills_list`,
`skills_uninstall`, `skills_backups`, `skills_restore`, `skills_source_inspect`, `skills_source_install`, `auth_login`
(visible `cmd /k "<copilot>" login`), `auth_logout` (visible console telling the user to type `/logout` — no
non-interactive logout exists), `auth_quota{login, refresh}` (cached 300 s), `state_backup{path?, includeWorkCaches?}`,
`state_restore{path}`.

**No backend commands exist for schedules/automations/chains**: they live in `workspace.json` and the UI fires them via
`send_prompt{ask:"unattended"}`.

### 3.4 Event channels

Channel **`sh`** — payload is always an **array** of objects with a `kind` discriminator (the UI iterates; every emit
may wrap one object, the array shape is a contract for batching).

| kind | Payload |
|---|---|
| `queue` | queue snapshot `{id, items, version, running, held}` |
| `queued` | `{id, position}` |
| `hold` | `{id}` queue held at the red context line |
| `start` | `{id, pid, policy, cwd, prompt≤200, engine?:"acp"}` |
| `stream` | `{id, events:[…]}` CLI events (minus `STREAM_SKIP`) + ACP synthetic deltas |
| `end` | `{id, exitCode, usage, stderr (tail 2000; empty if steered), context, steered}` |
| `steer` / `steer-done` | `{id, engine}` / `{id, ms, stopReason, error}` |
| `acp` | `{id, warm:true}` / `{id, warm:false, why}` |
| `acp-via-p` | `{id, why}` (first turn / model change ran on -p) |
| `acp-restart` | `{id, why}` (process ended / policy changed / instruction or question settings changed) |
| `acp-fallback` | `{id, reason}` (ACP start failed → this turn on -p) |
| `agent-failed` / `effort-failed` | setting agent / reasoning_effort failed |
| `model-fallback` | `{model, where, id}` (model no longer offered → Auto) |
| `models` | `{models, efforts, at, source}` |
| `ask` / `ask-gone` | `{id: sid, ask: req}` / `{id, rid}` |
| `permission` / `permission-gone` / `permission-rules` | permission cards (§5) |
| `link-offer` | `{url, blocked:true}` |
| `embed-nav` / `embed-blocked` | `{url}` artifact browser navigation (§10.1) |
| `embed-loading` / `embed-shown` | `{url, key, gen}` / `{url, gen, reason: started|finished|timeout}` load state machine (§10.1) |
| `work-updated` | `{typeId, at, count, newCount}` a scheduled background read finished (the UI re-reads from cache) |
| `work-health` | `{typeId, state, message?}` health changed (section ⊘ / Doctor row) |
| `work-new` | `{typeId, count, unseen, items:[{id, title, subtitle, convId?}] (newest first, ≤ 5)}` new items of a read that pass the type's `notify` rules (04 §6.14); the UI raises the toast / Attention row (04 §7.7) |
| `work-item` | `{typeId, itemId, item}` the background refresh of an item first served from the work cache |
| `work-types` | `{ids[]}` definitions changed (another window saved / profile import) |
| `update` | `{phase: download|verify|unzip|install|done|error, …}` |

Other channels: **`sh-pty`** `{kind:"pty-exit"|"pty-ended", id, code, session}`; **`sh-shell`** (`!` runs: `out`
text chunks, `end` exit code); **`sh-notify-open`** `{key}`; **`sh-setup`** (setup/Accounts windows and Accounts
actions: `install, uninstall, phase, done, accounts, copilot-login, accounts-status, close-refused`). Each PTY also
streams bytes through its own `tauri::ipc::Channel<InvokeResponseBody>` (raw, not JSON-encoded).

### 3.5 Threading model

- Every `call` runs on Tauri's blocking pool. Turns run on dedicated `std::thread`s (`kick` spawns `run_turn`). ACP hosts
  have a stdout reader thread each. Live tails poll files every 80 ms (Classic) / 120 ms (ACP). `ask::watch` polls 300 ms.
  The connector scheduler is one thread with a 1 s tick that starts due reads on the blocking pool (§7.3).
- Shared state `Mutex<Inner>`: running turns, per-session `VecDeque<Req>` queues with a version counter `qver`
  (optimistic concurrency), red/held/bypass sets, warm ACP hosts, close flags, steer state, ACP agent per session,
  context policy, ACP cap. Connector state (definitions, caches, flights, health) lives in its own `Mutex` inside
  `connectors`, never inside `Inner`.
- Never hold a lock across a child-process wait, an HTTP call or an RPC; emit events after releasing it.

---------------------------------------------------------------------------------------------------------------

## 4. Engines in depth

### 4.1 Common turn model (`core.rs`)

`Req` fields (one per prompt): `prompt, policy, model, cwd, name, new, engine (add the engine-rule dir), now (typed while
idle → runs even at red context), ask ("on"|"off"|"unattended"; default "on"), ask_timeout (s, ≥5, default 1800),
acp (bool), agent ("" = none), effort ("" = model default; one of EFFORTS), context ("long"|"default")`.

- **Per-session FIFO queue** (`VecDeque<Req>`) + version counter. At most `maxConcurrent` (config, default **4**)
  sessions run at once. `kick()` starts the next eligible request of each idle session on a new thread. (The composer
  always sends `now:true`; queueing behind a running turn is the backend's job.)
- **Red-line hold:** after a turn ends, `finish_turn` reads the context; if `tokens / window >= red` (default **0.85**)
  the session is marked red and its queue is **held** (`hold` event) unless the front request is `now` or the user
  pressed *Send anyway* (`release_hold` → bypass until the next turn end). Leaving red (`context_mark{red:false}`)
  releases the hold. Window lookup order (identical in Rust `context_window` and UI `resolveWindow`): CLI-reported
  `limit` → `windows[model][tier]` → `windows["*"][tier]` → `windows[model].default` → `windows["*"].default`.
- **Session ids:** Simple Harness generates UUID v4 itself for new sessions and passes `--session-id` (Classic).
- **Engine choice** `turn_on_acp(policy, acp, ask) = policy == "scoped" || (acp && ask != "unattended")`.
  → Non-Scoped unattended turns (automations, chains, auto-continue) run **Classic**; **Scoped always runs ACP**, even
  unattended (its permission cards then time out to Deny, §5.5). The UI freezes a session's engine at its first Simple Harness
  turn; picking Scoped moves a Classic session to ACP.
- **ACP exceptions that run on `-p` anyway** (`acp-via-p` event, then `acp_prewarm` in background): (a) the **first turn
  of a new session** — sessions must be *created* by `-p --context long_context` because ACP `session/new` only gives the
  default 200k tier; (b) any turn that **changes the model** — `session/set_config_option model` over ACP drops the
  session to the default tier permanently; (c) ACP start failure (`acp-fallback`); (d) a Classic steer restart. On those
  turns Scoped gets the Classic hardening flags (§5.2).
- **Never two writers:** a `-p` turn on a session that has a warm ACP host first ends that host. Before any turn on an
  existing session, live `inuse.<pid>.lock` files in `session-state\<id>` that are not this window's ACP hosts or
  embedded resumes → error `session is open in another copilot process … read-only` (the UI shows a read-only banner).
  Measured: a second `-p --session-id` process into a running session cannot reach the first one's agents and marks them
  cancelled — never do it.
- **Standing instructions** (per session, opt-in; UI sends `standing` text): written to
  `<shHome>\instructions\<sid>\harness.instructions.md` with front-matter `---\napplyTo: '**'\n---`; only rewritten when
  the text changes.
- **Turn end** (`finish_turn`): withdraw the session's open questions (ask-gone), read context (`sessiondb::latest`,
  §7.4), compute red, release the slot, emit `end`, `kick()`.

### 4.2 Classic engine (`copilot -p`)

Exact command line (`build_cmd` + `turn_flags`):
```
<copilotPath> -p <prompt> --session-id <sid> --output-format json --no-color
   <config.policies[policy] (a JSON array of CLI args); unknown policy → read-only flags>
   [Scoped hardening: --allow-tool=shell(<cmd>:*) for each CLASSIC_READ_ONLY + saved prefix (minus provider-writer
                      and runner prefixes)  +  --deny-tool=shell(<x>) for CLASSIC_GIT_DENY + CLASSIC_GIT_GLOBAL_DENY]
   [--allow-tool=shell(harness-ask:*)      when ask=="on" and the shell is not denied]
   [--model <m>]   (new session with no model → "auto", passed explicitly)
   [--agent <name>] [--effort <e>]
   --context long_context               (always; "default" only for a NEW session that chose it)
   [--name <cleaned name>]              (new sessions; `"`→`'`, control chars→space)
```
Environment: `SH_SESSION_ID=<sid>`, `SH_ASK_DIR=<ws>\.simple-harness\asks`, `SH_ASK_MODE=<on|off|unattended>`,
`SH_ASK_TIMEOUT=<s>`, `PATH=<exe dir>;<PATH>` (only when `harness-ask.exe` exists beside `harness.exe`; same for ACP), `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` = existing value + `,`-joined
`<shHome>\instructions\<sid>` (if standing) + `<shHome>\instructions\_engine` (if `engine`) + exactly one ask dir
(`_engine-ask` when ask=on and shell allowed / `_engine-ask-ro` when ask=on and shell denied /
`_engine-ask-unattended` when unattended; none when off). Creation flags `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`;
stdin null; cwd = request cwd → session `workspace.yaml cwd` → config `defaultCwd` → home.

Output handling:
- stdout → **file** `<shHome>\turns\<sid>-<ms>.out.jsonl`, stderr → `<sid>-<ms>.err.log` (files, not pipes, so the
  CLI survives a Simple Harness exit/crash and a restarted Simple Harness re-attaches by reading `events.jsonl`).
- Tail the out file every **80 ms**, parse each complete JSON line; drop `STREAM_SKIP` types
  (`session.skills_loaded, assistant.tool_call_delta, session.background_tasks_changed, session.mcp_servers_loaded,
  session.tools_updated`); batch into `stream` events. Typical stdout order: `session.mcp_servers_loaded`,
  `session.skills_loaded`, `session.tools_updated`, `user.message`, `assistant.turn_start`, `model.call_start`,
  `assistant.message_start`, `assistant.message_delta`*, `assistant.tool_call_delta`*, `assistant.message`
  (with `toolRequests`), `tool.execution_start`, `tool.execution_partial_result`*, `tool.execution_complete`,
  `assistant.turn_end`, `session.usage_checkpoint`, `assistant.idle`, then
  `{"type":"result","sessionId","exitCode","usage":{premiumRequests,totalApiDurationMs,sessionDurationMs,codeChanges}}`.
  `*` = `ephemeral:true` (stdout only). All other events carry the same `id` as their copy in `events.jsonl` →
  **dedupe by event id** in the UI.
- Exit code from `try_wait`; stderr tail (2000 chars) in `end`.
- **Stop** = `taskkill /PID <pid> /T /F` (tree kill). Turn logs older than 3 days pruned at start.
- Timing (measured): cold `-p` turn ≈ 27–34 s for a trivial prompt (15–20 s CLI start-up); warm ACP ≈ 3 s.

### 4.3 Session-state files (read-only inputs from the CLI)

`<copilotHome>\session-state\<id>\`:
- `events.jsonl` — the conversation. Read with `read_events` (first read = last 6 MB). `KEEP_TYPES` = `session.start,
  session.resume, user.message, assistant.message, tool.execution_start, tool.execution_complete, subagent.started,
  subagent.completed, subagent.failed, system.notification, session.error, abort, session.model_change,
  session.compaction_complete, skill.invoked, session.usage_checkpoint, session.shutdown, permission.requested,
  permission.completed`. Strings trimmed to 12000 chars; keys dropped: `transformedContent, detailedContent,
  encryptedContent, reasoningOpaque, supportedNativeDocumentMimeTypes`. Model detection: last
  `session.model_change.newModel` or `session.start|resume.selectedModel` in the last 512 KB (never the model named in a
  reply — with `auto` replies name the resolved model). Other event types seen: `assistant.turn_start/end`,
  `system.message`, `session.workspace_file_changed`, `session.permissions_changed`, `session.binary_asset`,
  `session.info`, `hook.start/end`, `session.compaction_start`, `session.auto_mode_resolved`, `tool.user_requested`,
  `session.truncation`, `subagent.selected/deselected`.
- `workspace.yaml` — flat YAML: `id, cwd, client_name, name, user_named, summary_count, summary, created_at,
  updated_at`. `name` may be a block scalar (`|`, `|-`, `>`, `>-`, with `+`/indent digit/comment) → take the first
  non-empty line. Session label = name → summary → first line of first `user.message` (first 256 KB) → cwd folder name.
- `inuse.<pid>.lock` — 6-byte file holding the pid, written a few seconds after the CLI starts. **Live** iff
  (a) pid running (`GetExitCodeProcess == STILL_ACTIVE`), (b) process start time ≤ lock creation + 1000 ms (PID reuse),
  (c) image is `copilot.exe` / `copilot-*.exe`, or `node.exe` whose command line contains `@github/copilot`,
  `/copilot/index.js`, `/copilot/npm-loader.js` or `/bin/copilot`. Used for: session list `live/livePids`, the
  read-only guard, `turn_alive`, ACP orphan sweep, relay status. A clean exit removes the lock.
- `checkpoints\`, `files\`, `research\` — not read by the app.

`<copilotHome>\session-store.db` (SQLite, schema_version 10) is read by `sessiondb.rs` (rusqlite), read-only
(`mode=ro`): FTS5 `search_index(content, session_id, source_type, source_id)` (turn rows `<sid>:turn:<N>` whose content
= `user_message + "\n" + assistant_response`; `<sid>:ckpt:<n>:<kind>`; `<sid>:workspace:<path>`; no tool output
indexed; rows appear when a CLI *process* ends — ACP turns only when the process exits; `turn_index` is NOT the n-th
`user.message`), `sessions`, `turns`, `assistant_usage_events` (per-request `created_at, model, agent_id, initiator,
reasoning_effort, token_details_json, total_nano_aiu, cache_write_tokens, input_tokens`). The only write is the
probe-session purge (§7.4), which opens a separate read-write connection.

Session source classification (`list_sessions.source`) from `client_name`: `simple-harness` → harness / vscode / sdk /
terminal / anything else → other. Hidden by default: `sessionHideClients ["harness-probe","probe"]`, `sessionHideCwds` (default regexes
`(?i)harness-scratch`, `(?i)harness-[a-z-]*probe`, `(?i)\\\.simple-harness\\`), `sessionHideNames`, model-probe cwd and pending ids.

### 4.4 ACP engine (`copilot --acp`, `acp.rs` + `core.rs`)

- **One warm process per session**; JSON-RPC 2.0, **one JSON message per line** on stdin/stdout. Spawn
  `<copilot> --acp <acp_args>` with cwd = session cwd, `CREATE_NO_WINDOW`, stderr → `<shHome>\turns\acp-<nonce>.err.log`.
  **Not** placed in a kill-on-close job and **never tree-killed** (detached children such as a password manager must
  survive; attached shells end when the CLI exits cleanly).
- `--session-id` is refused with `--acp`; `--model`/`--name` are accepted but ignored (measured) → never pass them.
- Environment (`acp_setup`): `SH_SESSION_ID=acp-<nonce>` (Simple Harness writes the real sid to `<asks>\acp-<nonce>.sid`
  so harness-ask can map it), `SH_ASK_DIR/MODE/TIMEOUT`, `SH_ACP_OWNER=<app pid>`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` =
  existing + `instructions\acp-<nonce>` (copy of the standing text) + `instructions\_engine-acp` + ask dir, `PATH` with
  exe dir first.
- **Handshake:** `initialize {protocolVersion:1, clientCapabilities:{}, clientInfo:{name:"simple-harness", version}}` (timeout
  90 s) → `session/load {sessionId, cwd, mcpServers:[]}` (300 s; the history replay as `agent_message_chunk` updates is
  dropped; the reply's `configOptions` / `models` are a free model discovery; `reasoning_effort.currentValue` is the
  *process* default, not the session's). An empty session (no events) cannot be loaded ("Resource not found").
- **Per turn:** optional `session/set_config_option {sessionId, configId:"agent", value}` and
  `{configId:"reasoning_effort", value}` (60 s each; failures → `agent-failed` / `effort-failed`; effort is re-applied
  after **every** load when the session has one) → `session/prompt {sessionId, prompt:[{type:"text", text}]}` (no
  timeout) → result `{stopReason, usage}`. **Never** set `model` via `set_config_option`.
- **Cancel:** `session/cancel {sessionId}` sent as a **notification** (as a request it fails "Method not found"); it
  stops a running shell call in ~0.1–2 s and the prompt returns `end_turn` with an `abort` event; open permission
  requests answered `{"outcome":"cancelled"}`; if still prompting after 5 s → kill copilot.exe.
- **Incoming requests:** only `session/request_permission` is handled (§5.4); any other method → JSON-RPC error
  `-32601 "Simple Harness does not support <method>"`. Notifications (`session/update`) go to the active turn's sink; a
  `last_update` timestamp is kept (eviction quiet period). On CLI ≥ 1.0.105 `session/prompt` stays open until
  background agents finish (the main agent wakes on `system.notification`); on 1.0.80 the agent may start unsolicited
  turns after the prompt returned — both must be tolerated.
- **Live view merge:** the CLI writes `events.jsonl` during an ACP turn; a tail thread reads new lines from the pre-turn
  file size every 120 ms and merges ACP stream deltas into synthetic ephemeral events:
  `agent_message_chunk` → `assistant.message_delta {messageId:"acp:<turnstamp>:<segment>", deltaContent}` (segment
  increments at each `tool_call`); `tool_call_update` (status not completed/failed; content is the **cumulative**
  output so far) → `tool.execution_partial_result {toolCallId, partialOutput (tail 12000)}` coalesced per call;
  `agent_thought_chunk` → `harness.thought_delta` (reasoning).
- **Process key** `acp_key = policy|args|engine=<bool>|ask=<mode>/<timeout>|standing=<hash>`; a turn whose key differs
  from the warm host's restarts the process (`acp-restart {why}`).
- **Warm pool cap:** `ACP_CAP` = **8** per window (`acp_config{cap}` 1–64, pushed by the UI). `acp_make_room` evicts
  the **LRU idle** host, never one that is running a turn, one the agent wrote to in the last **20 s** (`ACP_QUIET`), or
  one whose session has open sub-agents (`subagent.started` minus completed/failed since the process start offset) — if
  nothing is evictable the cap is exceeded.
- **Tab close:** `acp_close` ends the host now, or after its running/queued turns (`acp_close_after`); `acp_keep`
  cancels that (called when the tab is reopened). `acp_end_all` ends idle hosts.
- **Orphan registry:** `<shHome>\acp\<app pid>.json = [{pid,sid}]`; at start `sweep_orphans` ends hosts of dead app
  pids whose session lock is still live (`taskkill /F` on copilot.exe only).
- **Gentle shutdown** (app exit / host end): cancel running turns (≤ 5 s) → **close stdin** (the CLI exits by itself in
  ~1 s, ending its attached shells and removing its lock) → wait `EXIT_GRACE` 3 s → terminate copilot.exe only.
  ACP turns therefore die with Simple Harness; Classic turns survive it.
- **Fallback:** ACP start failure → `acp-fallback {reason}`, this turn runs on `-p`, session stays ACP.
- **Doctor handshake** `acp::handshake`: `copilot --acp` + `initialize` in a temp dir
  `%TEMP%\harness-doctor-handshake-<pid>-<ms>-<n>` with `COPILOT_HOME` set and `SH_*` stripped; deletes any session it
  created; returns agent version + seconds.
- Measured: spawn+initialize ≈ 3 s, `session/new` ≈ 5.5 s, warm turn ≈ 2.8–4 s; idle warm process ≈ 245 MB; when the
  parent is killed the ACP child exits within 1–4 s (broken pipe).

### 4.5 Queue, steer, stop — per engine

| Action | Classic | ACP |
|---|---|---|
| Enter while running | `send_prompt` → queued (FIFO), runs after the turn | same. **A new `session/prompt` while background sub-agents run cancels them within ~1 s** (also after the turn ended) — the UI warns. |
| Steer (`steer_turn{id,text,step,recover?}`) | Insert at queue front `Correction to my previous request (the turn was stopped after step <n>): <text>. Continue from where you were.` (+ `recover` text with lost sub-agent reports), mark steered, `taskkill /T /F` the `-p` process; its `end` has `steered:true` (no error) and the corrected turn starts. | Second `session/prompt` on the open turn (returns in ~30–60 ms with `end_turn`; the agent absorbs the text at its next step; nothing in flight is cut) → events `steer`, `steer-done {ms, stopReason, error}`. On error the UI re-holds the text. |
| UI steer gating | Held until the current tool call completes (tool boundary gap measured 64–636 ms); while sub-agents run the steer is posted to the **inbox** (`inbox_post {mid:"st…", text, update:true}`) instead, polled with `inbox_list` every 1.5 s; if the turn ends first → `inbox_withdraw`, then sent as the next prompt (or counted delivered if already taken). | Same holding; additionally held while a background sub-agent runs even after the turn ended. |
| Stop (`cancel_turn`) | tree kill | `session/cancel` notification; kill after 5 s |
| Stop confirmation (UI, every Stop entry point: Stop button, Esc Esc, palette, tab menu, Attention Center) | When sub-agents of the turn are running, **every Stop asks first** with the same confirm dialog as Esc Esc (their work would be lost); otherwise it stops at once. | same |
| Queue edit | `set_queue{id,version,items}` optimistic; `clear_queue`; `move_queue` (hand-off) | same |

`STEER_PREFIX = "Correction to my previous request"` is mirrored in `ui/src/lib/model.ts` (the UI renders such prompts
as steers). `@<name> <text>` relays to sub-agents go through the inbox with `mid:"rl<rid>"`; unpicked ones are withdrawn
at turn end.

### 4.6 Auto-continue (Classic idle cutoff) — UI logic (`store.afterCutoff`)

Measured: in `-p` the CLI exits **~10 min after the main agent goes idle** (`CLI_CUTOFF_MS = 600000`), writing
`abort` + `subagent.completed {cancelled:true}` for still-running background agents (their work is lost). On `end`:
- Compute `activity(conv)`; state `cancelled` = process finished with a sub-agent still open or cancelled.
- If cancelled and (exit 0, or exit ≠ 0 caused by a transient network error with `recoverNet` on): if
  `meta.autoCont < MAX_AUTO_CONTINUE (2)` → increment, toast, and send **unattended**:
  ```
  Simple Harness: these background agent(s) were cancelled when the previous non-interactive turn ended (the CLI exits about 10 minutes after you go idle):
  - <name>: <desc>
  …

  Relaunch them to finish their work (tell each one what had already been done; check the files they touched first), then wait for them with read_agent (wait: true) until they complete before you end your turn. Report the outcome.
  ```
  else toast "…Auto-continue stopped; use Continue." (manual Continue sends the same prompt attended).
- Any other end resets `autoCont = 0`. A user Stop (`byUser`) never auto-continues or offers Retry.

### 4.7 Network-error recovery, stall detection, sub-agent tracking

- **Transient classification** (`recovery.ts`): transient = HTTP 429/502/503/504 or network text (reset, TLS EOF,
  timeout) in the CLI's "Last error:" part; never transient for error types authorization/authentication/quota/model/
  content_filter, HTTP 400/401/402/403/404/413/422, or fatal text (/login, quota, content filter). `turnFailure` = the
  main agent's last `session.error` with no assistant reply after it.
- Measured: ACP transient errors self-heal (CLI retries 5×, prompt stays open, sub-agents keep running — do nothing);
  Classic transient error → `session.error`, `assistant.idle`, then the 10-min cutoff kills sub-agents (exit 1).
- **Policy:** never send anything on a network error while sub-agents run (notice only, with a tip to use ACP for long
  delegations); auto-continue after a Classic cutoff that followed a transient error; **Retry** offer (60 s toast,
  resends the last prompt) for a failed turn without sub-agents (`recoverNet`, default on).
- **Failed sub-agents:** `subagent.failed {agentId, parentId, data:{toolCallId, agentName, agentDisplayName, error,
  model, firstDispatchedModel, totalToolCalls, totalTokens, durationMs}}` → one toast with **Resume work…** that
  appends a hand-off prompt to the composer (never auto-sent, never `read_agent`). `subagent.failed` MUST be in
  `KEEP_TYPES`, otherwise a failed child read from the file looks "cancelled at cutoff".
- **Lost sub-agent reports** (`subrecover.ts`, Classic only): after a Stop/steer kill, scan the last turn (from the last
  main `user.message`) for `task` tool starts; per `agentId` (= the task call's `toolCallId`) find `subagent.completed`
  and the agent's final `assistant.message`; exclude ones already reported (`read_agent` after the end, sync task
  return), cancelled/failed ones, and ids in `meta.recovered` (last 50). States `finished` (final message ≤ 4000 chars
  + " …(cut)") or `vanished` (file ends at `subagent.started`). Their `recoveryText` is appended to the next prompt
  (`prompt + "\n\n" + text`) or sent as `recover` with a Classic steer.
- **Stuck "Working"** (every 10 s): a tab whose `events.jsonl` shows the turn ended and `turn_alive` reports no process
  for 30 s is marked finished.
- **Stall warning** (UI, `ConvBody STALL_MS`): no new event for **5 min** → "⚠ No activity for N min"; suppressed while a permission card is
  pending or a tool/sub-agent is in flight. Separately the **Needs attention / Attention Center** reason `stalled`
  (`lib\attention.ts STALL_MS`) fires for a running turn with no new event for **10 min** (or a turn whose sub-agents
  were cancelled at the CLI cutoff). (Relays: stalled after 10 min without events, §6.7.)
- **Sub-agent tracking:** built purely from `events.jsonl` (`subagent.started/completed/failed`; sub-agent events carry
  `agentId`; their prompts have `data.source = "agent-<sid>"`; skill context messages `source = "skill-<name>"`).
  `activity()` → `idle | working | waiting (main idle, subs open) | cancelled`.
- **First turn fails** → the draft is restored (session not created).

### 4.8 Model, agent, effort, context tier

- **Model discovery** (`models.rs`): a hidden `copilot --acp` probe (env stripped of `SH_*` etc., cwd
  `<shHome>\model-probe`, `clientInfo.name = "harness-model-probe"`): `initialize` + `session/new {cwd, mcpServers:[]}`
  (90 s) → parse `configOptions` id `model` (`value, name, _meta.copilotPriceCategory`) and id `reasoning_effort`
  (fallback shape `models.availableModels[{modelId,name,_meta}]`) → `session/close` (10 s) → **delete the throwaway
  session** (session-state folder + its `session-store.db` rows via `sessiondb::purge_probe`, §7.4, 60 s budget; if the DB
  is locked, the id goes to `model-probe\pending.json` for the next try). Thread: sleep 20 s after start, then hourly
  check; probe at start-up unless `models.json` is < 10 min old (`STARTUP_MIN_AGE`), else every 24 h (`REFRESH_AGE`);
  `modelDiscovery:false` disables; `models_refresh` forces. Every warm `session/load` reply also refreshes the store.
  `session/new` result shape (recorded in `testdata\m1-session-new.json`): `sessionId`, `models{currentModelId,
  availableModels[]}`, `modes`, `configOptions[{type:"select", id, name, category, currentValue, options[{value, name,
  _meta}], description}]` with ids `mode, model, reasoning_effort, agent, allow_all`.
- **Arrangement:** Auto first, then the **latest** of each family `["Opus","Sonnet","Gemini","GPT"]` (highest version;
  tie → higher price class high > medium > low; `SPECIALISED ["codex"]` variants are never "latest"), then all others.
  Store = memory + `<shHome>\models.json`; config `models` list only when no cache and no discovery
  (source `"config"`).
- **Auto:** the CLI's `currentModelId` is the user's CLI default, not `auto` → new sessions with no model pass
  `--model auto` explicitly. `models::effective(model, new)`: empty + new → `auto`; model not in a real discovered list
  → `auto` + one-time `model-fallback` toast; config-fallback list → unchanged.
- **Custom agent:** Classic `--agent <name>`; ACP `set_config_option configId=agent` (does not touch the context tier;
  writes `subagent.selected`). Agents come from `~\.copilot\agents` and the repo's `.github\agents`. Name validated
  `[A-Za-z0-9._-]{1,80}`, not starting with `-` or `.`.
- **Effort:** `EFFORTS = ["none","minimal","low","medium","high","xhigh","max"]`; Classic `--effort`; ACP
  `reasoning_effort` after every load. "" = model default (nothing set).
- **Context tier:** fixed at session creation. Create with `--context long_context` (default) or `default` when the user
  chose it for a new session. ACP cannot create long sessions and has no tier option.
- **Engine defaults** (config `defaults`, `engine_defaults` / `set_engine_defaults`): built-ins =
  `orchestrator {model:"", effort:"", context:"long"}`, `subagents {explore: newest Sonnet/medium, research: newest
  Sonnet/medium, task: newest Gemini Flash/"", general-purpose: ""/"", custom: ""/""}`, `terminalChat: newest
  Sonnet/medium`. `SUBAGENT_KINDS = [explore, research, task, general-purpose, custom]`. Saved values overlay field by
  field (model id `[A-Za-z0-9._-]{≤80}`, effort in EFFORTS or "", context default|long). They are injected into the
  engine rule as the `subagent_rule` paragraph (§6.8).

### 4.9 Context gauge, prompt cache chip, credits

- **Readings** (`sessiondb::latest(ids)`, §7.4): `{tokens, model, tier, limit?, cache?, split?}` per session from
  `events.jsonl` (`session.usage_checkpoint`, `session.compaction_*`, model change) + `session-store.db`. Read at every
  turn end (backend) and polled by the UI every 10 s for open tabs / ~60 s for all.
- **Default window table** (UI `DEFAULT_WINDOWS`, overridable per model+tier in Settings, pushed with `context_policy`):

  | model | tier | tokens | measured |
  |---|---|---|---|
  | `claude-opus-5.5` | long_context | 1,000,000 | yes |
  | `claude-opus-4.8` | long_context | 936,000 | yes |
  | `gpt-5.6-luna` | long_context | 922,000 | yes |
  | `gemini-3.8-flash` | default | 200,000 | yes |
  | `*` | default / long_context | 200,000 / 1,000,000 | estimate |

  Levels: green < 0.60 ≤ amber < 0.85 ≤ red. Unmeasured windows say "estimate" in the tooltip.
- **Prompt-cache chip:** source = newest main-agent request in `assistant_usage_events` (`agent_id IS NULL`, not
  compaction) + TTL of that model's last `session.usage_checkpoint.modelCacheState[{modelId, cacheExpiresAt,
  cacheTtlSeconds}]` (else Claude 300 s / GPT 1800 s); CLI ≥ 1.0.105 also writes per-request `session.usage_record`
  (take whichever expires later). Shows `⏱m:ss` warm, `❄cold`, `●` while a turn runs or a question waits.
- **Compact gate** (`cacheCompact` ask|auto|off, default ask; `cacheCompactK` default 200): sending to an idle session
  whose cache is cold and `tokens > K×1000` → ask/auto `/compact` first (sent with `now:true`).
- **Switch warning:** model/effort change on a warm-cache session ≈ `tokens × cache-write price` (default 0.0005
  credits/token). Prices from `assistant_usage_events.token_details_json` (nano-AIU per 1M tokens); credits =
  `total_nano_aiu / 1e9`. A "cold rewrite" = a request whose `cache_write_tokens > input_tokens / 2`.
- **Prompt split** (`systemTokens, toolDefinitionsTokens, conversationTokens, currentTokens`) exists only in
  `session.shutdown` (every Classic turn; ACP only at process exit).
- **Premium requests per session:** `session.usage_checkpoint.data.totalPremiumRequests`.
- **Credits / quota** (`quota.rs`, `auth_quota{login, refresh}`, cached 300 s per login):
  `GET https://api.github.com/copilot_internal/user` via `curl.exe -s -m 20 -H @- -H "Accept: application/json"
  -H "User-Agent: simple-harness" -w "\n%{http_code}" <url>` with `Authorization: token <tok>` written to curl's **stdin**.
  Token candidates in order: Credential Manager generic `copilot-cli/https://github.com:<login>` (blob UTF-8; UTF-16 if
  byte[1]==0), `https://github.com:<login>.copilot-cli`, env `COPILOT_GITHUB_TOKEN`, `GH_TOKEN`, `GITHUB_TOKEN`
  (identical tokens tried once; login must match `[A-Za-z0-9_-]{1,64}`). First HTTP 200 with
  `quota_snapshots.premium_interactions` wins; 401/other → next; transport failure (status 000) stops with
  `unavailable: GitHub not reachable (…)`; none → `unavailable: no Copilot CLI token in Credential Manager or the
  environment (sign in first)`. Parse → `{used (credits_used else entitlement−remaining), entitlement, remaining,
  percentRemaining, unlimited, resetDate (top-level quota_reset_date), plan (copilot_plan), source, tried}`. UI text
  `Credits: 264k / 300k`; < 10 % remaining = warning colour.

### 4.10 Hand-off (UI orchestration over the backend)

`HANDOFF_PROMPT` (sent `now:true` to the old session):
```
Simple Harness hand-off: this session's context window is nearly full, so the work will continue in a NEW session that cannot see this conversation.
Write a hand-off summary for that new session: the goal; what has been done (file paths, commits, item references, commands that matter); the current state; decisions and constraints that still apply; open questions; and the exact next steps, in order.
Do not do any further work and do not call tools. Reply with only the summary, in Markdown.
```
On success: new draft `"<title> (cont.)"` with the summary as an attached text chip, same cwd/policy/model/engine/
instructions; `move_queue{from,to}`; automations and chains re-pointed; `meta.handedTo/handedFrom` set.

---------------------------------------------------------------------------------------------------------------

## 5. Permissions engine (`shellperm.rs`, `permask.rs`)

### 5.1 Levels → CLI flags (config `policies`, defaults)

| Level | Flags |
|---|---|
| `allow-all` (default `defaultPolicy`) | `--allow-all --no-ask-user` |
| `scoped` | `--allow-tool=write --allow-tool=shell(git:*) --allow-tool=shell(python:*) --deny-tool=shell(git push) --no-ask-user` |
| `read-only` | `--deny-tool=write --deny-tool=shell --no-ask-user` |

Custom levels may be added in config. Unknown policy on the command line → read-only flags; as default for new
sessions → `allow-all`. `shell_denied` = `--deny-tool=shell` or `--deny-tool=powershell` present → the harness-ask bridge
can't run → read-only ask rule (§6.5). Measured CLI facts: `-p` **cannot ask** (unmatched commands are refused "could
not request permission from user"); `--no-ask-user` changes nothing over ACP; rules need `shell(<cmd>:*)`
(`shell(Test-*)` / `shell(Get-*)` match nothing); deny rules are case-sensitive word **prefixes** from the start of the
command (`git -C x push` slips past `shell(git push)` on the CLI); over ACP a `;` compound runs **unasked** if one
segment matches an allow rule (hence Simple Harness strips shell allow rules on ACP and decides itself).

### 5.2 Per engine

| Policy | Classic (`-p`) | ACP |
|---|---|---|
| allow-all | flags unchanged | flags unchanged (+ `--allow-tool=shell(harness-ask:*)` when bridge on); CLI never asks |
| read-only | flags unchanged | `--deny-tool=shell` → `acp_args` sets `deny_all` and keeps no allow rule, so `acp_policy` returns **no rules** (`ShellRules::is_empty()` = allow list empty) and no bridge; `decide_request(None)` → Reject → every `session/request_permission` answered `reject_once` (else any `reject*`, else `cancelled`) |
| scoped | (only on forced `-p` turns, §4.1) config flags + `--allow-tool=shell(<cmd>:*)` for the 34 `CLASSIC_READ_ONLY` names and saved prefixes (minus provider-writer and runner prefixes) + `--deny-tool=shell(<x>)` for `CLASSIC_GIT_DENY` and `CLASSIC_GIT_GLOBAL_DENY` (so even `git -C <dir> status` is refused there). Added at build time; config.json is not rewritten. | `shellperm::acp_args` removes every `--allow-tool=shell(...)` from the args and turns them into Simple Harness allow rules; `shell(x)` deny rules stay on the command line **and** become Simple Harness deny rules; `scoped_asks()` (ask + read-only list), saved prefixes, `harness-ask` rule. Each request decided part by part → allow once / ask (card) / reject. |

`acp_args(flags)`: if flags contain `--allow-all` or `--yolo` → unchanged, no rules; else split out shell allow rules,
`--deny-tool=shell|powershell` → `deny_all`; other flags kept.

### 5.3 Shell-command parser (fail-closed, PowerShell semantics)

`split_command` splits outside quotes at `;`, `\n`, `\r`, `&&`, `||`, `|`. Quoting: single quotes (escape `''`);
double quotes (escape `""` and backtick escapes `` `n `r `t `" `` `` `` `$ `' `` only; any other backtick escape or a
`$(` inside → Err). `2>&1`-style `>&<digit>` is kept; any other `&` → Err. **Err (unsplittable)** on: typographic quotes
U+2018–U+201E, NEL/U+2028/U+2029/control chars, backtick outside quotes, `(` `)` (covers `$()`, `. (...)`), `{` `}`
(script blocks), `<`, unquoted `#`, `--%` (also with en/em dash), unclosed quote, call/background `&`.
`words()` unquotes each part into `(word, was_quoted)`. `command_name` = lower-cased first word minus `.exe`; None if
quoted/empty/contains anything outside `[A-Za-z0-9-_.]` ("not a plain command"). `base_name` strips repeated run
extensions `.com .exe .bat .cmd .vbs .vbe .js .jse .wsf .wsh .msc .ps1 .py .pyw .cpl`. `expands` detects `$x`, `${`,
`$env:`, `$?`, `$$`, `$^`, `@x` outside single quotes (`$null`, `$true`, `$false` excepted). `redirects`: unquoted `>`
(except `>&N` and `> $null`) = writes a file.

Hidden-command checks (`hides_deny`, only when deny rules exist → **Denied**, not asked): `deny_tokens` lower-cases,
removes `` ` ' " + ^ ``, splits on non-`[A-Za-z0-9-_.]`, drops `.exe`, and a deny rule's words must appear in order;
`runs_hidden` tokens: `iex, invoke-expression, invoke-command, icm, start-process, saps, start-job, start-threadjob,
frombase64string, -join, invokescript, newscriptblock, scriptblock, invokecommand, [char], [scriptblock]`, any ≥2-char
prefix of `-EncodedCommand` (`-e…`), ` -f ` together with `{`; `split_free_calls` (call operator `&`, dot-source
`. $x`, `. (`, `. "`, `. '`, `. {`).

Holds (an otherwise-allowed part becomes **Ask**): PowerShell provider/expansion — expands a variable, or names a drive
in `PROVIDER_DRIVES (function, alias, env, variable)` in any spelling, or a wildcard drive; `PROVIDER_WRITERS`
(Set-Content, New-Item, Copy-Item, Remove-Item, Out-File … + aliases) naming any ≥2-letter drive or after an earlier
location change (`LOCATION_CHANGERS`: cd chdir sl set-location pushd push-location popd pop-location); location
changes to non-disk targets (drive names, `::`, popd, `cd -`/`cd +`); legacy native-argument guards for Windows
PowerShell 5.1 re-splitting (embedded `"`/`\"`/`` `" ``, a native word that is empty or ends in `\` or mixes whitespace
and `\`, `'main'-x` or unquoted `,`); the closed native-token grammar (bareword, whole quoted string,
`name=value`/`-n=v`/`--n=v`, `-m"msg"`, `format:"…"`, whole redirect token, `$null`; single-dash tokens containing `.`
or `[` are asked). `is_cmdlet` names (alias list `cd ls dir cat type sl chdir pushd popd gc gci sls gi gl`,
CLASSIC_READ_ONLY, PROVIDER_WRITERS, LOCATION_CHANGERS) are exempt from the native rules. Reason: PowerShell lets one
part define the function/alias another allowed name resolves to (`Set-Content function:Get-ChildItem …` measured).

**git (`git_read`)**: global options closed list — with value `-C --git-dir --work-tree --namespace`; no value
`--no-pager -P -p --paginate --no-replace-objects --bare --literal-pathspecs --glob-pathspecs --noglob-pathspecs
--icase-pathspecs --no-optional-locks --version -v --help -h`; anything else (incl. `-c`, `--exec-path`,
`--config-env`) asked. Subcommand must be a git builtin (`config`, `filter-branch`, aliases asked). Asked: long options
matching exec, exec-path, upload-pack, receive-pack, extcmd, tool, config, config-env, open-files-in-pager (any
abbreviation), `--template` on init/clone, run-letters (rebase `x`; difftool `x t`; mergetool `t`; grep `O`;
clone/fetch/pull/ls-remote/archive `u c`), non-builtin merge strategies/`-s`/`-X`, `submodule foreach`, `bisect run`,
`alias.` words. Message values (`-m -F --message --file` of commit/tag/merge/notes/stash) are not scanned for deny
words (`git commit -m "fix the push button"` works); ambiguous `-m` → asked.

**Runners** (`npm pnpm yarn cargo go dotnet gradle gradlew mvn mvnw make nmake cmake pip pip3 uv poetry conda mamba
pipenv hatch bundle composer`): closed per-tool command lists (Plain / Run needs the program named, e.g. `npm run
build` / Bare = install only what the project lists) and safe-option lists; anything else asked (`make`/`nmake` no
safe options; mvn `-q --quiet -B --batch-mode -o --offline`; gradle `--offline -q --quiet --info --stacktrace
--no-daemon --parallel --build-cache --continue --tests=`); `npm install -- pkg` asked.

### 5.4 Decision algorithm (`decide_request` → Allow(optionId) | Reject(why) | Ask{suggest, why})

1. No rules or empty allow list → Reject ("no Simple Harness shell rules"); `deny_all` → Reject.
2. `toolCall.kind != "execute"` (write/read/fetch/mcp…) → Ask with no prefix if the policy asks (Scoped), else Reject.
3. Commands = `rawInput.command` + deduplicated `rawInput.commands[]`; none/non-text → Reject.
4. `verdict` per command; any Denied → Reject; else first Ask kept; all Allowed → `Allow(allow_once)` (no such option →
   Reject). A non-asking policy turns Ask into Reject. With no asker attached, Ask → Reject.

`verdict(rules, cmd)`: `deny_all` → Denied; split Err → `hides_deny` ? Denied : Ask(no prefix, "Simple Harness cannot check this
command part by part…"); empty → Denied. Per part: deny rule match (`denied_by`: first rule word = command or its
base_name, remaining rule words anywhere after, case-insensitive) → Denied; expands a variable while deny rules exist →
Denied; candidate if the longest matching allow rule (`allowed_by`: first word ignoring `.exe`/case; without `:*` the
word count must match exactly; other words equal, case-sensitive) or `read_only_part`; guards/holds → Ask; `allowed_hold`
(git hold → Ask, deny words in non-message git words → Deny; `harness-ask` → allowed with no checks; python → hides_deny →
Deny, variable → Ask; others: provider/location/writer/runner holds → Ask, non-read-only allowed parts → `hides_deny` →
Deny); non-allowed parts may still be Denied by `hides_deny`. First Ask records its suggestion: plain-name part →
`suggest_prefix` (the command name of the first non-allowed part); held parts suggest nothing. Allowed only if every part
is allowed.

**Read-only parts** (no unquoted `>` redirect, and one of): the 26 named Get- cmdlets; `test-path select-string cd
set-location ls dir cat type`; `git status|log|diff|show` (unquoted, no word starting `--output`); exactly
`python -m <modname> --help`.

`CLASSIC_READ_ONLY` (34, verbatim): `Get-ChildItem, Get-Content, Get-Item, Get-ItemProperty, Get-Location, Get-Date,
Get-Process, Get-Service, Get-Command, Get-Help, Get-Member, Get-Module, Get-FileHash, Get-Acl, Get-CimInstance,
Get-ComputerInfo, Get-HotFix, Get-WinEvent, Get-PSDrive, Get-Variable, Get-Alias, Get-Culture, Get-TimeZone, Get-Volume,
Get-NetIPAddress, Get-NetAdapter, Test-Path, Select-String, cd, Set-Location, ls, dir, cat, type`. (The UI's
`GET_READ_ONLY` list in `permissions.ts` is pinned to it by a test.)
`CLASSIC_GIT_DENY`: `git -c, git config, git --exec-path, git --attr-source, git --config-env`.
`CLASSIC_GIT_GLOBAL_DENY`: `git -C, git -P, git -p, git --git-dir, git --work-tree, git --namespace, git --bare,
git --no-pager, git --paginate, git --no-replace-objects, git --no-lazy-fetch, git --no-optional-locks, git --no-advice,
git --literal-pathspecs, git --glob-pathspecs, git --noglob-pathspecs, git --icase-pathspecs, git --super-prefix,
git --list-cmds, git -`.

**Never-saveable prefixes** (`NEVER_ALWAYS`, ~160 names; matching tolerates extensions/version suffixes such as
`python3.13`, `npx.cmd`): shells/hosts (pwsh, powershell, cmd, bash, sh, wsl, ssh, env, start, runas, psexec, wmic …),
PowerShell runners and command definers (iex, Invoke-Command, Start-Process/saps, Start-Job, Invoke-Item/ii,
ForEach-Object/%, Where-Object, Invoke-WmiMethod, Enter-PSSession, Import-Alias, Update-FormatData …), interpreters/
script hosts (python, node, perl, java, wscript, cscript, mshta, rundll32, msbuild …), system/download tools (schtasks,
reg, certutil, curl, wget, iwr, irm, winget, choco, scoop …). The build MUST include at least every name listed here and SHOULD extend each class with
its common aliases and variants (≈ 160 names in total).
`parse_prefix`: 1–4 words of `[A-Za-z0-9-_.]`, first starts alphanumeric, not in NEVER_ALWAYS, no file/version dot
(other than `.exe`), runner prefixes must name their command/program; `check_prefix` additionally rejects anything a
deny rule matches ("always denied").

### 5.5 permask Broker (cards, answers, timeout, audit)

- Open request uid `"<sid>|<json-rpc id>"`; stores sid, host (weak), command, cwd, tool_call, options, opened, seen,
  unattended. An asked request gets **no reply yet**: the JSON-RPC request stays open (the CLI has no timeout; 150 s
  measured).
- Events: `permission {id (sid), requestId, toolCallId, command, cwd, at (ms), unattended, attended, timeoutSec,
  options[kinds], toolKind, title, suggest, why}`; `permission-gone {id, requestId, record}`;
  `permission-rules {rules}`. Sink notes to the transcript `{harnessAllowed: params}` / `{harnessDenied: params}`.
- `answer_permission{id, requestId, choice, alwaysPrefix?}`: `once` → `allow_once`; `session` → `allow_always` (CLI
  allows that exact text until the process ends, not persisted); `deny` → `reject_once` (else any `reject*`).
  `alwaysPrefix` (ignored on deny) is validated with `check_prefix`, saved to config `permissionRules` (dedupe
  case-insensitive) after a successful answer, and the card is answered with the chosen once/session option. An
  answer the request's options can't take leaves the card open. Errors "no longer open", "cannot be answered…".
- Reply wire format: `{"jsonrpc":"2.0","id":<id>,"result":{"outcome":{"outcome":"selected","optionId":<opt>}}}`;
  cancel → `{"jsonrpc":"2.0","id":<id>,"result":{"outcome":{"outcome":"cancelled"}}}`.
- **Timeout** (`permissionTimeoutMin`, default **2**, 1–60): the UI reports its open session tabs every 15 s
  (`perm_attend{ids}`); a non-unattended request whose tab was seen within **45 s** (`ATTEND_FRESH`) waits with no
  timeout; otherwise the clock runs from max(opened, last seen) and on expiry Simple Harness answers deny and records `timeout`.
  Broker tick 500 ms. Process exit with a request open → record `exit`; Stop → answer `cancelled`, record `cancel`.
- **Audit log** `<shHome>\permissions\<sid>.jsonl` (sid sanitised `[A-Za-z0-9-_]{≤80}`), one line per outcome:
  `{at, openedAt, id, requestId, toolCallId, command, cwd, choice: once|session|deny|timeout|exit|cancel,
  by: user|timeout|exit|cancel, waitedMs, prefix, note}`. In-memory `recent` (cap 50) holds timeout/exit records for the
  Attention Center. Transcript notes: `✓ Allowed once: <cmd>`, `✓ Allowed for this session: <cmd>`, `✕ Denied: <cmd>`,
  `✕ Denied after N min, nobody answered: <cmd>`, `✕ Not answered, the Copilot process ended: <cmd>`,
  `✕ Not answered, the turn was stopped: <cmd>`.
- Saved rules persist by read-modify-write of config.json (`config.perm.tmp` + rename). Invalid saved entries are
  dropped at load with a note `permissionRules: dropped … from config.json: <why>` in `turns\harness-notes.log`.
- The CLI's own record (`permission.completed.result.kind`: `approved`, `approved-for-session`,
  `denied-interactively-by-user`, `denied-no-approval-rule-and-could-not-request-from-user`) cannot distinguish the app's
  timeout from a user Deny — only the app's audit can.
- A denied tool call ends the ACP turn at once with an empty reply (hence the ACP engine-rule paragraph, §6.8).

---------------------------------------------------------------------------------------------------------------

## 6. The `harness-ask` protocol and injected instructions

### 6.1 Why files

Measured: in `-p` the CLI offers **no `ask_user` tool**; over `--acp` there is none either (only
`session/request_permission`); client-supplied MCP servers are **filtered** by the enterprise MCP registry policy (stdio
rejected over ACP, http/sse filtered by registry). The only reliable channel is a **helper run through the agent's
shell tool** that blocks on a file. Files (not sockets) also let a pending question survive a Simple Harness restart.

### 6.2 Exchange folder `SH_ASK_DIR = <ws>\.simple-harness\asks\`

| File | Writer | Content |
|---|---|---|
| `<rid>.req.json` | harness-ask (atomic tmp + rename) | `{rid (12 hex), sid, question, choices[], from, pid, created (ms), timeout (s), recommend?, parkedUntil?, slices?}` |
| `<rid>.ans.json` | Simple Harness `answer_ask` / `skip_ask` | `{answer, at}` or `{answer:"", skip:true, reason, at}` |
| `<sid>.inbox.json` + `<sid>.inbox.lock` | Simple Harness `inbox_post` (append/update/withdraw); `harness-ask --inbox` consumes | `{"messages":[{id, text, created}]}`; lock = create-new file, stale after 5 s, give up after 3 s |
| `<relay>.relay.json` | `harness-ask --relay` | `{relay, sid, statusFile, name, created}` (deleted only by `relay_dismiss`) |
| `acp-<nonce>.sid` | Simple Harness | real session id behind `SH_SESSION_ID=acp-<nonce>` |
| `closed` | Simple Harness `set_closing{asksClosed:true}` | Simple Harness closed while turns keep running → immediate NO ANSWER |

`rid` valid = 6–40 ASCII alphanumerics. `ask::watch` polls every **300 ms**, emits `ask {id: sid, ask: req}` for new
requests and `ask-gone {id, rid}` when a request disappears; `scan` deletes requests whose helper pid died unless the
request is parked and `parkedUntil` has not passed. `finish_turn` withdraws a session's open questions. Deleted at
start: the `closed` marker.

### 6.3 CLI (`src\bin\harness-ask.rs`)

```
harness-ask "question" [choice ...] [--recommend N] [--from NAME] [--timeout SECONDS]
harness-ask --file QUESTION.md [choice ...] [--recommend N] [--from NAME] [--timeout SECONDS]
harness-ask --wait QUESTION-ID
harness-ask --relay SESSION-ID [--status-file PATH] [--name LABEL]
harness-ask --relay-status SESSION-ID [--wait SECONDS]
harness-ask --inbox
```
- Env read: `SH_ASK_DIR`, `SH_SESSION_ID` (maps `acp-<nonce>` via the `.sid` file), `SH_ASK_MODE`
  (`off` → `NO ANSWER: questions are switched off in Simple Harness (Settings > Engine)…`; `unattended` → `NO ANSWER: this turn
  runs unattended…` at once), `SH_ASK_TIMEOUT` (default 1800 s, min 5), `COPILOT_HOME`; test hooks `SH_ASK_SLICE`,
  `SH_E2E_ASK_SLICE`, `SH_ASK_SLICE_STOP`.
- Choices: a choice ending in `(recommended)` (case-insensitive; trailing `- — : ,` stripped) is the recommendation if
  `--recommend` is absent; out-of-range `--recommend` ignored. `--file`: ≤ 64 KB, UTF-8 (BOM dropped) or UTF-16 LE/BE
  with BOM, no NULs, non-empty; then every positional argument is a choice.
- **Timing:** poll every 300 ms. One call waits at most **SLICE = 255 s** (under the agent's 270 s shell wait, so the
  model's 5-min prompt cache stays warm); then the request is **parked** (`parkedUntil = now + 10 min`, `slices++`) and
  it prints:
  `STILL WAITING: no answer yet to question <rid> (<n> min so far); it stays open in Simple Harness. Keep waiting: run `harness-ask --wait <rid>` now…`
  `--wait <rid>` takes the request over (pid updated, park cleared) — Simple Harness keeps **one card** throughout. After
  **SLICE_STOP = 90 min** of total waiting a call waits for the rest of the timeout in one go.
- **Outputs (stdout):** `USER ANSWER: <answer>`; `NO ANSWER: <why>. Proceed on a stated assumption and say so in your
  final answer.` (why = skip reason, withdrawn, Simple Harness was closed, `no reply within N minute(s)`, questions off,
  unattended); `INBOX: empty` or one `INBOX: <message>` per message (newlines folded to ` | `); `RELAY REGISTERED: Simple Harness
  shows relay … Keep checking it: `harness-ask --relay-status <id> --wait 240` (initial_wait 270), with `harness-ask --inbox`
  between checks` / `RELAY NOT REGISTERED: …`.
- **Exit codes:** 0 normal (including NO ANSWER); 1 ask folder not writable / error; 2 usage error or not inside a Simple Harness
  turn (`SH_ASK_DIR`/`SH_SESSION_ID` missing).
- The UI detects a harness-ask call in a shell tool by parsing the powershell `command` with **PowerShell quoting rules**
  (backslash is not an escape) — `commandStarts` in `model.ts`; a shell result without `USER ANSWER:`/`NO ANSWER:` means
  harness-ask did not ask.

### 6.4 Answer path (UI ↔ backend)

`ask` event → card (multiple asks per session sorted by `created`; the composer answers the target/oldest one) →
`answer_ask{rid, answer}` writes `ans.json` → helper prints `USER ANSWER:` in the same turn. `skip_ask{rid, reason}` →
`NO ANSWER: <reason>`. On close with "let them finish", every pending ask is skipped with "Simple Harness was closed, so nobody can
answer; the turn keeps running"; Restart keeps them (answered after the restart). UI ask timeout setting `askTimeoutMin`
(default 30, 1–1440) → `askTimeout` seconds on every `send_prompt`. Guard: Alt+R / typed number never answers a
destructive choice (delete/send/remove/force/overwrite as whole words) — click only.

### 6.5 Read-only fallback (` ```harness-question ` block)

When the shell is denied (read-only policy) the helper cannot run; the turn gets `RULE_READONLY` and ends with:
````
```harness-question
<the question>
- <choice 1>
- <choice 2>
```
````
The UI parses the last assistant message (also a bare `harness-question` line without fence — a model once omitted it),
shows a card when nothing runs and no real asks are pending, and sends the answer as the next prompt (`now:true`).
A trailing ` (recommended)` marks the recommendation.

### 6.6 Cooperative inbox

`inbox_post{id, mid, text, update}` (update = replace text of an existing mid), `inbox_list{id}`,
`inbox_withdraw{id, mid}` (returns whether it was already taken). `harness-ask --inbox` consumes (deletes) all messages and
prints them. Uses: held steers while sub-agents run (`mid "st…"`), `@name` relays to sub-agents (`mid "rl<rid>"`), relay
end notices (`mid "relay<hex≤24><state initial>"`). Ask mode off/unattended does not affect the inbox. The agent checks
it between `read_agent` slices (≈ every 90 s).

### 6.7 Relays (detached top-level `copilot -p` sessions an agent starts)

- Register: `harness-ask --relay <sid> [--status-file P] [--name L]` (needs a Simple Harness turn) → `<asks>\<sid>.relay.json` and
  `<shHome>\relay-lineage.json` (`{"relays":{<id>:{parent, name, registered, notified}}}`, with `.lock`).
- **State machine** (`ask.rs`, from the relay session's own `events.jsonl` + lock; no process-tree tracking):
  live lock → `running` (→ `stalled` after **10 min** without events); no events at all → `running` for **2 min** after
  registration, then `exited`; error/abort after the last `turn_end` → `exited`; `turn_end` after the last
  `user.message` and `session.shutdown` after it → `finished`; otherwise `exited` "the process ended before its turn
  finished".
- `relays_list{sid?}` → `[{relay, sid, name, state, error, startedAt, lastEventAt, registeredAt, statusFile,
  statusLine, notify}]` (`notify:true` once per change to finished/exited/stalled). Notice text posted to the parent
  (inbox, or a follow-up prompt if the parent is idle — UI setting `relayNotify` off|inbox|prompt, default prompt):
  `Relay <name> <state>: read <status file and> its final answer (session <id>), then continue.`
- `harness-ask --relay-status <sid> [--wait ≤255]` works outside a turn: reads `<COPILOT_HOME>\session-state\<sid>`, polls
  every 3 s until state ≠ running, prints `RELAY STATUS: RUNNING|STALLED|FINISHED|EXITED - <name> (<id>)[: error]`,
  `STATUS FILE: <path> (last line: …)`, `NEXT: …`; exit 0 / 1 (no such session) / 2 (bad id).
- `relay_resume{relay}` = detached hidden `copilot --resume=<id> -p continue` in the relay's cwd, env stripped of
  `SH_*`, `COPILOT_AGENT_SESSION_ID`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`, `CREATE_BREAKAWAY_FROM_JOB`, log
  `<shHome>\turns\relay-<id>-<ms>.out.log`. `relay_dismiss` deletes the registration (lineage kept).

### 6.8 Instruction files Simple Harness writes and `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`

Mechanism (measured): every `*.instructions.md` file in a folder listed in `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`
(comma-separated) is applied by the CLI (both `-p` and `--acp`); **`AGENTS.md` in such a folder is not**. All files use
front-matter `---\napplyTo: '**'\n---` and live under `<shHome>\instructions\`. Built-in rule files start with
`<!-- Written by Simple Harness (built-in engine rule). Switch off in Settings > Engine. -->` and are **rewritten only when
their text changes** (stable prompt prefix → prompt-cache hits).

| Dir \ file | Content | When |
|---|---|---|
| `_engine\harness-engine.instructions.md` | `ENGINE_RULE` + `\n` + `ENGINE_RULE_WAITS` + `subagent_rule(defaults)` | Classic turns with `engine:true` (Settings ▸ Engine ▸ engine rule toggle, default on) |
| `_engine-acp\harness-engine-acp.instructions.md` | `ENGINE_RULE_ACP` + `\n` + `ENGINE_RULE_WAITS` + `subagent_rule` | ACP processes (with engine on) |
| `_engine-ask\harness-ask.instructions.md` | `RULE_BRIDGE` | ask=on, shell allowed |
| `_engine-ask-ro\harness-ask-readonly.instructions.md` | `RULE_READONLY` | ask=on, shell denied |
| `_engine-ask-unattended\harness-ask-unattended.instructions.md` | `RULE_UNATTENDED` | ask=unattended |
| `<sid>\harness.instructions.md` | per-session standing instructions | sessions with standing text |
| `acp-<nonce>\harness.instructions.md` | standing text copy for a warm ACP host | per process |

`engine_rule` returns the composed texts for display. **Relays (`relay_resume`), the model probe / Doctor handshake
(`acp::Host::spawn_with(strip=true)`), the Copilot sign-in job, connector `cli` children and the "Find it for me"
helper** get `SH_*` (except the `SH_*` variables the connector runtime sets for a `cli` child, 04 §3.1/§6),
`COPILOT_AGENT_SESSION_ID` and `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` **removed**.
**Terminals are different** (`pty.rs STRIP_ENV`): only `SH_ASK_DIR, SH_ASK_MODE, SH_ASK_TIMEOUT,
SH_SESSION_ID, SH_ACP_OWNER, COPILOT_AGENT_SESSION_ID` are removed (other `SH_*` and an inherited
`COPILOT_CUSTOM_INSTRUCTIONS_DIRS` pass through); a `resume` terminal and "Open in terminal" set
`COPILOT_CUSTOM_INSTRUCTIONS_DIRS` = inherited value + the session's standing dir.

**`ENGINE_RULE` (verbatim, Classic):**
```
# Simple Harness engine rules (non-interactive session)

You are running inside Simple Harness through `copilot -p`, i.e. NON-INTERACTIVELY. When you end your turn the CLI keeps running only while background agents work, and it EXITS about 10 minutes after you go idle, CANCELLING any background agent that is still running (its work is lost and it cannot be read later).

- Never end your turn while a background agent you launched is still running. Wait for it with `read_agent` in slices: `wait: true` with `timeout: 90`, NEVER more (`read_agent` returns at once when the agent completes; while you wait, the user's messages sit unread in the harness inbox), and repeat until it has completed, checking the harness inbox between waits (below), then review its result and finish. A `read_agent` that times out only means the agent is still running: check the inbox and call `read_agent` again; never end your turn to wait for it.
- Delegating hands control straight back to you: launch sub-agents with `mode: "background"`, never `"sync"`, and carry on at once with whatever else there is to do, above all the user's open items (the next question of a questionnaire, the next item of a list). Look in on them with `read_agent` between your other steps.
- Before you WAIT on a running sub-agent (`read_agent` with `wait: true`), ALWAYS first ask the user with `harness-ask` what else to do while it works, for example `harness-ask "<name> is working on <task>. Anything else meanwhile?" "Nothing, wait for it"`, and do what they ask (then ask again). Only wait when they answer "Nothing, wait for it", when harness-ask prints NO ANSWER, or when you cannot run harness-ask in this turn.
- The harness inbox: between those `read_agent` waits, run `harness-ask --inbox` with the powershell tool. It returns at once and prints `INBOX: empty` or one `INBOX: <message>` line per message the user sent you while you work. Treat a message as a correction from the user and act on it before you go on. A message starting with `@<name>` is for that sub-agent: pass the rest to it with `write_agent` (the agent whose name or id matches), wait for its reply the same way, and report that reply to the user. A request to stop is cooperative: ask the sub-agent to stop and report what it has, then wrap up. Never cancel a sub-agent to deliver a message.
- If a previous turn's background agent was cancelled at the cutoff, relaunch it (with the same task plus what it had already done) and wait for it as above.

When you refer to a specific work item whose type and id you know (an email, a conversation, a list row from one of the user's work types), cite it as a Markdown link `[<title>](item:<type>/<id>)` so Simple Harness can open it. The same goes for every item you create or save through a work type's tools: cite it in your answer and in any question about it, so the user can open it in one click.
```

The "Tools: … Python-first rule …" paragraph is **not** part of the hard-coded rule. It is offered as an
optional snippet: the global standing-instructions editor (empty by default) has an "Insert recommended rules" action
that inserts this text, which the user may keep, edit or delete:
```
Tools: the powershell tool is only the shell. Parsing, file operations and system queries follow the user's Python-first rule (`python -c` or a temporary `.py` script), not PowerShell cmdlets; search and read files with the grep / glob / view tools, not `Select-String` / `Get-Content`.
```

`item:` links: the UI renders `item:<typeId>/<itemId>` (percent-decoded; `itemId` may contain `/`) as a link; clicking
resolves it through that work type's `get` verb (`work_get_item`) and opens the item in its kind renderer (04 §7). An
unknown type or a failed `get` shows "This item is not available" with the raw reference.

**`ENGINE_RULE_ACP`** = the same text with these differences: heading `# Simple Harness engine rules (ACP session)`; first paragraph
`You are running inside Simple Harness on a warm `copilot --acp` process. Simple Harness ends that process between turns when the user closes
the session's tab, changes its permission policy, or a scheduled turn runs on it, and any background agent still running
then is CANCELLED (its work is lost and it cannot be read later).`; the first bullet ends `…never end your turn to wait
for it (the user's next message would then CANCEL it).`; the "cancelled at the cutoff" bullet is replaced by:
`- A tool call can be DENIED by the session's permission policy (nobody is asked); the CLI then ends your turn at once.
On your next turn don't retry that call: say which tool or command you needed and why, and that the user can allow it by
changing the session's policy.`

**`ENGINE_RULE_WAITS` (verbatim, appended to both):**
```
Waiting, lean context, sub-agents and relays:
- Every single wait is at most 270 seconds: the powershell tool's `initial_wait`, `read_powershell`'s `delay` and `read_agent`'s `timeout`. The model's prompt cache expires after 5 minutes without a request, and the next request then re-sends the whole conversation at full price. Re-check in slices instead; only after about 90 minutes of continuous waiting is one long wait fine.
- Keep the context lean: `view` a line range when a file is over ~300 lines; filter shell output instead of printing all of it; output you expect to be over ~10,000 characters goes to a file, then bring back only the part you need.
- Explorations and research go to a sub-agent (`explore` for code and files, `research` for the web, GitHub and documentation) on a cheaper model, which returns a short summary with paths and line references. Do it yourself only for a single known file or up to ~3 quick targeted lookups.
- When you start a detached top-level relay (a separate `copilot -p` process that outlives this turn), register it at once with `harness-ask --relay <its session id> [--status-file <path>] [--name <label>]` through the powershell tool: it returns at once and Simple Harness shows the relay (running / finished / exited / stalled) on this session's tab. Then keep checking it until it ends: run `harness-ask --relay-status <its session id> --wait 240` (powershell `initial_wait: 270`; it returns as soon as the relay finishes, exits or stalls, and prints RUNNING / STALLED / FINISHED / EXITED with its status file), and `harness-ask --inbox` between checks. When it has ended, read its report (the status file and the relay's final answer) and continue. After about 90 minutes of checking you may end your turn instead: Simple Harness tells this session when the relay finishes (an `INBOX:` line, or a new prompt).
```

**`subagent_rule(defaults)` template:**
```
- Sub-agent defaults (Settings > Engine > Defaults): when you launch a sub-agent with the `task` tool and the user's request does not name a model or effort for it, pass these as the `model` / `reasoning_effort` parameters: <parts joined by "; ">. A model or effort the user names wins.
```
Each part, for kinds `explore`, `research`, `task`, `general-purpose`, then `custom agents`:
`` `<kind>`: `model: "<m>"`, `reasoning_effort: "<e>"` `` · `` `<kind>`: `model: "<m>"` `` ·
`` `<kind>`: `reasoning_effort: "<e>"` and no `model` (your own model) `` · `` `<kind>`: neither (your own model and effort) ``.

**`RULE_BRIDGE` (verbatim):**
```
# Simple Harness: asking the user a question

When you genuinely need a decision from the user that you cannot make yourself (ambiguous scope, a choice between valid options, information only they have), ask through Simple Harness instead of guessing or ending your turn:

    harness-ask "<question>" "<choice 1>" "<choice 2>" ...

Run it with the powershell tool (`mode: "sync"`, `initial_wait: 270`). Simple Harness shows the question with the choices as buttons (the user can also type any answer), and the command prints `USER ANSWER: <answer>` when they reply. While nobody has answered, it returns after about 4 minutes with `STILL WAITING: ... question <id> ...` (so the model's prompt cache stays warm): then run `harness-ask --wait <id>` the same way at once, and repeat until it prints USER ANSWER or NO ANSWER. The question stays open in Simple Harness meanwhile: never ask it again. After about 90 minutes of waiting it stops returning early; if that call is still running when initial_wait expires, keep waiting with `read_powershell` (one long `delay` is fine then) until it completes. Never end your turn while a question is pending.

- Ask only for real decisions. Carry on by yourself with anything you can reasonably decide.
- One question per call. Choices are optional; leave them out for an open question. Keep choices short.
- Format the question for a card: the FIRST line is a one-line **bold** headline (Simple Harness shows it as the card's title), then the facts and the options as `- ` bullets, one per line (in a PowerShell double-quoted string a new line is `` `n ``). Never squeeze a list into one sentence like "(a) ... (b) ...". A question about a work item (an email, a conversation, a list row) names it by its link `[<title>](item:<type>/<id>)`, never by its title alone, e.g. `**Reply to [Weekly report](item:team-mail/m-1001)?**`; Simple Harness makes it clickable so the user can read it before answering.
- A long or Markdown-heavy question goes in a UTF-8 file instead, so nothing has to be quoted: write it with the create tool, then run `harness-ask --file <path> "<choice 1>" "<choice 2>" ...`.
- A sub-agent adds `--from "<its name>"`.
- When you have a recommendation, mark it with `--recommend N` (N = the 1-based number of that choice): Simple Harness shows it as ★ Recommended and the user can take it with one key. Mark one whenever you have a recommendation, but NEVER on a question that asks for an approval, to send something, or for a destructive or irreversible action.
- `NO ANSWER: ...` means nobody answered (timeout, the user skipped it, an unattended run, or questions switched off): proceed on a stated assumption and say so in your final answer.
- An answer is not an approval. Clicking a choice does not replace the approval gates in your instructions for sending messages or for destructive or irreversible actions.
```

**`RULE_READONLY` (verbatim):**
````
# Simple Harness: asking the user a question (read-only turn)

This turn cannot run shell commands, so you cannot ask in the middle of it. When you genuinely need a decision from the user that you cannot make yourself, finish your turn with the question in this block, as the last thing in your answer:

```harness-question
<the question>
- <choice 1>
- <choice 2>
```

Simple Harness shows it as a question card and sends the user's answer as the next prompt. Choices are optional. Ask only for real decisions; carry on by yourself with anything you can reasonably decide. When you have a recommendation, end that choice's line with ` (recommended)`, but never on a question that asks for an approval, to send something, or for a destructive or irreversible action.
````

**`RULE_UNATTENDED` (verbatim):**
```
# Simple Harness: unattended turn

This turn runs unattended (a schedule, a chain or an auto-continue): nobody is watching to answer questions. Don't ask; proceed on stated assumptions and list them in your final answer. (`harness-ask` answers `NO ANSWER` at once here.)
```

### 6.9 Standing & startup instructions (profile-driven, UI-composed)

- Config (global.json `instructions`): `global {standing, startup}` + `categories[cat] {standing, startup,
  replaceGlobal, autoSend}`. Categories: built-in **`blank`** (Blank session), **`repo`** (Git repo), **`other`**
  (My items) **plus one category per configured work type** (category id = the type's `instructionCategory`, default
  the type id; label = the type's `label`). Deleting a work type keeps its category texts until the user removes them
  (shown under "Unused categories" in Settings ▸ Instructions).
- A work type's definition MAY carry `startupPrompt` and `standingInstructions` (04 §2); they are the category's
  **defaults** — used while the user has not edited that category; once edited, the user's text wins. Built-in default
  startup for every work type without `startupPrompt`: `Look at {kind} {item}: {title} and tell me what it needs from me.`
- **Tokens** `{item} {title} {url} {kind} {type} {folder} {workspace} {date} {time} {login}` plus **`{field.<name>}`**
  for any field the work type maps (e.g. `{field.sender}`, `{field.subject}`; 04 §2 `fields`). `{item}` = the item id,
  `{kind}` = "email" / "conversation" / "item" for the email / messages / list kinds ("repo" for Git repos),
  `{type}` = the type label, `{link}` = the Markdown item link `[<title>](item:<typeId>/<itemId>)` (04 §7.8). Regex `/( ?)\{([a-zA-Z]+(?:\.[A-Za-z0-9_]+)?)\}/g`;
  unknown/empty → removed (with its one leading space) and reported as missing.
- `composeStartup` = global startup (unless `replaceGlobal`) + `\n` + category startup, tokens resolved → prefilled into
  the new session's draft (sent automatically when `autoSend`).
- `composeStanding` → the text sent as `send_prompt.standing` (written to `instructions\<sid>\harness.instructions.md`):
  `# Simple Harness instructions (all sessions)\n\n<global>` + `\n\n# Simple Harness instructions for <Category label>
  sessions\n\n` + (if both: `Where these conflict with the instructions above, THESE take precedence.\n\n`) +
  `<category>`. No work-item tracking paragraph is appended (there is no tracking store).
- New-install defaults: global standing and startup empty (the editor offers "Insert recommended rules", §6.8); `blank`,
  `repo` and `other` startup empty; work types as above. A profile may set any category text (§8.8).

---------------------------------------------------------------------------------------------------------------

## 7. Connector runtime

The connector runtime is the generic engine behind every work type. Its **contract** (definition schema, adapters, hook
kinds, verbs, payloads, errors, runtime rules, security, conformance) is specified in **04-CONNECTOR-HOOKS.md**; this
section describes how the runtime is **built** and wired into the app. Nothing here may contradict 04; where they differ,
04 wins.

### 7.1 Definition store (`connectors::defs`)

- Source of truth: `global.json workTypes[]` (§8.3), one JSON object per work type, schema **04 §2** (store rules
  04 §2.1). Built-in types Git repos (`repos`) and My items (`other`) are not stored there; they are synthesised by
  `connectors::builtin` and cannot be deleted (Git repos can be hidden).
- Load at `Core::new` and on `work_types_save/delete` and profile import; validate every definition (04 §2): unknown
  keys preserved and ignored (04 §2.1), `schemaVersion` 1 (higher → disabled with the 04 §2.1 message), `id` unique and
  `^[a-z][a-z0-9-]{1,31}$` and not reserved (04 §2.2), `kind ∈ email|messages|list`, `source ∈ cli|web` (every kind
  accepts both; web email / messaging need `web.baseUrl` and a request block per required verb with every required
  payload key mapped, 04 §3.2.8), `refreshMinutes` 0-1440, `budgetSeconds` default 90, 10-600, `notify`,
  `notifyFilter` (regex compiled like noise rules), `cacheDays` 0-365 (lists 0), `cacheMaxMB` 10-2,000. An
  invalid definition is kept (so the user can fix it) but disabled, with its validation message as the section's ⊘ text
  and its Doctor row.
- **Trust** (04 §8.4): at load and before every call the fingerprint of the execution fields is recomputed; a missing
  or mismatching `trust` makes the type **Needs review** and every call fails `not_approved`. Imported, hand-edited and
  restored-from-another-user definitions therefore start disabled until approved.
- **No secret value ever lives in a definition.** A definition declares `secrets[]` by name; values live only in
  Credential Manager (§7.6). `work_types_save` refuses a definition whose headers/args/env contain a literal that
  looks like a credential (bearer/basic values, `gh[pousr]_…`, JWT-shaped text) with "Put secrets in
  Accounts ▸ Connector secrets and reference them as {secret:<NAME>}." It also refuses `{secret:…}` in any `cli`
  template (04 §3.1.4: secrets reach a command only as `SH_SECRET_<NAME>`).
- Every change emits `work-types` to the other windows; the scheduler re-reads its table.

### 7.2 Adapters and execution

**`cli` adapter (04 §3.1).** Resolve the executable (absolute path, or a bare name searched on `PATH` + `PATHEXT` at
call time; `.cmd`/`.bat` guarded, `.ps1`/`.py`/`.lnk`/… refused, 04 §3.1.2); build argv from `cli.args`, the verb word
(`verbStyle`) and the verb's template (04 §3.1.4: one value = one argument; no shell; Windows MSVCRT quoting);
`CREATE_NO_WINDOW`, `BELOW_NORMAL_PRIORITY_CLASS`, **stdin null** (connectors never prompt), piped stdout/stderr read on
their own threads; the child is spawned suspended, assigned to a **Job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`**,
then resumed. Environment (built explicitly, 04 §3.1.3): the parent's minus the stripped set (every harness `SH_*`,
`COPILOT_AGENT_SESSION_ID`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`, `GH_TOKEN`, `GITHUB_TOKEN`, `COPILOT_GITHUB_TOKEN`,
`WEBVIEW2_*`), plus `SH_PROTOCOL=1`, `SH_TYPE_ID`, `SH_KIND`, `SH_VERB`, `SH_BUDGET_S`, `SH_DEADLINE_MS`, `SH_WORKSPACE`,
`SH_STATE_DIR`, `SH_TEMP_DIR`, `SH_LOCALE`, `SH_TZ`, `PYTHONIOENCODING=utf-8`, `PYTHONUTF8=1`, the non-secret `cli.env`
entries, and **one `SH_SECRET_<NAME>` per declared secret that is set, for this one process only** (§7.6). Output:
stdout = one JSON document (`output: strict`; `lenient` for lists, 04 §3.1.6), size caps 64 KB (`health`, `attachment`,
`photo`), 16 MB (`get`), 8 MB (others), over → `too_large` and the process ends at once; a `_log` key is split off
into the notes log (§7.7); the error envelope and exit codes map to the 04 §5.11 codes (`unavailable`, `auth`,
`not_found`, `bad_args`, `rate_limited`, `timeout`, `unsupported`, `too_large`, `protocol`, `not_installed`, `internal`,
plus backend codes `not_approved`, `disabled`, `secret_missing`). Stderr tail (≤ 400 chars, redacted) goes to the log
only.

**`web` adapter (04 §3.2).** HTTP goes through the Windows built-in `curl.exe` (Schannel TLS, Windows certificate
store, TLS ≥ 1.2, never `-k`), consistent with the no-HTTP-crate rule of §1.2: `curl.exe -s -S --tlsv1.2 -m <remaining
budget> -X <method> -H @- --max-filesize 10M -w "\n%{http_code}" <url>` with every header (after `{secret:<NAME>}`
substitution) written to curl's **stdin**, never on the command line; no `-L`: the backend follows redirects itself
(≤ 5, https → http refused, a cross-origin hop drops `Authorization` and every secret-bearing header). URL/body templates expanded per 04 §3.2.2 (percent-encoded; the origin cannot change).
Auth paths (04 §3.2.3):
- **`none` / `header`:** `{secret:<NAME>}` filled from Credential Manager in the backend just before sending; a missing
  required secret → `secret_missing` ("Sign-in needed") without a request. HTTP mapping: 401/403 → `auth`; 404/410 →
  `not_found`; 408/504 → `timeout`; 429 → `rate_limited`; other 5xx → `unavailable`; other 4xx → `bad_args`.
- **`auth:"browser"`:** the request runs inside a hidden WebView2 (≤ 2 app-wide) created on the main thread (reusing
  `webread.rs`) that shares the artifact pane's WebView2 profile and therefore its cookies and the OS SSO (§2.2 step 3).
  `json`/`csv`: navigate to the origin (or `signInUrl`), then an in-page `fetch(url, {credentials:"include"})`;
  `html-table`/`html-links`: navigate to the URL and inject `extract.js`. Sign-in detection (other origin for 40 s, or a
  visible password / user-name box for 12 s) → `auth` with `details.signin = true` so the UI offers **Sign in…** in the
  artifact pane; the read is retried after the user signs in. Clamped to 180 s.
Response parsing (`connectors::map`): `json` (rows path, JSONPath subset of 04 §3.3), `csv` (RFC 4180), `html-table`,
`html-links` (via `extract.js` in the hidden view, or a Rust HTML tokenizer for plain HTTP responses). Pagination
(04 §3.2.6) stops at `maxRows` (hard cap **500 rows**, `truncated: true`), `maxPages` (default 10, ≤ 50), the budget,
or 10 MB per page. Field mapping, `itemUrl` and `itemFolder` templates, filters and noise rules are applied after
parsing (04 §2, §4.1).
**Per-verb requests (web email / messaging, 04 §3.2.8).** The same `curl.exe` path runs one request per verb from the
verb's request block (`url` resolved against `web.baseUrl`, common headers merged with the block's, origin checked after
expansion and on every redirect hop). JSON responses are parsed with the block's `rowsPath` / `objectPath`, `docMap` and
`map` (selectors with `items` / `when`, 04 §2.6) into the canonical payloads of 04 §5, then validated exactly like a
`cli` connector's output. Binary verbs (`attachment`, `photo`) use `curl.exe … -o <SH_TEMP_DIR>\att.bin
--max-filesize <maxBytes>` (an over-size body → `too_large`, partial file deleted); `json-base64` is decoded in Rust;
under `auth:"browser"` the in-page `fetch` returns base64 over the message channel with the same caps. `{attUrl}` /
`{photoUrl}` on another origin are fetched with no headers from the definition and no cookies. Messages reads run one request per watched conversation, ≤ `messages.concurrency` in flight, starts `minIntervalMs` apart.

**Budgets (04 §6.1).** Each call gets ONE budget: the verb's `budgetSeconds`, else the definition's (default 90,
10-600; `health` min(30, budget); `photo` 20 s). The backend enforces it: `run_child` polls `try_wait` every 10 ms for
2 s then 50 ms; at the budget it terminates the Job (whole tree) → `timeout` "timed out after N s (ended by Simple
Harness)"; pipe reader threads are joined with a 3 s cap (a grandchild holding the pipe can't hang the app). HTTP
requests use the remaining budget as their timeout; hidden-webview reads are abandoned and the view destroyed at the
budget. The UI's own guard is the same value **+ 5 s transport grace**, so the backend's message always arrives first.
Queue wait for a free connector slot does not count. Messages reads follow 04 §4.2 (batch or per-conversation mode,
`messages.concurrency` ≤ 6), returning partial results.

### 7.3 Scheduler, single-flight, cache

- **Scheduler** (`connectors::sched`, 04 §6.3): one thread, 1 s tick. A type with `refreshMinutes > 0` (or the
  per-window interval chosen in the header's right-click menu, stored in `workspace.json intervals`) is read in the
  background when due; `refreshWhileClosed: false` types wait while their section is closed; **all connector timers
  pause while the window is minimised** (overdue sections read once on restore, staggered 2 s), **except types that can
  notify** (`notify` not `off` and `notify.workItems` on), which keep their interval while minimised and while their
  section is closed (04 §6.3). Result → cache →
  `work-updated`. `refreshMinutes: 0` creates **no timer** (read on first open, ⟳, ⚙ Refresh or F5 only); My items
  never has a timer. Backoff after an error (04 §6.4): 1 → 2 → 5 → 15 min (each `max(step, retryAfterSeconds)`; codes
  with `retryable: false` never retry automatically), reset by a success or a manual ⟳. Watched messages conversations
  are read at the type's interval; a conversation that fails **3 times in a row** is flagged "unreadable" and the UI
  offers **Stop watching**.
- **Single-flight** (`connectors::flight`, 04 §6.2): identical in-flight reads join the leader (`(result, joined)`);
  leader panic → "the read failed (internal error)". Concurrency (04 §6.7): 4 connector processes app-wide
  (`config.json connectorConcurrency`, 1-8; FIFO queue, ≤ 30 s wait), per type one `list`/`messages` read at a time
  plus up to 2 `get`/`attachment`/`photo` calls, 2 hidden WebView2 reads app-wide, web requests of one type sequential
  `minIntervalMs` apart.
- **Memory cache** (`connectors::cache`, 04 §6.8.1): per type and call key, TTL `cacheSeconds` (default 60;
  `get` 120 s, `directory` 10 min, `conversations` 24 h, `health` none); ⟳, ⚙ Refresh, F5, Retry and settings changes
  bypass and replace it; editing a definition clears that type's caches.
- **Work cache on disk** (`connectors::workcache`, 04 §6.8.2): email `get` results, the last email `list`, opened /
  saved attachment bytes and each watched conversation's held messages, one DPAPI blob per entry under
  `<shHome>\cache\work\<typeId>\` (§8.1). Encrypt / decrypt with `CryptProtectData` / `CryptUnprotectData`
  (windows-sys `Win32_Security_Cryptography`, CurrentUser scope, `CRYPTPROTECT_UI_FORBIDDEN`, entropy "SimpleHarness
  work cache v1"); file names = first 32 hex of SHA-256 (CNG) of `<typeId>/<itemId>`; `index.json` with hashed names,
  sizes and times only. Writes atomic on a worker thread; `cacheDays` / `cacheMaxMB` eviction at start, after each write
  and hourly; a blob that fails to decrypt is deleted. Avatars stay in `<shHome>\connectors\<typeId>\avatars\`
  (04 §5.7). List kinds and every other connector result stay in memory; besides the work cache, item content reaches
  disk only as the `item.json` snapshot on ▶ (§8.1).
- **New items** (`connectors::fresh`, 04 §6.14): after each successful read, compares the item / message keys with the
  type's known set (baseline after start, add, enable, approve or save; first read of a newly watched conversation),
  applies `notify`, triage / noise (from `triage.rs`) and `notifyFilter`, keeps the unseen set per type (cleared by
  `work_new_seen`) and emits `work-new`. The UI decides on the toast (master switch, window not in front, 5 min quiet
  window per type with coalescing) and calls `notify` with `tag = work:<typeId>` (§10.3).

### 7.4 Rust ports of the former Python helpers

| Function | Module | Behaviour |
|---|---|---|
| Context gauge | `sessiondb::latest(ids)` / `detail(id)` | `{tokens, model, tier, limit?, cache?, split?}` per session from `events.jsonl` (last 192 KB; head 16 KB for tier: `session.usage_checkpoint`, `session.compaction_*`, model change) + `session-store.db` `assistant_usage_events`. |
| Conversation search | `sessiondb::search` / `locate` | `session-store.db` FTS5 (`snippet(…,18)`, `bm25`, ≤ 600 rows; limit 1–500 default 200; filters folder/since/until/who; user text quoted as FTS5 phrases) + `events.jsonl` byte offsets for "locate". |
| Probe purge | `sessiondb::purge_probe(id, cwd)` | `BEGIN IMMEDIATE`, busy timeout 0.5 s; refuses unless the session cwd is the probe dir; deletes rows in `search_index, turns, checkpoints, session_files, session_refs, forge_trajectory_events, assistant_usage_events, sessions` (tables that do not exist are skipped) → ok / refused / locked. |
| Views | `views.rs` | `skills` (skills dir: name, description, version from `SKILL.md` front-matter), `agents` (`<copilotHome>\agents\*.md`, repo `.github\agents`), `auth` (copilot `config.json` logged-in users; never tokens), `about`. |

### 7.5 Built-in work types (`connectors::builtin`)

| Type | Commands | Data source | Cache / limits |
|---|---|---|---|
| `repos` (Git repos) | `repos` / `repo_status` | walk `repoRoots` depth 2 for `.git`; `git status --porcelain -b`, `git log -8`, `git remote -v` | 600 s; UI poll 30 min |
| `other` (My items) | `myitems_probe` / `myitems_read` | pinned single items + custom connectors: web page (via `webread`, hidden WebView2 + `extract.js`; equivalent to a `web` source with `html-table`/links, 04 §4.3), folder, file, pasted text | files ≤ 5 MB (`.md .markdown .txt .csv .tsv .html .htm .log .list`), 1000 rows, 300-char cells; **no timer** |

The former "skill list" My items kind is created as a regular **`cli` work type** (04 §4.4); "Find it for me"
(`work_find_it`, `connectors::findit`) runs one read-only `copilot -p` turn (180 s, env stripped as §6.8, cwd = the
chosen folder or skill dir) that proposes `{command, args[], rowsPath, columns[]}` and then previews it with
`work_types_test`.

### 7.6 Secrets injection (`connectors::secrets`, `secrets.rs`)

- Target name `SimpleHarness:<typeId>:<name>` (generic credential, `CRED_PERSIST_LOCAL_MACHINE`, user name
  `SimpleHarness`, blob UTF-16LE as written by `CredWriteW`, ≤ 2,560 bytes; 04 §2.8, §8.2). Read with **`CredReadW`
  only** (never by parsing `cmdkey` output).
- Injected at call time only: `cli` → the env var **`SH_SECRET_<NAME>`** of that one child (each child's environment is
  built explicitly, so no other process inherits it); `web` → substituted for `{secret:<NAME>}` in headers / body / URL
  in the backend just before sending (a secret in a URL is allowed but warned in the editor: "Secrets in a URL can end
  up in server logs. Prefer a header."; URL query strings are always logged as `?…`). **Never in argv**: `{secret:…}` is
  refused in `cli` templates.
- Values are held in memory only for the duration of one call and zeroed after. They are never returned over IPC, never
  emitted, never logged, never written to caches, profiles or backups. A secret value (or its base64 / URL-encoded
  form) that appears in a connector's stdout is replaced with `***` before parsing (notice "The connector printed a
  secret; it was hidden."). The UI only sees `present` and the fingerprint `len=N sha256:xxxxxxxx` (first 4 bytes of
  SHA-256, 8 lower-case hex).

### 7.7 Logging and redaction (`connectors::log`)

- `<shHome>\logs\providers-YYYYMMDD.jsonl` (UTC date), one line per call `{t, typeId, verb, src, ms, outcome:
  ok|partial|error|timeout, code?, error? (redacted), exit?, rows?, pages?, bytes?, http?, stderrTail?, convs?, queueMs?,
  joined, cached}` (04 §6.9; ids/counts/timings only, never content; commands logged as the definition's template, URLs
  as origin + path template); child `_log` notes → `providers-notes.jsonl`; pruned after **14 days** by file-name date.
  Per-call temp folders `<shHome>\connectors\<typeId>\tmp\<call-id>` (`SH_TEMP_DIR`) are deleted after each call;
  orphans older than 15 min are removed at start (04 §6.12).
- `redact` (applied to every error, stderr tail, URL and note): URL query strings → `?…`; `sig|signature|code|token|
  access_token|apikey|api_key|key|password|pwd|secret=` values → `***`; `bearer|basic <8+ chars>` → `***`;
  `gh[pousr]_…` tokens and `eyJ….….` JWTs → `***`; **every current secret value of the type** → `***`; cut to 400 chars.

### 7.8 Health

`health` verb (04 §5) → `{state: ok|warn|error, message?}`; types without a `health` verb report the state of their last
`list`/`conversations` call (`unknown` before the first). Shown as the section's ⊘ state, as one Doctor row per work
type (§9.6) and as Accounts ▸ Connector secrets ▸ **Test**. `work-health` is emitted on every state change.

---------------------------------------------------------------------------------------------------------------

## 8. Persistence & configuration

### 8.1 `<shHome>` = `%SH_HOME%` else `~\.simple-harness`

| Path | Purpose / writer |
|---|---|
| `config.json` | Engine config (§8.2). Defaults overlaid on load; missing keys written back. Writes are atomic (tmp + rename) and never overwrite unreadable JSON. |
| `global.json` | Cross-workspace UI state **and the work-type definitions** `workTypes[]` (§8.3). |
| `workspaces.json` | MRU project folders `{last, recent:[{path,name,at}]}` (cap 15, case-insensitive dedupe). |
| `models.json` | Discovered model list `{models, efforts, at, source}`; `model-probe\` (probe cwd), `model-probe\pending.json` (probe sessions still to purge). |
| `accounts-status.json` | Accounts cache `{at (epoch s), copilot:{login, signedIn}, secrets:[{typeId,name,present}]}` — no fingerprints, no secrets. |
| `triage-ledger.json` | **Triage ledger** for every work type (04 §7.5): `{version:1, items:{"<typeId>/<itemId>":{label, ref, at}}, noise:{"<typeId>/<itemId>": true|false}}`. Written atomically; entries for items not seen in any read for 90 days are pruned at start; entries of a removed work type are kept 30 days (04 §6.11). Seen watermarks, watch lists and failure counts live in `global.json` (§8.3). |
| `cache\work\<typeId>\` | **Work cache** of email and messaging types (04 §6.8.2): `<sha256(typeId/itemId)[0..32]>.json.enc` per message / conversation, `list.json.enc`, `<h>-<sha256(attId)[0..16]>.bin.enc` attachment bytes, `index.json` (hashed names, sizes, times; no content). Every `.enc` file is a DPAPI blob (CurrentUser). Capped per type by `cacheDays` (30) and `cacheMaxMB` (200); cleared by `work_cache_clear`, on type removal and on an execution-field change. Excluded from backups unless **Include work caches** is ticked (§9.9). |
| `connectors\<typeId>\` | Per-type connector folder (04 §3.1.3, §6.10): `state\` (`SH_STATE_DIR`, the connector's own cache), `tmp\<call-id>\` (`SH_TEMP_DIR`, deleted after each call), `avatars\` (avatar cache, 7 d). Removed with the type. Excluded from backups. |
| `turns\` | `<sid>-<ms>.out.jsonl` / `.err.log` (Classic), `acp-<nonce>.err.log`, `acp-doctor.err.log`, `relay-<id>-<ms>.out.log`, `harness-notes.log` (notes, permask drops, UI `log_note`). Pruned > 3 days. |
| `logs\providers-YYYYMMDD.jsonl`, `logs\providers-notes.jsonl` | Connector call log / child `_log` notes (14 days, §7.7, 04 §6.9). |
| `permissions\<sid>.jsonl` | Permission audit (§5.5). |
| `attachments\` | Pasted/attached files `<ms>-<safe name>`, saved work-item attachments. |
| `shell\<key>.json` | `!` PowerShell block history per session / draft key (`shell_key_ok`: 6–64 chars `[A-Za-z0-9-]`). |
| `acp\<app pid>.json` | Warm ACP host registry `[{pid,sid}]`. |
| `instructions\…` | Rule & standing files (§6.8). |
| `relay-lineage.json` (+ `.lock`) | Relay parents/names/notices. |
| `notify-icon.png` | Toast icon (written by notify.rs). |
| `download.json` | `{"lastDir": …}` last download folder. |
| `updates\SimpleHarness-v<ver>-win-x64.zip`, `updates\v<ver>\`, `updates\install-result-v<ver>.json`, `update-done.json` | Update (§9.7). |
| `setup-banner.json` `{"notNow":[versions]}` | Setup banner. |
| `skill-stage-<secs>-<8hex>\` | Skill install staging (§9.10). |
| `EBWebView\` | WebView2 user data (excluded from backups). |

Per project folder `<ws>\.simple-harness\`: `workspace.json` (§8.4), `instance.json` `{pid, hwnd, at}` (one window per
folder), `asks\` (§6.2). Work-item folders `<ws>\<typeId>-<slug>` (default `itemFolder` template
`{type}-{slug}`, 04 §2.10) with a hidden marker file `.simple-harness-item` (`{"typeId","itemId","title","createdAt"}`)
(`ensure_item_folder`, 04 §7.6: lower-case ASCII alnum, runs of others → `-`, ≤ 40 per segment; reuses an existing
marker-matched folder; `-2`, `-3` on clash). On ▶ the item snapshot **`item.json`** is written into the folder when the
definition's `writeItemSnapshot` is true (default; overwritten at each ▶, not on ＋). Git repos use the repo folder
itself.

Read from `<copilotHome>`: `session-state\<id>\…`, `session-store.db`, `skills\`, `agents\`, `config.json` (login only,
JSONC), `copilot-instructions.md` and `instructions\*.instructions.md` (Doctor duplicate check), `skills-backup\`.

### 8.2 `config.json` keys and defaults (`default_config`)

| Key | Default | Notes |
|---|---|---|
| `copilotPath` | `"copilot"` | non-default = used as-is (source "config") |
| `pythonExe` | `""` | optional; empty = auto-resolve on demand (§9.6). Only used by Doctor's optional Python row; a `cli` work type names its own executable. |
| `skillsDir` | `<copilotHome>\skills` | |
| `defaultCwd` | `~` | |
| `connectorConcurrency` | `4` | connector processes running at once app-wide (1-8, 04 §6.7) |
| `maxConcurrent` | `4` | sessions running at once |
| `sessionListLimit` | `150` | |
| `repoRoots` | `[~]` | Git repos built-in work type |
| `policies` | `{"allow-all":["--allow-all","--no-ask-user"], "scoped":["--allow-tool=write","--allow-tool=shell(git:*)","--allow-tool=shell(python:*)","--deny-tool=shell(git push)","--no-ask-user"], "read-only":["--deny-tool=write","--deny-tool=shell","--no-ask-user"]}` | arrays of CLI args; extra keys = custom levels |
| `defaultPolicy` | `"allow-all"` | must be a `policies` key |
| `models` | `["", "auto"]` | last-resort list only (discovery fills the real list) |
| `modelDiscovery` | `true` | |
| `defaultWorkspaceRoot` | `~\SimpleHarness-home\Default` | |
| `updateUrl` | `""` | empty = update checks off. A GitHub-releases-compatible endpoint (§9.7). |
| `sessionHideClients` | `["harness-probe","probe"]` | |
| `sessionHideNames` | `["(?i)reply with (exactly|just)", "(?i)e2e test", "(?i)\\bprobe\\b"]` | regexes |
| `sessionHideCwds` | `["(?i)harness-scratch", "(?i)harness-[a-z-]*probe", "(?i)\\\\\\.simple-harness\\\\"]` | regexes |
| `permissionRules` | absent → `[]` | saved always-allow prefixes (runtime-added) |
| `permissionTimeoutMin` | absent → `2` (1–60) | runtime-added |
| `defaults` | absent → built-ins | engine/sub-agent defaults (§4.8) |

Not persisted in config (pushed by the UI at each start, held in memory): context `windows` + `red`, ACP cap.
`set_config` accepts only `repoRoots, updateUrl, pythonExe, defaultPolicy` (`{saved, restart:true}`); `setup
default_policy` and the permask broker write their own keys. Work-type definitions are **not** in config.json (they
travel with profiles and backups in global.json).

### 8.3 `global.json` (UI global state; written by `save_global`, 600 ms debounced)

Keys: `meta` (per session `{hosted, policy, model, cwd, name, item ({typeId,itemId,title,url}), instr{cat,tokens,
skipStanding,skipStartup}, autoCont, effort, engine ("acp"|"p", frozen at first turn), steers, agent, recovered[],
handoff, handedTo, handedFrom, termCwd, termOpen, boundConv ({typeId,convId}), sentAt}`), `contexts`, `autoRead`,
`theme` (`light|classic|dark|hc`), `viewDefaults`, `ribbonCollapsed`, `zoom` (default 1.0), `density`, `animations`,
`ribbonMode`, `instructions` (§6.9), `folderPresets`, `presetsSeeded`, `newSessionFolder`, `doctorAuto`,
`lastUpdateCheck`, `engineRule` (bool), `recoverNetErrors`, `askEnabled`, `askTimeoutMin` (30), `acpDefault`, `acpCap`
(8), `askNumbering` (`1.|1)|a.|a)|none`), `historyLoad` (`6|25|all`), `cacheCompact` (ask), `cacheCompactK` (200),
`hintsOn`, `hintsSeen`, `hintSessions`, **`workTypes`** (array of work-type definitions, 04 §2, saved order = section
order; never secrets), `workTypeState` (per type `{pageSize (5|10|15|20|30|50)}`, the section's ⚙ Rows shown choice), `workWatch`
(`{typeId: {convId: {fav, title, type, at}}}`), `workSeen` (`{typeId: {convId: {t, id}}}`), `workFails`
(`{typeId: {convId: n}}`) (04 §6.10),
`myItems` (pinned items + My items custom connectors), `ctxEdits` (window overrides), `filterDefaults`,
`pinnedSessions`, `composerH`, `termChatLines`, `relayNotify` (`off|inbox|prompt`), `notify {question, failed,
finished, workItems (true), workFlash (false)}` (new-work-item toasts and their taskbar flash, 04 §7.7), `startHereHidden`, `startHereSeen`, `uiMode` (`simple|power`), `uiModeWizard`, `profileExtras` (triage
labels, report URL, profile name), `whatsNewSeen`. Rule: new install → `uiMode` Simple; `uiModeWizard` wins once.
Triage state and noise overrides live in `triage-ledger.json` (§8.1), not here. Filter chips clicked in a section
last for the run only (defaults in `filterDefaults`).

### 8.4 `<ws>\.simple-harness\workspace.json`

Keys: `tabs`, `active`, `schedules[]` (`{id, sessionId, prompt, everyMin, maxRuns, runs, until, enabled, nextAt, note,
ctxPaused, rec{minutes|hours|daily|weekdays|cron…}, name, newIn, history[RunEntry{at,result:running|ok|failed|denied|
skipped|unknown, why, sid, eid, end, missed, manual}], catchUp, runNow}`), `chains[]` (`{id, fromId, toId, template,
enabled, once}`), `drafts` (keyed `new-<id>`), `widths {left:300, right:480}`, `collapsed`, `leftRail`,
`rightCollapsed`, `maxPrev`, `tabView`, `repoHidden`, `bells`, `leftMode`, `terminals`, `intervals` (`{typeId:
minutes}`: per-window overrides chosen in a section header's interval menu; absent = the definition's
`refreshMinutes`, 04 §6.3), plus `newSessionCwd` (read by `get_config`). Restore rules:
only session tabs; drafts only if edited; right pane starts collapsed; missed automation runs run once.

### 8.5 Environment variables

| Variable | Direction | Meaning |
|---|---|---|
| `SH_HOME` | read | isolated state folder (tests, sandboxes) |
| `COPILOT_HOME` | read | Copilot CLI home (default `~\.copilot`) |
| `SH_WAIT_PID` | set by restart / read | successor waits ≤ 20 s for this pid before the single-instance check |
| `SH_HINTS=0` | read | suppress startup hint cards |
| `WEBVIEW2_USER_DATA_FOLDER` | read | WebView2 profile (tests pair it with `SH_HOME`) |
| `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` | appended | `--enable-features=msSingleSignOnOSForPrimaryAccountIsShared` |
| `SH_DOWNLOADS_DIR`, `SH_NOTIFY_LOG`, `SH_INSTALL_SANDBOX`, `SH_SETUP_NO_UI`, `SH_SETUP_NO_BROWSER`, `SH_SETUP_CHILD_WV2[_ARGS]`, `SH_SETUP_OWN_WV2`, `SH_SETUP_TEST_NO_WEBVIEW2`, `SH_ASK_SLICE*`, `SH_E2E_*`, `SH_LIVE_*` | read | test seams |
| `SH_SESSION_ID, SH_ASK_DIR, SH_ASK_MODE, SH_ASK_TIMEOUT, SH_ACP_OWNER, COPILOT_CUSTOM_INSTRUCTIONS_DIRS, PATH` | set for turns | §4.2/§4.4 |
| `SH_PROTOCOL, SH_TYPE_ID, SH_KIND, SH_VERB, SH_BUDGET_S, SH_DEADLINE_MS, SH_WORKSPACE, SH_STATE_DIR, SH_TEMP_DIR, SH_LOCALE, SH_TZ`, `PYTHONIOENCODING`, `PYTHONUTF8`, `SH_SECRET_<NAME>` (declared secrets, that process only) | set for connector `cli` children | §7.2, 04 §3.1.3 |
| `SH_SHELL_COMMAND` | set for `!` runs | base64 UTF-8 command |
| `GH_TOKEN`, `COPILOT_GITHUB_TOKEN`, `GITHUB_TOKEN` | read | sign-in detection / quota fallback |
| stripped from relays/probes/helpers/connector children (terminals: see §6.8, a narrower list) | — | `SH_*` (except those set for the child), `COPILOT_AGENT_SESSION_ID`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` |

### 8.6 Registry (HKCU only; never HKLM writes)

- `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SimpleHarness` — Apps & features entry, `DisplayName`
  "Simple Harness" (§9.2).
- `HKCU\Environment\Path` — install folder appended (type preserved), `WM_SETTINGCHANGE` broadcast.
- `HKCU\Software\Classes\AppUserModelId\SimpleHarness.App` — `DisplayName="Simple Harness"`,
  `IconUri=<shHome>\notify-icon.png`.
- Read: `HKCU\Software\Microsoft\Windows\DWM\ColorPrevalence`; WebView2 `pv` under
  `HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}` then HKCU equivalent;
  `HKCU\Console` colours (terminal theme reference only).
- Sandbox mirror for tests: `HKCU\Software\SimpleHarness-sandbox\<hash16>\…`.

### 8.7 Windows Credential Manager (generic credentials)

All access through `CredReadW` / `CredWriteW` / `CredDeleteW` / `CredEnumerateW` (`secrets.rs`); **no `cmdkey`
parsing anywhere**.

| Target | Used by |
|---|---|
| `SimpleHarness:<typeId>:<name>` (user name `SimpleHarness`) | Connector secrets declared by work types (§7.6, 04 §8.2). Written only by Accounts ▸ Connector secrets and the Add work type dialog's Secrets step (`secrets_set`); read only by the connector runtime at call time; deleted by `secrets_remove` or when the work type is removed (`work_types_delete`, 04 §6.11). |
| `copilot-cli/https://github.com:<login>`, `https://github.com:<login>.copilot-cli` | The Copilot CLI's own OAuth token (written by `copilot login`, never by this app); read by `quota.rs` for the credits call only (§4.9). |
| `git:https://github.com` (via `git credential fill`, not CredRead) | Optional: update checks against a private GitHub repository (§9.7). |

### 8.8 Profile JSON (import/export)

Profiles carry configuration, never secrets. Shipped: `profiles\example.json` only (neutral, **no work types**).

```json
{ "format":"simple-harness-profile", "version":1, "name":"Example", "exportedFrom":"Simple Harness 1.0.0",
  "instructions": { "global": {"standing":"", "startup":""},
    "categories": { "<blank|repo|other|<work-type category id>>":
        {"standing":"", "startup":"…", "replaceGlobal":false, "autoSend":false} } },
  "triageLabels": { "done":"Done", "not-mine":"Not mine", "no-action":"No action needed",
                    "ignore":"Ignore", "clear":"Clear" },
  "workTypes": [],
  "defaultFilters": {},
  "reportIssueUrl": "" }
```
- `workTypes[]` holds definitions exactly as 04 §2 without `trust` (`secrets[]` declarations: name, label, help; never
  values). Import (04 §7.13) shows a **diff**: each work type **New** / **Changed** / **Same** with **Replace mine** /
  **Keep mine** / **Import as a copy** for collisions, plus instruction categories and labels; it applies only what the
  user ticks. Every imported or replaced `cli`/`web` type arrives disabled and **Needs review** (04 §8.4); afterwards
  Accounts lists the secrets the imported types declare as missing.
- Default export file name: `simple-harness-profile.json` (File ▸ Export profile…).
- `triageLabels` (an object id → label, 04 §7.5) replaces the default label set (ids `^[a-z][a-z0-9-]{0,23}$`, labels
  1-60 chars; `clear` is always present).
- `reportIssueUrl` (optional): when non-empty Help ▸ Report issue opens it (prefix URL; the summary is appended
  URL-encoded); when empty the command is hidden.
- `profile_save{path,text}` writes ≤ 1 MB to an absolute `.json` path and refuses text containing a value that looks
  like a secret (§7.1); import is UI-side (validates `format` and every work type against 04 §2).

### 8.9 Legacy migrations

None. Simple Harness starts from a clean schema (`v:1` where versioned). State folders of the baseline product
(Appendix R) are neither read nor migrated; work types and instruction texts are created in the app or imported through
a profile. Keep the *behaviour* that is current: unknown saved model → Auto + toast; Scoped on Classic → ACP.

---------------------------------------------------------------------------------------------------------------

## 9. Install, update, uninstall, setup, Doctor, backup, accounts

### 9.1 Package layout (`package\build-package.ps1`, outputs in `<repo>\dist\`)

- **One package** `SimpleHarness-v<ver>-win-x64.zip` (a few MB). Zip root = folder `SimpleHarness\` (§1.5 content) +
  **`Setup Simple Harness.cmd`**:
  ```
  @echo off
  if not exist "%~dp0SimpleHarness\harness.exe" ( echo Unzip the whole package first ^(Extract All^), then run "Setup Simple Harness.cmd" from the unzipped folder. & pause & exit /b 1 )
  start "" "%~dp0SimpleHarness\harness.exe" --setup
  ```
  No bundled Copilot CLI, no Python, no skills. The package requires **GitHub Copilot CLI ≥ 1.0.80 on PATH** (or set
  later in Settings); setup checks it and links to its install instructions when missing.
- Optional `SimpleHarness-Setup-v<ver>.exe` = `harness-setup.exe` stub + zip (§9.4). Distributed only when code-signed.
- `INSTALLER` marker (ASCII, CRLF, no trailing newline): `Simple Harness install engine 1 (harness.exe <ver>)\r\n
  harness.exe --install --dest DIR [--quiet] [--no-path] [--no-shortcut] [--desktop] [--no-doctor] [--close-running]
  [--out FILE]\r\n` — its presence tells Update the package can install itself.
- `INSTALL.txt` with `{VERSION}` and `{COPILOT_MIN}` placeholders: "REQUIRES, already installed: GitHub Copilot CLI
  {COPILOT_MIN} or newer on PATH (signed in), and the Microsoft Edge WebView2 Runtime."
- Build script: version from Cargo.toml; prints size + SHA-256 (lower hex) of each output and writes them to
  `dist\SHA256SUMS.txt` and to a release-notes table row `| \`SimpleHarness-v<ver>-win-x64.zip\` | <size> | \`<sha>\` |`
  (the update check reads this, §9.7). Optional code signing (`signing.ps1`, `SH_SIGN_THUMBPRINT`, cert in
  `Cert:\CurrentUser\My` with Code Signing EKU, SHA256, an RFC 3161 timestamp URL from config) signs `harness.exe,
  harness-ask.exe, install.ps1` before zipping and the setup exe after.
- Build: `build.ps1 [-Release] [-Toolchain msvc|gnullvm] [-LlvmMingw <dir>]`: `npm --prefix ui run build`; `cargo build
  [--release]`; for gnullvm only: PATH += llvm bin and copy `libunwind.dll` next to the exe.
- `package\install.ps1` (shim): params `-Dest (default %LOCALAPPDATA%\Programs\SimpleHarness) -NoDoctor -Yes -DryRun
  -NoShortcut -NoPath -Quiet`; no params → `harness.exe --setup` (wait, forward exit code); with params → `harness.exe
  --install --dest "<full>" [--quiet] [--no-doctor] [--no-path] [--no-shortcut]` (wait, forward); `-DryRun` prints the
  command; unknown args → exit 2.

### 9.2 Installer engine (`installer.rs`) — per-user, HKCU only, never elevates

- Default dest `%LOCALAPPDATA%\Programs\SimpleHarness`. Payload = the unzipped package folder of the running
  `harness.exe` (every file, recursive, junctions not followed).
- Validation order: dest absolute with parent; `src\harness.exe` exists; sandbox allowed; writable (probe
  `.harness-write-probe-<pid>-<stamp>.tmp`; denied → "You can't install to X without administrator rights. Choose a
  folder in your profile, such as <default>."); dest must not be/contain `~`, `~\.copilot`, `COPILOT_HOME`,
  `<shHome>` ("holds your profile or Copilot data"); not inside src; same folder → copy skipped (PATH/shortcut/register
  still run); a fresh folder with foreign files refused unless every top-level entry is in an earlier manifest or a
  leftover (`*.old-*`, `*.harness-new`, `.harness-write-probe-*`).
- Manifest `INSTALLER.files` (CRLF sorted relative paths; earlier manifest ∪ package files) written **before** copying.
- Copy algorithm: (1) if the app runs from dest and `--close-running`: post `WM_CLOSE` to visible unowned top-level
  windows of class **"Tauri Window"** (never "Tao Thread Event Target") of `harness.exe` processes whose image dir ==
  dest (ToolHelp snapshot + `QueryFullProcessImageNameW`, path-form-insensitive compare); poll 250 ms up to 60 s; never
  kill. (2) delete leftover `*.old-<stamp>` files. (3) rename phase: an existing file in `BINARIES = [harness.exe,
  harness-ask.exe, WebView2Loader.dll, libunwind.dll (gnullvm builds only)]` that is in use (exclusive open fails) or
  when the app runs from dest — and **always `harness-ask.exe`** (a turn outlives the window) — is renamed to
  `<file>.old-<yyyyMMddHHmmss>`. (4) copy each file to `<target>.harness-new` then rename over (never half a file);
  progress every 25 files. (5) error → rollback (rename back; for a fresh install remove copied files, manifest, created
  dirs). `restartNeeded` if anything other than harness-ask was renamed.
- PATH: HKCU `Environment\Path`, type preserved (missing → REG_EXPAND_SZ), compared after expansion/quote/trailing-`\`
  normalisation, appended once, `SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, "Environment",
  SMTO_ABORTIFHUNG, 5000)`.
- Shortcuts via COM `IShellLinkW` + `IPersistFile` (no PowerShell): Start menu `<Programs>\Simple Harness.lnk` (default
  on), Desktop (default off, `--desktop`); target `dest\harness.exe`, working dir `%USERPROFILE%`, icon exe,0; the
  shortcut carries the AUMID `SimpleHarness.App` (`PKEY_AppUserModel_ID`) so toasts group under it.
- Apps & features key `...\Uninstall\SimpleHarness` values: `DisplayName "Simple Harness"`, `DisplayVersion`,
  `Publisher` (from the build's `publisher` setting; empty allowed), `DisplayIcon "<dest>\harness.exe,0"`,
  `InstallLocation`, `InstallDate yyyymmdd`, `UninstallString "\"<dest>\harness.exe\" --uninstall"`,
  `QuietUninstallString "… --uninstall --quiet"`, DWORD `EstimatedSize` (KB), `NoModify=1`, `NoRepair=1`. No file
  associations.
- Events `{kind:"install", step: prepare|close|copy|path|shortcut|register|done|rollback|error, detail, done?, total?}`;
  result `{ok, dest, version, renamed[], restartNeeded, rolledBack, restored[], sameFolder, running[], copied,
  warnings[], log[], error?}` (PATH/shortcut/registry failures = warnings).
- `detect()` → `{installed, version, dest, source: uninstall-key|default-path|running|null, running[]}`.
- **Uninstall**: refuse outside sandbox / no `dest\harness.exe` / protected folders / app still running ("Close it
  first."); remove shortcuts only if they target dest; remove PATH entry (every spelling); delete uninstall key (if it
  points here) + AUMID key; `--delete-data` → junction-safe delete of `<shHome>` (never if it is/holds `.copilot`) and,
  when also `--delete-secrets`, every `SimpleHarness:*` credential; `remove_package`: with manifest delete exactly its
  files + their `.old-*`/`.harness-new`, then empty dirs; dest removed only if empty ("kept N item(s) … that are not
  Simple Harness's"). Files in use → **deferred clean-up**: hidden `cmd.exe /d /q /c "(for /l %i in (1,1,120) do @(del
  /f /q <≤40 files> & rmdir … & if exist <dir> (ping -n 2 127.0.0.1 >nul) else (<unmark> & exit))) & <unmark>"` with
  `CREATE_NO_WINDOW|CREATE_NEW_PROCESS_GROUP|CREATE_BREAKAWAY_FROM_JOB`, marker `<parent>\.harness-cleanup-<folder>.json
  {pid,dest,files}`; a later install stops a pending clean-up for its folder (`stop_pending_cleanup`). Final message:
  "Simple Harness was uninstalled. Your skills and sessions in ~\.copilot were not touched." `~\.copilot` is never
  touched; `~\.simple-harness` kept unless asked.
- Sandbox for tests: `SH_INSTALL_SANDBOX=<dir>` redirects registry keys (`HKCU\Software\SimpleHarness-sandbox\<first 16
  hex of SHA-256(lower canonical path)>\…`), Start menu, Desktop, default dest and data; any dest outside is refused;
  unit tests panic if they touch real roots.

### 9.3 Headless CLI (exact)

| Command | Exit codes |
|---|---|
| `harness.exe --install [--dest DIR] [--quiet] [--no-path] [--no-shortcut] [--desktop] [--no-doctor] [--close-running] [--out FILE]` | 0 ok / 1 failed / 2 usage. Prints `Simple Harness <ver> - install` and `  [step] detail (done/total)`; then (unless `--no-doctor`) ` Doctor` rows `[ ok |warn|FAIL|info] <label>[ *core] <detail>` and "Ready: run harness.exe (or Start menu > Simple Harness)." / "Some core requirements are missing: the Doctor (or the setup wizard) can fix them."; `--out` = pretty JSON result (+ `doctor:{coreOk, checks[{id,status}]}`); usage error → stderr + `{ok:false,error,usage:true}`. |
| `harness.exe --uninstall [--quiet] [--dest D] [--delete-data] [--delete-secrets] [--close-running] [--out F]` | without `--quiet` → uninstall window (0 removed / 1 failed / 2 closed); quiet 0/1/2 |
| `harness.exe --setup [--step welcome|location|check|install|connectors|signin|finish]` | wizard window 980×700; 0 installed/nothing to do, 1 failed, 2 cancelled |
| `harness.exe --doctor --out F` / `--doctor-fix ID [--opts JSON|@file] --out F` | JSON to F; 0 = core OK / fix OK |
| `harness.exe backup [out.zip] [--include-work-caches]` / `harness.exe restore <archive.zip> [--out F]` | JSON on the attached console |
| `harness-setup.exe [--quiet] [args…]` | 0 ok, 1 failed, 2 cancelled/usage, **3 WebView2 missing**, **4 payload damaged/missing** |

### 9.4 Setup windows (`setup.rs`) and `harness-setup.exe`

- Setup/uninstall windows are a Tauri app **without Core**, built from the same context (same UI bundle, window label
  "main"), only the `setup` command registered, titled "Simple Harness Setup" (980×700) / "Uninstall Simple Harness"
  (640×520), themed from global.json. WebView2 profile: if `WEBVIEW2_USER_DATA_FOLDER` is unset →
  `%TEMP%\harness-setup-wv2\<pid>` (siblings > 1 day deleted) — a running app owns the default profile (else
  0x8007139F) and reusing a just-closed profile can hang. Close refused while busy (`close-refused` event). On exit:
  run deferred clean-up; 5 s watchdog `process::exit(code)`.
- **Wizard steps:** **Welcome → Location → Check → Install → Connectors → Sign in → Finish.**
  - *Check*: WebView2, Copilot CLI ≥ 1.0.80 (found / version / "Install GitHub Copilot CLI" link), git (optional),
    destination writable. A missing or too-old Copilot CLI blocks Next/Install (01 SWZ-02, 02 §3.10) with "Install GitHub
    Copilot CLI 1.0.80 or later and put it on PATH, then Check again."
  - *Install*: §9.2.
  - *Connectors* (skippable): **Import a profile** (file picker → diff → apply, §8.8) or **Add work type** (opens the
    Add work type dialog of 04 §7.16 in wizard mode; imported `cli`/`web` types arrive Needs review, 04 §8.4), or Skip. Declared secrets of added types are listed with "Paste"
    (same `secrets_set` path as Accounts).
  - *Sign in*: the Copilot CLI sign-in card (§9.8); skippable when already signed in.
  - *Finish*: default permission level (`default_policy`), layout Simple / Power (`ui_mode`), "Launch Simple Harness".
  There is no components step.
- `setup` actions: `mode, info, check, writable, install [setup], launch [setup], uninstall [uninstall], quit,
  open_url (http(s) only), pick_folder, finish_setup [main] (spawns --setup --step check), banner {get|dismiss},
  profile_inspect {path}, profile_apply {path, select}, work_types_test {def}, work_types_save {def}, secrets_list,
  secrets_set {typeId, name, value}, secrets_remove {typeId, name}, secrets_test {typeId}, accounts_status,
  accounts_refresh {maxAge=86400}, copilot_login {web|device}, diag, open_dir {logs|dest}, default_policy {get|set},
  ui_mode {get|set}`; unknown → `setup: unknown action <x>`. `install` args `{dest, addPath=true, startMenu=true,
  desktop=false, closeRunning=true}` → `{kind:"phase", phase:"install", state: running|ok|failed, detail}` →
  `{kind:"done", what:"install", result:{ok, install, warnings, error?, locked?, running?}}`. `launch` spawns
  `<dest>\harness.exe` detached (`DETACHED_PROCESS|CREATE_NEW_PROCESS_GROUP|CREATE_BREAKAWAY_FROM_JOB`, WEBVIEW2_* env
  removed, cwd `%USERPROFILE%`). Locked-file keywords: "is in use", "in use by", "being used by another process",
  "(os error 32)", "(os error 33)", "(os error 5)", "access is denied", "still running from", "sharing violation".
  The `setup` command never logs its args (secret values pass through `secrets_set`).
- `harness-setup.exe`: stub + appended zip; 128-byte `PAYLOAD_INFO` (`#[used]` static, `read_volatile`):
  `magic[16]="SH-PAYLOAD-V1\0\0\0"`, `stub_len u64 LE`, `payload_len u64 LE`, `sha256[32]`, `version[32]`,
  `reserved[32]`, patched by the build (magic must occur exactly once). Verifies SHA-256 of `[stub_len,
  stub_len+payload_len)` (an Authenticode signature appended later is outside) → else "The setup file is damaged or was
  changed after it was built. Download it again." exit 4; WebView2 registry check → exit 3; unzip (zipread) to
  `%TEMP%\harness-setup-<ver>-<pid>[-n]` (stale > 24 h removed); run `<tmp>\SimpleHarness\harness.exe --setup <args>`
  (or `--install … --quiet`), wait, delete tmp (20×250 ms retries), forward the exit code. Errors via `MessageBoxW`
  titled "Simple Harness setup"; `SH_SETUP_NO_UI=1` → stderr.

### 9.5 Zip reader (`zipread.rs`)

Streaming stored+deflate (flate2), CRC32 + size verified, EOCD in the last 64 KB, refuses ZIP64/multi-disk/encryption/
other methods/non-UTF-8 names/`..`/absolute/drive/`:`/NUL; offsets relative to a base (zip appended to an exe).
SHA-256 via CNG BCrypt. Skill install and backup use their own stricter readers (§9.10, §9.9).

### 9.6 Doctor (`doctor.rs`; UI Help ▸ Doctor, `--doctor`, end of install)

Resolution: `resolve_copilot(configured)` → `{path, version, source: config|path|missing, minVersion:"1.0.80", ok}`;
`resolve_python` (only when a check needs it) → `pythonExe` if set → first `python` on PATH skipping `\windowsapps`
stubs → `py -3` → `%LOCALAPPDATA%\Programs\Python\*\python.exe` descending; `version_of` = PE FileVersion for .exe
else `--version` regex; `signed_in` = env token present, else `<copilotHome>\config.json` `loggedInUsers[].login`.

Checks (parallel probes; `coreOk` = no core check failed), JSON `{checks:[{id,label,core,status:ok|warn|fail|info,
detail,fix:null|{kind:link|action|accounts|connectors|update, id?, label, target?}, …}], coreOk, copilot, python?,
copilotHome, at}`:
1. `webview2` (core) — registry `pv`; fix link https://developer.microsoft.com/microsoft-edge/webview2/
2. `copilot` (core) — resolve; fail when missing or older than 1.0.80 (fix link to the Copilot CLI install page).
3. `acp` — `copilot --acp` handshake: **shown as a row** with "answered in N s" (ok) or warn "Sessions on ACP fall back
   to -p" with the error.
4. `signin` (core) — fix → Accounts "copilot".
5. `git` (optional, info when missing) — `git --version`.
6. `python` (optional) — shown only when a work type's `cli` command is `python`/`python3`/`py` (04 §3.1.2) or an
   installed skill declares it; ok with version, warn when missing; never core.
7. `instr-dup` — `<copilotHome>\copilot-instructions.md`, `<copilotHome>\..\.claude\CLAUDE.md`,
   `<copilotHome>\instructions\*.instructions.md`: rule lines (skip front matter, `#`, `<!--`, fences; strip list
   markers; lower-case; ≥ 24 chars); a pair is duplicate when it shares ≥ 3 lines and shared×2 ≥ smaller set → warn with
   the token cost (chars/4).
8. **`work:<typeId>`** — **one row per work type** (never core): definition valid? declared secrets present? then the
   type's `health` verb (§7.8, budget = its `budgetSeconds`, max 30 s in Doctor) → ok / warn / fail with its message;
   fix `{kind:"connectors", id:<typeId>}` (opens Settings ▸ Connectors on that type) or `{kind:"accounts"}` when a secret
   is missing.

Fixes (`doctor_fix{id, opts{dryRun}}`): `copilot-login` (visible console `copilot login`), `work:<typeId>` → re-run
health (`opts.refresh`). There are no installer fixes for Python or skills.

### 9.7 Update (`update.rs`)

- **Off** when `updateUrl` is empty (no checks, Help ▸ Check for updates says "Updates are not configured").
- **Feed format:** `updateUrl` is a **GitHub-releases-compatible** endpoint: either a GitHub REST URL
  `https://api.github.com/repos/<owner>/<repo>/releases` (or a GitHub Enterprise `…/api/v3/repos/…/releases`), or any
  HTTPS URL that returns the same JSON shape: an array of `{tag_name, name, draft, prerelease, body, assets:[{name,
  size, browser_download_url, url}]}`. HTTPS only.
- **Check** (`update_check`; UI checks quietly if the last check is > 24 h old): `curl.exe -s -m 20 -H @- -H
  "User-Agent: simple-harness" -w "\n%{http_code}" <updateUrl>?per_page=20` with headers on stdin (`Accept:
  application/vnd.github+json`). For a GitHub host only, if the anonymous call returns 401/404, retry once with a token
  from `git credential fill` (`protocol=https, host=<host>`, env `GCM_INTERACTIVE=never`, `GIT_TERMINAL_PROMPT=0`) sent
  as `Authorization: token …`. Highest non-draft semver `tag_name` (pre-releases only when the current version is a
  pre-release); asset must be `SimpleHarness-v<latest>-win-x64.zip`; **SHA-256 is required**: the first 64-hex on the
  release-notes line naming the asset (table row as §9.1), or an asset `SHA256SUMS.txt` line `<sha>  <asset>`. No
  SHA-256 → `canApply:false, applyBlocked:"The release does not publish a SHA-256 for <asset>."`. Reply `{current,
  latest, newer, asset, sha256, notes, url, prerelease, canApply (newer && asset && 64-hex sha), applyBlocked?,
  checkedAt}`; failure → `unavailable: <reason>`. There is no fallback source.
- **Apply** (`update_apply`, single-flight; re-checks, never trusts the UI's copy): reject asset names with `/ \ : ..`;
  `curl.exe -s -f -L -m 900 -H @- -o <shHome>\updates\<name> <url>` (`Accept: application/octet-stream`); SHA-256
  compare → mismatch deletes the file ("SHA-256 mismatch for <name>: the release says X, the download is Y. The
  download was deleted and nothing was installed."); unzip to `updates\v<ver>\`; install into the running exe's folder
  (long path via `GetLongPathNameW`) with `<to>\SimpleHarness\harness.exe --install --quiet --dest <dir> --no-path
  --no-shortcut --no-doctor --out <shHome>\updates\install-result-v<ver>.json` (success = exit 0 and JSON ok); failure
  → rename new `.old-*` back; success → `update-done.json {from,to,at,dest,oldFiles[],via}`, result `{ok, from, to,
  dest, oldFiles, rollback, restartNeeded:true, via, output}`. Events `{kind:"update", phase: download (bytes/total
  every ~500 ms) | verify | unzip | install | done {restart:true, oldFiles} | error}`.
- **After restart**: `update_after_restart` returns `update-done.json` once when `to` == running version (then deletes
  it; markers for other versions > 7 days deleted) → UI toasts "Updated from x to y" and runs the Doctor.

### 9.8 Accounts (`accounts.rs`) — safety rules

The Accounts view has exactly two parts: the **Copilot CLI sign-in card** and the **Connector secrets** list.
- **Copilot CLI sign-in** (unchanged behaviour): status from `signed_in` + the login; job `copilot login --web-flow` |
  `--device-code`, `NO_COLOR=1`, lines ANSI-stripped, device code regex `\b([A-Z0-9]{4}-[A-Z0-9]{4})\b`, first URL;
  events `copilot-login {event: start|line{line,code,url}|result}`; Sign out = visible console telling the user to type
  `/logout`. The child is created `CREATE_SUSPENDED`, assigned to a Job object with
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, resumed; Cancel = `TerminateJobObject`.
- **Connector secrets**: one row per declared `secrets[]` entry of every work type (`secrets_list`): type label, secret
  label, present / missing, fingerprint `len=N sha256:xxxxxxxx`; actions **Paste** (missing) / **Replace** / **Remove**
  / **Test** (runs the type's `health` verb, §7.8). Paste/Replace open the app's modal with a password field; the value
  goes once to `secrets_set` (never argv, env of another process, logs or events; empty → "Nothing to save: the field is
  empty"; multi-line → "A secret is one line"; zeroed after the write). Stored with `CredWriteW` under
  `SimpleHarness:<typeId>:<name>`; read back with `CredReadW` only to compute the fingerprint.
- **Never show secrets**: replies/events/logs carry only presence and fingerprint. `accounts-status.json` caches
  presence only; refresh at most once a day in background, or on demand.
- A secret changed outside the app (Credential Manager UI) is picked up at the next call; the fingerprint updates on the
  next `secrets_list`.

### 9.9 Backup / restore (`backup.rs`)

- `state_backup{path?, includeWorkCaches?}` / `harness.exe backup [file.zip] [--include-work-caches]`: zip of `<shHome>` with all entries under top folder
  `.simple-harness/` (sorted, `/` separators, symlinks skipped, ≤ 65535 entries). Excluded: dirs `EBWebView, acp,
  cache, e2e-shots, asks, tmp` (with `includeWorkCaches` (UI: **Include work caches**, off by default) `cache\work\` is
  kept, still DPAPI-encrypted and readable only by the same Windows user on the same machine; 04 §6.8.2), any path containing `.old`/`.bak`, files ending `.tmp`, `.lock`, and `instance.json`.
  **Secrets are never in a backup** (they live in Credential Manager); after a restore on another machine, Accounts
  lists them as missing. Default target `~\simple-harness-backup-<UTC yyyyMMdd-HHmmss>.zip`; must end `.zip`, must not
  be inside the home; written to `.part` then renamed → `{path, files, bytes}`.
- Restore: refused while another app window runs (`running_elsewhere`: MRU folders whose instance.json pid is a live
  harness.exe); entries must be `.simple-harness/…` safe names, no encryption, methods 0/8, CRC/size checked, ≤ 8 GB,
  must contain `config.json` or `global.json`; staged to `<parent>\.harness-restore-<stamp>`; current state saved first
  to `<parent>\harness-pre-restore-<stamp>.zip`; staged files copied over the home; → `{restored, guard, files}`; the UI
  freezes its own saves and restarts.

### 9.10 Skills hub and skill install

- `skills_list` → installed skills (`<copilotHome>\skills\<n>\SKILL.md`, version from front-matter
  `metadata.version` else `version`, description). `skills_uninstall` **moves** to
  `<copilotHome>\skills-backup\harness-<epoch>\<name>` (never deletes); `skills_backups` / `skills_restore`.
- Install from folder/zip (`skills_source_inspect` → `skills_source_install{path, names, replace}`): SKILL.md at top
  or in top-level folders; front-matter must have `name` (valid `[A-Za-z0-9._-]{1,100}`, no `..`, no leading `.`) and
  `description`; refuses `..`, absolute, `:`, control/`<>"|?*`, trailing dot/space, reserved device names, links/
  reparse points, encryption, methods ≠ 0/8, ZIP64, > 50 MiB unpacked, file > 4×50 MB, case-insensitive duplicates;
  stage to `skill-stage-*`, re-validate, back up a replaced skill, rollback on failure. When the skill ships a
  requirements file the result carries `needsDeps:{file}` and the UI shows a notice (the app does not install
  packages).
- Skill terminal (`pty_open{kind:"skill"}`) and `/skill` are unchanged (02).
- "Find it for me" is part of the connector runtime (§7.5).

---------------------------------------------------------------------------------------------------------------

## 10. Platform integration

### 10.1 Embedded artifact browser (`embed.rs`, Tauri `unstable` child webview)

- Child webview label `artifact` added to the `main` window with `window.add_child(builder, pos, size)`; created
  off-screen at x = −(w+100), hidden, then moved to the UI's rect (logical px). It shares the main WebView2 profile, so
  OS single sign-on (§2.2) and site cookies apply — the same profile the hidden `auth:"browser"` connector reads use
  (§7.2), so signing in once in the pane serves both.
- `show {url (http/https), mode: web, key, x,y,w,h, revealTimeoutMs (15000, 100–120000), lock?: {pattern, allow[]},
  hideCss?, showNav, seq, epoch}` → `{reused, pending, gen}` or `{stale:true}`. `lock` and `hideCss` come from the work
  type of the item being shown (below); plain links and My items pass neither. A global `SHOW_LOCK` serialises
  show/hide; calls with a lower `seq` than the last handled are dropped (`epoch` resets). Load state machine: on a real
  change `gen++`, `pending`, emit `embed-loading`; blank the visible old page (`documentElement display:none`, ≤ 350 ms),
  hide, navigate; reveal on the pending load's `Started` (with nav seen and a different URL) or at the timeout → emit
  `embed-shown {url, gen, reason: started|finished|timeout}` (skipped while the UI has hidden it). Other actions:
  `bounds`, `hide`, `nav {back|forward|reload|state}`, `url`.
- **Lock the pane to the item URL** (work-type option `lockPaneToItemUrl`, 04 §2): when the item's work type sets it,
  the allowed top-level navigations are (04 §2.9): URLs that start with the item URL (same origin, path prefix, any
  query/fragment), URLs starting with one of the definition's `lockAllow[]` https URL prefixes (≤ 10; e.g. the site's
  own sign-in page), a redirect chain that returns to the item URL within 30 s (sign-in round-trips), and
  `about:blank`. Anything else → `embed-blocked {url}` and offered through **Open this link outside Simple Harness?**;
  a bar under the pane toolbar reads "Locked to <title>. Links elsewhere open in your browser." Without the option, web mode allows all (`embed-nav {url}`). New windows are always denied
  and opened externally.
- **Hide site chrome** (work-type option `hideSiteChromeCss`, 04 §2: a CSS string ≤ 8 KB, validated to contain no
  `@import`, `url(`, `expression(` or `behavior:`): an initialization script (document start, main frame, only on the item's origin)
  injects `<style id="harness-navstrip">` with that CSS and exposes `window.__shNav(show)` (toggles `style.media`
  `'not all'`/`'all'`) and `__shNavState()`; a MutationObserver re-attaches it. The pane toolbar's "Site navigation"
  toggle shows/hides it; the default is hidden (CSS applied). No site-specific CSS is built in.
- Downloads (`download.rs`): `embed download {source:{kind: path|text|pdf}, name, to?}` → `{path, bytes, kind}`;
  Downloads dir = `SH_DOWNLOADS_DIR` → `FOLDERID_Downloads` → `~\Downloads`; names sanitised (≤ 120 chars, reserved
  names prefixed `_`), unique `name (n).ext` via create_new (never overwrite); folders zipped in-process; **`pdf` =
  `ICoreWebView2_7::PrintToPdf`** (backgrounds on; waits ≤ 30 s for `readyState=complete`, 90 s timeout; name from
  `document.title` → host → "page"); save-as via `.harness-partial-<8hex>` + rename; `saveas` (rfd dialog "Download
  to", last folder in `download.json`), `showfile` (`explorer.exe /select,"<path>"`), `downloads`, `pagetitle`.
  Work-item attachments are saved through `work_attachment` (§3.3), not through `embed download`.
- **Web reader** (`webread.rs` + `extract.js`): window `webread-N`, 1280×900, undecorated, skip-taskbar, unfocused,
  at (−32000,−32000) — "off-screen but visible" because a hidden WebView2 stalls lazy lists; same profile (SSO).
  External pages have no IPC, so the script reports by navigating to the sentinel
  `https://harness-extract.invalid/?d=<urlencoded JSON>`, captured and cancelled in `on_navigation`. Poll/re-eval every
  1500 ms; timeout 90 s (10–180; for connector reads = the type's budget). On an IdP host only a sign-in probe runs
  (never break silent SSO); give up when the URL sits still ≥ 3 polls and ≥ 40 s, or a visible login box ≥ 12 s → error
  `signin:{target, host, at, reason}`. `extract.js` scrolls the nearest scrollable container (step `max(200,
  0.8×clientHeight)`, rows accumulated in a Map ≤ 500 because virtualised lists drop rows, stop after 2 empty passes /
  bottom + 3 s / 20 s) and harvests `<table>`, `[role=grid|table|treegrid]`, top-level `ul/ol` (skipping nav/header/
  footer/menus/aria-hidden); ≤ 40 lists, ≤ 1000 rows; report trimmed to < 1.5 MB. Used by My items web pages and by
  `web` work types with `auth:"browser"` and `html-table` responses (§7.2); for `json`/`csv` responses with
  `auth:"browser"` the same window runs a credentialed `fetch` instead of `extract.js`.

### 10.2 Terminals (`pty.rs`) and `!` PowerShell (`shellrun.rs`)

- Raw **ConPTY** (`CreatePseudoConsole/ResizePseudoConsole/ClosePseudoConsole`, not portable-pty); process created
  suspended, assigned to a **Job object with KILL_ON_JOB_CLOSE**, resumed (so an app crash kills terminal trees).
- Kinds: `shell` = `<pwsh|powershell> -NoLogo -NoExit -EncodedCommand <SHELL_HOOK>`; `resume` = `<copilot> --resume
  <sid>` (refused if already open in a tab; core supplies path + env); `copilot` = new interactive CLI; `skill` = pwsh in
  a skill folder (needs SKILL.md). `.cmd`/`.bat` programs wrapped `cmd.exe /d /s /c "…"`. Shell = first `pwsh.exe` on an
  absolute PATH entry → `%ProgramFiles%\PowerShell\7\pwsh.exe` → Windows PowerShell 5.1.
- Cwd: UI cwd → session cwd → workspace → profile (`folder` reported). Env = app env minus `SH_ASK_*`,
  `SH_SESSION_ID`, `SH_ACP_OWNER`, `COPILOT_AGENT_SESSION_ID` (sorted case-insensitively).
- Output: 64 KB reads → 1 MiB ring + pending; flusher every 12 ms, ≤ 256 KB per message on the terminal's raw Channel.
  `pty_attach` swaps the channel and returns `{snapshot: base64(ring), dropped, exit}` (UI reload). Events `pty-exit`
  (after output EOF) / `pty-ended` (process exit). `pty_close` = `TerminateJobObject`. Live `resume` terminals mark their
  sessions live (`resumed_sessions`). Terminals are not restored by the backend.
- **Shell-integration hook** (`SHELL_HOOK`, `-EncodedCommand` runs after the user's profile): wraps the profile's
  `prompt` and PSReadLine's `PSConsoleHostReadLine`; emits **OSC 633;E** (command line), **OSC 133;A/B/C/D** (prompt
  start / input start / output start from the ReadLine wrapper / command end with exit code) and **OSC 7** (cwd). It
  must read `$global:?` and `$LASTEXITCODE` first and restore them before calling the user's prompt (else `$?` flips);
  the hook's own `-EncodedCommand` is history entry 1 and must not be reported as a command. Multi-line input typed
  without running: `. {` + lines joined by CR + CR + `}`.
- **OSC 52**: the interactive CLI enables mouse modes `?1003h ?1006h` and copies with `ESC ] 52 ; c ; <base64>`; the
  terminal must honour OSC 52 writes (clipboard) and never answer reads (`?`).
- xterm config: `minimumContrastRatio = 1` (exact scheme colours), Campbell palette; ConPTY delivers console colours as
  ANSI palette indices.
- `!` runs (`shell_run {run (4–40 `[A-Za-z0-9-]`), session, cwd (existing dir), command}` → `{run, pid, shell,
  shellPath, cwd}`): `<shell> -NoLogo -NonInteractive -OutputFormat Text -EncodedCommand <SCRIPT>` with the command in
  env `SH_SHELL_COMMAND` (base64 UTF-8); SCRIPT sets plain-text rendering and UTF-8 stdout, parses with
  `Parser::ParseInput` and runs each top-level statement as `. ([ScriptBlock]::Create($st)) *>&1 | Out-String -Stream
  -Width 160` (errors as `ERROR: …`); exit code = `$LASTEXITCODE` ≠ 0, else 1 if `$Error` grew, else 0. Events on
  `sh-shell`: `{kind:"out", run, text, err}` (≤ 8192-byte UTF-8 chunks), `{kind:"end", run, code, ms}`; output cap
  **1 MiB** per run; `shell_stop` = tree kill.

### 10.3 Notifications (`notify.rs`)

WinRT `ToastNotification` (not tauri-plugin-notification): `CoInitializeEx(MTA)`,
`ToastNotificationManager::CreateToastNotifierWithId("SimpleHarness.App").Show`. AUMID registered once per process
under `HKCU\Software\Classes\AppUserModelId\SimpleHarness.App` (`DisplayName "Simple Harness"`, `IconUri` =
`<shHome>\notify-icon.png` written from the embedded 128×128 icon). XML:
`<toast launch="open:{key}" activationType="foreground"><visual><binding template="ToastGeneric"><text>title≤120</text>
<text>body≤200</text></binding></visual><actions><action content="Open" arguments="open:{key}"
activationType="foreground"/></actions></toast>` (XML-escaped, clipped with `…`). `Activated` → unminimise/show/focus
`main` + emit `sh-notify-open {key}`; keep the last 20 toast objects alive so handlers survive. The process's own AUMID
is not changed. Taskbar flash = `window.requestUserAttention` (capability `allow-request-user-attention`). Test seam
`SH_NOTIFY_LOG`.

**New-work-item toasts** (04 §7.7): `key = work:<typeId>:<itemId>` (several items: the newest), `Tag = work:<typeId>`,
`Group = work` (a newer toast replaces the type's previous one in the notification centre); default toast priority and
no `scenario` attribute, so Windows Focus Assist / Do Not Disturb suppress or queue them like any app's; text = title +
sender / subtitle or "N new items in <type label>" / "Latest: <title>" (never body or message text). The UI shows them
only when the main window is not in front and `notify.workItems` is on, at most one per type per 5 minutes (items of the
quiet window coalesced into one toast at its end), and flashes the taskbar only with `notify.workFlash`. On
`sh-notify-open` with a `work:` key the UI switches the left pane to Work mode, opens that section, shows the item in
the right pane and calls `work_new_seen{typeId}`.

### 10.4 Single instance, close, restart

One window per project folder (`instance.json {pid, hwnd, at}`; a second launch focuses the first and exits); other
folders open new processes (`open_workspace` spawns detached `harness.exe <path>` with an absolute path, cwd = home).
Restart = spawn successor with `SH_WAIT_PID`, then exit. Close: UI `onCloseRequested` → `close_ack` → dialog about
running turns (Classic can finish in background; ACP stop either way) → `set_closing{on, asksClosed}`; backend watchdog
destroys an idle window if the UI does not take the request within 5 s. A deleted workspace folder must not be
re-created by background saves (`save_workspace` refuses).

### 10.5 Title bar theming (`titlebar.rs`)

`DwmSetWindowAttribute` `DWMWA_CAPTION_COLOR` (35), `DWMWA_TEXT_COLOR` (36), `DWMWA_BORDER_COLOR` (34, = caption) as
COLORREF `0x00BBGGRR`; dark flag via `window.set_theme(Some(Dark|Light))` (tao rewrites attribute 20 on every
`WM_SETTINGCHANGE` unless a preferred theme is set). Must run on the main thread. Skins: light → `#f3f3f3` / text
`#242424`; classic same; dark `#16181d` / `#d9dde5` (dark); hc `#000000` / `#ffffff` (dark). Start-up skin = global
`theme` (default classic). The window is created hidden and shown only after the caption is applied (else a blue
accent first frame). Win10 rejects the colour attributes (E_INVALIDARG) — only the dark flag applies.

### 10.6 Native zoom and misc.

`zoom{factor}` 0.5–1.75 (default 1.0); WebView2 zoom shows up as `devicePixelRatio`; counter-zoomed chrome uses CSS
`zoom: 1/z` (nested counter-zoom multiplies — reset inside). `pick` uses `rfd` dialogs parented to main. `open_external`
uses `ShellExecuteW "open"` with an allow-list (`https?:`, `mailto:`, existing paths; work-item URLs are
`http`/`https` only, 04 §2.6). `read_file` serves the artifact pane (text extensions list `TEXT_EXT`; `.ts` read as text unless
NUL in the first 8 KB — mime_guess maps `.ts` to video). Syntax highlighting > 6000 chars runs in a Web Worker
terminated after 3 s (some highlight.js grammars are quadratic). Find-in-page uses the CSS Custom Highlight API.
Email bodies from email work types render in a **shadow root** after DOMPurify (scripts, forms, event handlers and
remote resources removed; `cid:` images replaced by the data URIs the `get` payload supplies; remote images blocked
with a "Show images" action), 04 §4.1/§7.

---------------------------------------------------------------------------------------------------------------

## 11. Testing approach (guidance for the build)

- **Rust unit tests** `cd src-tauri; cargo test --lib`: workspace resolution/MRU/item folders/slugs; shellperm
  (≈ 40 named cases — e.g. `the_measured_bypass_is_refused`, `every_part_must_be_allowed`, `git_push_is_denied_in_any_
  part`, `a_command_the_app_cannot_split_is_asked_without_a_prefix`, compound/quoting/runner cases); permask (attended vs
  unattended timeout, option mapping, audit, dropped saved rules); `turn_on_acp` (`scoped_runs_on_acp_only`,
  `scoped_asks_on_acp_and_widens_on_classic`); connector runtime (`child_killed_at_budget`, `child_tree_killed`,
  `single_flight_joins`, `budget_comes_from_definition`, `no_timer_when_refresh_zero`, `secret_never_in_argv`,
  `redact_masks_secret_values`, `definition_with_literal_token_refused`); sessiondb (FTS quoting, probe purge refuses
  a foreign cwd, locked DB); `secrets` (fingerprint format, CredRead only); installer in a sandbox (panics on real
  roots); update feed parsing (SHA-256 required, asset name, pre-release rule); ACL manifest ↔ handlers ↔ capabilities;
  recorded ACP reply `testdata\m1-session-new.json`. "Live" tests (`live_acp_scoped_asks`, `live_acp_scoped_compound`)
  are `#[ignore]` and use an isolated `COPILOT_HOME` with a real CLI.
- **Connector conformance tests** (04 §9): for each hook kind (email, messages, list via `web`, list via `cli`) a
  **reference stub connector** (an "echo"-style executable built from `tests\stubs\` for `cli`, and a local HTTP stub
  served by the test harness for `web`) is driven through every verb and error path: valid payloads, malformed JSON,
  missing required fields, oversize output, slow child (budget kill), hanging grandchild (pipe join cap), non-zero exit,
  `unavailable` / `signin` / `secret` errors, partial `messages` results, pagination limits (500 rows), CSV and
  `html-table` parsing, secret injection (present in the child env / stub request headers, absent from argv, logs,
  caches and IPC replies), and `health`. The same suite validates user definitions in **Settings ▸ Connectors ▸ Test**
  (04 §7). No vendor service is contacted by any test.
- **UI unit tests** `npm --prefix ui test` = `node --test tests/*.test.ts` (Node's type stripping, jsdom where needed):
  context/ask/acp logic, work-type section state (filters, unread, "n new" chips, triage, noise), `item:` link parsing,
  instruction tokens incl. `{field.<name>}`, Stop-confirm with running sub-agents, no browser `confirm()`/`prompt()`
  in the bundle (static scan), icon names resolve (every icon referenced exists in the icon set), shortcut list complete
  (every bound shortcut appears in the Shortcuts view), CSS token contrast ratchet (`ratchet-baseline.json`), em-dash
  scan of UI strings, "…" (U+2026) instead of "..." in UI strings, Rows-shown option list `5/10/15/20/30/50`
  everywhere, minimum-font-size scan. `npm --prefix ui run check` = svelte-check + tsc.
- **End-to-end**: Playwright (any binding) attached over **WebView2 CDP** (`--remote-debugging-port` via
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`; slows start to ~19 s) to a real `harness.exe`; isolation via `SH_HOME` +
  `WEBVIEW2_USER_DATA_FOLDER` + isolated `COPILOT_HOME` and `SH_HINTS=0`; **lanes** (`--lane N`: own home, profile,
  ports `9571+10N`/`9572+10N`, workspace `-lN`), a lane runner (≤ 3 lanes, one live suite at a time), suites `ask, chat,
  chrome, connectors (stub connectors of every kind), doctor, live, pane, sessions, setup, terminal …`; fake sources
  (a local update feed, stub connectors); probe sessions cleaned up by the test teardown. Probes measure CLI behaviour
  (§12). Package tests (install over a running install, upgrade + Update now from a fake feed, setup stub).
- Tips: a result belongs to one exe hash (release builds are not byte-reproducible); wait for the old CDP port to be
  released after Restart; map CSS px by `devicePixelRatio`; `PrintWindow(PW_RENDERFULLCONTENT)` reads the caption even
  when the screen is locked; `SendMessage(WM_NCACTIVATE,1)` draws the caption active without focusing.

---------------------------------------------------------------------------------------------------------------

## 12. Hard-won constraints checklist (MUST respect)

**Copilot CLI (measured on 1.0.80 / 1.0.105)**
1. `-p` exits ~10 min after the main agent goes idle and **cancels background sub-agents**; a second `-p` process can't
   reach them → engine rule + auto-continue (≤ 2) + lost-report recovery.
2. On ACP, **any new `session/prompt` (Enter) while background sub-agents run cancels them** (~1 s), even after the turn
   ended → hold steers/prompts, warn on Enter; a mid-turn second `session/prompt` is the steer channel.
3. `-p` and `--acp` have **no ask_user tool**; client MCP servers may be filtered by an enterprise MCP registry policy →
   harness-ask via the shell with file exchange; `--deny-tool=shell` blocks it → ```harness-question fallback.
4. `*.instructions.md` in `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` is honoured (both modes); **`AGENTS.md` there is not**.
   Rewrite rule files only when changed (prompt cache).
5. Context tier is fixed at creation; ACP `session/new` gives 200k and `set_config_option model` drops to the default tier
   forever → create sessions and change models only via `-p --context long_context`; set agent/effort (not model) via
   ACP config options; re-apply effort after every `session/load`.
6. `--acp` refuses `--session-id`, ignores `--model`/`--name`; `session/cancel` must be a notification; an empty
   session can't be `session/load`ed; `session/new` leaves a session folder + DB row (purge probe sessions).
7. `currentModelId` is the user's default, not Auto → pass `--model auto` explicitly; read a session's model from
   `selectedModel`/`model_change`, never from replies.
8. ACP CLI shuts down cleanly on stdin EOF / broken pipe (ending attached shells, keeping detached ones); a hard kill
   leaks attached shells → close stdin, wait 3 s, kill copilot.exe only; **no kill-on-close job** for ACP; never
   tree-kill ACP. Classic Stop = tree kill.
9. `-p` cannot ask permission; deny rules are case-sensitive word prefixes (`git -C x push` passes `shell(git push)`);
   over ACP a compound runs unasked if one segment is allowed → strip shell allows on ACP and decide per part; Scoped
   only on ACP. A denied tool call ends the ACP turn with an empty reply.
10. Ephemeral events (`*_delta`, `partial_result`) are stdout-only; others share `id` with events.jsonl → dedupe by id.
    ACP live output must come from `session/update` (`tool_call_update` content is cumulative).
11. `inuse.<pid>.lock` appears seconds after start; validate pid start time and image (PID reuse, node-hosted CLI).
12. `session-store.db` rows appear when a process ends (ACP: at process exit); `turn_index` ≠ n-th user.message.
13. Keep `subagent.failed` in the event filter. `workspace.yaml` names may be YAML block scalars.
14. harness-ask must return within 255 s (agent shell waits 270 s; 5-min prompt cache) and park the question instead of
    re-asking.

**Windows / WebView2 / Tauri**
15. Toolchain: MSVC by default. With the optional gnullvm + llvm-mingw toolchain: **lib crate-type `rlib` only**
    (cdylib exceeds lld's 65,535 exports; `-gnu` crashed tauri's build script) and ship `libunwind.dll`. The setup stub
    is always linked with a static CRT.
16. **Webview-creating commands must be `async`** (sync deadlocks); connector reads that need a hidden webview create
    it on the main thread and wait from the blocking pool.
17. **All processes sharing a WebView2 data folder must use identical browser arguments** (else the second fails
    silently / 0x8007139F) — the OS SSO flag is appended in every app process; setup windows use their own per-pid
    profile; tests pair `SH_HOME` with `WEBVIEW2_USER_DATA_FOLDER`.
18. Create the main window hidden, theme the caption, then show; set the dark flag via `set_theme`, not raw DWM.
19. External close: WM_CLOSE only to class "Tauri Window", never "Tao Thread Event Target"; never kill.
20. Running exe/DLLs can't be overwritten but can be renamed → `.old-<stamp>` and rollback; detect "in use" by failed
    exclusive open (path-form-independent); use long paths (`GetLongPathNameW`); always park `harness-ask.exe`.
21. Classic turns write stdout to a **file** so they survive an app exit; ACP turns die with the app.
22. Toasts for an unpackaged app need a registered AUMID; keep toast objects alive for `Activated`.
23. A hidden WebView2 stalls lazy lists → read pages in an off-screen visible window; report via a sentinel navigation.
24. Never let background saves re-create a deleted workspace folder.
25. Secrets never on a command line or in logs: curl headers via stdin (`-H @-`), connector secrets via the child's
    environment (`SH_SECRET_<NAME>`) or curl stdin only, redaction of every current secret value in logs, `CredReadW` only (no `cmdkey`),
    update token only to the configured GitHub host over HTTPS.
26. Connector budgets nest (child sees `SH_BUDGET_S` < backend `budgetSeconds` < UI `budgetSeconds + 5 s`, one source of
    truth: the definition); kill the whole child tree (Job Object) at the budget; join pipe readers with a cap.
27. Release builds are not byte-reproducible; `npx tauri icon` regenerates icons (icns order varies).
28. Behind a TLS-inspecting proxy npm needs `NODE_OPTIONS=--use-system-ca`.

**Additional measured facts (numbered on to keep 1–28 stable)**
29. Models follow the engine rule only when it is explicit: "prefer sync" made agents block on `mode:"sync"`;
    "background, never sync" worked; a soft "ask what else to do" was ignored, the explicit "Before you WAIT … ALWAYS
    first ask … `harness-ask …`" was followed; `read_agent` slices must be stated as a hard cap ("≤30 s slices" gave
    30/60/60) and "A `read_agent` that times out only means the agent is still running: … never end your turn to wait for it." is required.
    Keep the rule texts of §6.8 verbatim.
30. The `-p` first turn of a new session writes a **same-model** `session.model_change` (e.g. low→low, long_context)
    before the first `user.message` — a CLI quirk, not a switch; model-change detection must compare model ids
    (`session_model` does), never react to the event's presence.
31. `events.jsonl` holds **no per-request usage event**; per-request model/time/effort/cost exists only in
    `session-store.db assistant_usage_events` (read by `sessiondb.rs`, read-only).
32. Never block the window-close path on Core's lock: the UI's `onCloseRequested` wait is bounded (2 s) and the backend
    destroys an idle window if the UI has not acked (`close_ack`) within 5 s (`lib.rs CLOSE_GRACE`).
33. Over ACP `--no-ask-user` changes nothing; with no shell allow rules the CLI sends the whole compound text as ONE
    `session/request_permission` (`rawInput.command` + `rawInput.commands=[text]`) — the app must split it itself.

---------------------------------------------------------------------------------------------------------------

## Appendix Q — open questions / verify in the build

- Exact `NEVER_ALWAYS` list (~160 names) and `GIT_BUILTINS` / runner command tables: §5.3/§5.4 give the classes and
  required members; the build completes them and pins them with tests.
- Whether ACP turns on "Model default" effort run at the session's effort or the process default (not measured).
- `shell(git -)` catching every `git -<x>` spelling on Classic is inferred, not measured.
- `auth:"browser"` credentialed `fetch` from the hidden view: verify per site that cookies are sent (SameSite rules);
  otherwise fall back to `html-table` extraction of the rendered page (04 §3.2).

## Appendix R — Removed from the CCMC baseline architecture

Simple Harness is derived from CCMC 2.5.1. The following CCMC architecture elements are **not** part of Simple Harness
(organisation-specific integrations and their plumbing). Each has a generic replacement where one is listed.

| Removed (CCMC 2.5.1) | Replacement in Simple Harness |
|---|---|
| Python ≥ 3.11 as a core prerequisite; `providers\*.py` (`mail_provider`, `mail_match`, `teams_provider`, `context_provider`, `other_provider`, `skill_list`, `views_provider`, `search_provider`, `session_purge`, `memory_provider`); `py_cmd`; `pymissing.rs`; Doctor `python`/`pydeps` core checks | Rust ports (§7.4); generic connector runtime (§7); Python optional (§1.6, §9.6) |
| `provrt.rs` provider runtime (budgets per command name: 85/120/600 s) | `connectors\` module; budget from each definition's `budgetSeconds` (§7.2) |
| Outlook classic COM email (`outlook-inbox-ops` `_com`, pywin32, starting Outlook, distribution-list resolution, `internalDomains`, `mailFolders`, `mailDays`, `mailNoise`, `.msg` export/download, EntryID links, mail ledger/index/DL/recipient caches, mail lock) | Custom email hook (04 §4.1), `item:` links, generic triage ledger and noise rules |
| Microsoft Teams via Power Automate (`teams-chat-ops`, `power-automate-ops`, "Set up Teams" job `teams_setup.rs`, Teams directory, photo flow, SAS callback URL, `teams-setup` event, `msteams:` scheme) | Custom text messaging hook (04 §4.2) |
| Jira connector (`jira-issue-ops`, `jiraBase`, `jiraProjects`, status chips, issue PDF download, Jira lock and Jira nav-strip CSS, Report issue to a Jira project, Jira token card/Doctor row) | Custom list hooks (04 §4.3/§4.4); generic `lockPaneToItemUrl` / `hideSiteChromeCss` (§10.1); optional `reportIssueUrl` |
| Confluence (`confluenceBase`, nav strip, custom-connector source, update fallback via a landing page with a Bearer token, token card/Doctor row) | Custom list via web URL (04 §4.3); updates only from `updateUrl` (§9.7) |
| memory-management (Active tasks, Future plans, memory map / items views, Tracked badge, work-item tracking instruction, `memoryHome`, `{entryId}` and memory tokens, "Processed" derivation) | none (work types cover lists; triage ledger covers "processed") |
| Starter kit (`kit\` snapshot, KIT.json, core/optional kit skills, `detokenize.py`, `deps.py`, Artifactory pip mirror, `credentials.py` credentials engine, bundled Python installer, bundled Copilot CLI / Full package, Lite package, Install/Update from kit, kit staging) | One zip package, no bundled components (§9.1); skills hub installs from folder/zip only (§9.10) |
| Accounts for Jira, Confluence, GitHub PAT automation, Windows password (latch), Outlook report-only card, `cmdkey` fallback | Copilot CLI sign-in card + Connector secrets (§9.8), `CredReadW` only (§8.7) |
| Organisation profile (`profiles\wse.json`, project keys, organisation triage labels, skill-builder note), organisation URLs/hosts, default `internalDomains`, `updateRepo`/`updateApi`/`updatePage` defaults | Neutral `profiles\example.json` (§8.8), `updateUrl` empty by default |
| gnullvm + llvm-mingw as the required toolchain | MSVC default; gnullvm optional (§1.1) |
| Engine-rule paragraph citing `[✉ subject](mail:EntryID)` and the hard-coded Python-first "Tools" paragraph | `item:` paragraph; optional "Insert recommended rules" snippet (§6.8) |
| Instruction categories `email, teams, jira, memory, plan, workspace, other` and tokens `{sender} {subject} {entryId} {teamsId} {team}` | Built-ins `blank, repo, other` + one per work type; `{type}` and `{field.<name>}` tokens (§6.9) |
| Legacy migrations (§8.9 of the baseline) and dead code (`retired.rs`, `get_state`/`save_state` stubs, pywebview `quit` path) | none |
| Session source `hello-copilot`; `sessionHideNames` entry for the old product prefix | generic sources (§4.3) |

## Appendix S — Removed `call` sub-commands

Not implemented in Simple Harness; the right-hand column names the generic replacement, if any.

| Removed sub-command (CCMC 2.5.1) | Replacement |
|---|---|
| `mail_list{refresh?, refreshDls?}` | `work_read{typeId}` |
| `mail_get{entryId}` | `work_get_item{typeId, itemId}` |
| `mail_get_copy{dir,subject}`, `mail_export{entryId,dest}` (.msg) | none (`work_attachment` for attachments) |
| `mail_attachment{entryId|msgPath, index, dest}` | `work_attachment{typeId, itemId, attId, dest?}` |
| `mail_mark{msgId,disposition,ref}` | `triage_set{typeId, itemId, label, ref?}` |
| `mail_noise{msgId,value}` | `noise_set{typeId, itemId, value}` |
| `provider{name: jira|jira_issue}` | `work_read` / `work_get_item` of a list work type |
| `provider{name: tasks|plans|task_detail}`, `views{view: memory-map|memory-items}` | none |
| `provider{name: repos|repo_status}` | `repos` / `repo_status` (renamed, unchanged behaviour) |
| `teams_directory`, `teams_rebuild` | `work_directory{typeId}` |
| `teams_photos{ids}`, `teams_photos_reset` | `work_photo{typeId, userId}` |
| `teams_read{convs, top}` | `work_conversations` + `work_messages{typeId, convs, last}` |
| `teams_setup_start/cancel/status` | none |
| `other_probe{spec}` / `other_read{spec}` | `myitems_probe` / `myitems_read` (renamed); skill/command lists → `cli` work types |
| `skilllist_suggest` | `work_find_it` |
| `skills_install` (install from kit), Doctor fixes `python`, `pydeps`, `skills`, `teams-setup`, `cred:<target>` | `skills_source_install` (folder/zip) only |
| `setup` actions `components`, `later {teams}`, `accounts_auto`, `accounts_store`, `accounts_cancel`, `accounts_jobs`, `fix {python|pydeps|skills}`; install args `python, skills, overwrite, pydeps, teamsLater` | `secrets_set/remove/test`, `profile_inspect/apply`, `work_types_test/save`, `secrets_list` (§9.4) |
| `set_config` keys `jiraProjects, memoryHome, updateRepo, mailDays, confluenceBase` | `set_config` keys `repoRoots, updateUrl, pythonExe, defaultPolicy` |
| `get_state` / `save_state` (legacy stubs) | none |
| `open_external` schemes `msteams:`, `ms-outlook:` | none (`http`/`https`, `mailto:` and paths only) |
| event kind `teams-setup` | `work-updated`, `work-health`, `work-types` |
