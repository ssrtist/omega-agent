# Simple Harness — Implementation Plan (`PLAN.md`)

> Derived from `build-specs/KICKOFF.md`, `build-specs/spec/README.md`, and specifications `01`–`04`.
> **Source-of-truth precedence:** `04-CONNECTOR-HOOKS.md` (connector/work-type/hook/secret/runtime) → `03-ARCHITECTURE.md` (engine/IPC/persistence) → `02-UI-DESIGN-AND-FLOWS.md` (UI layout/tokens/labels) → `01-FEATURE-LIST.md` (acceptance checklist).

## Environment Readiness (Verified on BLACKAMD)

| Requirement | Status | Detected Version / Location |
|---|---|---|
| Windows 10/11 x64 | Ready | Windows 11 (`10.0.26200.0`) |
| WebView2 Evergreen Runtime | Ready | `158.0.4370.61` |
| Rust stable (MSVC toolchain) | Ready | `rustc 1.95.0` / `cargo 1.95.0` (`stable-x86_64-pc-windows-msvc`) |
| Visual Studio C++ Build Tools | Ready | Visual Studio 2022 + 2019 installed |
| Node.js LTS + npm | Ready | Node `v24.11.0`, npm `11.12.1` |
| GitHub Copilot CLI (`>= 1.0.80`) | Ready | `1.0.103` (`copilot.exe` on PATH) |
| Git | Ready | `2.46.2.windows.1` |

## Guardrails & Engineering Rules

1. **Build only the spec**: never implement Appendix X1 (superseded), X2 (planned/not built), or X4 (removed from CCMC baseline). Zero vendor-specific integrations (no Outlook, Teams, Jira, Gmail, Slack, Confluence).
2. **Secrets hygiene**: never store or log secrets in code, config, tests, profiles, or commits. Connector secrets live exclusively in Windows Credential Manager (`SimpleHarness:<typeId>:<name>`) and display only as SHA-256 fingerprints.
3. **Microcopy discipline**: exact strings from `02-UI-DESIGN-AND-FLOWS.md` — sentence case, Unicode `…` for ellipses, **zero user-visible em dashes** (enforced by automated test `PRD-13`).
4. **Respect `03 §12` hard-won constraints**: Copilot CLI process/signal behavior, fail-closed PowerShell parsing, and WebView2 child-bounds / modal z-order rules.
5. **Judge the artifact, not a proxy**: every milestone ends with named tests (`AREA-NN` / `CT-NN`), real execution checks (live Copilot CLI & Playwright over WebView2 CDP), ticking completed IDs below, and a milestone commit.

## Milestones Overview

| Milestone | Focus | 01 Feature IDs | 04 §9 Tests | Status |
|---|---|---:|---:|---|
| **M1** | Skeleton, IPC, Window Shell, Themes & Test Harness | 71 | 0 | Pending |
| **M2** | Project Folders, Sessions Core, Classic Engine, Conversation View, Composer & Queue/Steer/Stop | 90 | 0 | Pending |
| **M3** | ACP Engine, Warm Pool, Permissions Engine, `harness-ask`, Inbox, Relays & Sub-agents | 53 | 0 | Pending |
| **M4** | Context Gauge, Cache Chip, Credits, Hand-off, Large Sessions, Attention Center & Notifications | 19 | 0 | Pending |
| **M5** | Right Pane (Artifacts / Steps / Help), Embedded Browser, Viewers & Links | 24 | 0 | Pending |
| **M6** | Terminals (ConPTY) & Terminal Chat | 16 | 0 | Pending |
| **M7** | Connector Runtime Foundation, Built-in Work Types, CLI Adapter, CLI List, Editor & Secrets | 36 | 40 | Pending |
| **M8** | Web Adapter, Web List, Email & Messaging Kinds (`cli` & `web`), Work Cache, New-Item Notifications, Triage & `item:` Links | 28 | 71 | Pending |
| **M9** | Automations, Send To, Instructions & Engine Rule, Skills Hub, Custom Agents, Profiles, Settings & Palette | 57 | 2 | Pending |
| **M10** | Accounts, Doctor, Updates, Setup Wizard, Install/Uninstall, Backup/Restore, Packaging & Final Audit | 25 | 1 | Pending |
| **Total** | **Complete Simple Harness** | **419** | **114** | **0 / 533 done** |

---

## Milestone 1 — Skeleton, IPC, Window Shell, Themes & Test Harness

**Goal:** Initialize the repository (`C:\working\projects\agent-omega`), scaffold the Tauri 2 Rust core (`harness.exe`, `harness-ask.exe`, `harness-setup.exe` crate layout) + Svelte 5 / Vite / TypeScript UI on WebView2, implement the single `call(cmd, args)` blocking IPC dispatcher with per-command budgets and `sh` event channel, implement `config.json` / `global.json` / `workspace.json` load/save, navigation guard, close watchdog, single-instance lock, window shell (native frame, launch splash, Quick Access row, ribbon tabs, File menu, 3-pane layout with splitters, Simple/Power layout toggle, responsive breakpoints, tab strip, status bar), all 4 themes + design tokens + accessibility foundations + zero-em-dash UI guard, and the 3-tier test harness (`cargo test`, `node --test`, Playwright over WebView2 CDP).

- **01 Feature IDs (71):** `PRD-01`..`PRD-14`, `WIN-01`..`WIN-16`, `TAB-01`..`TAB-09`, `SB-01`..`SB-04`, `RIB-01`..`RIB-11`, `FIL-01`, `THM-01`..`THM-07`, `A11Y-01`..`A11Y-07`, `LIM-01`, `LIM-17`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §1–§3 (L28–L499), §8.1–§8.5 (L1408–L1525), §10.4–§10.6 (L1935–L1966), §11–§12 (L1967–L2082)
  - `02-UI-DESIGN-AND-FLOWS.md` §0–§2 (L13–L446), §4–§5 (L1025–L1399), §8–§9 (L1843–L2037)
  - `01-FEATURE-LIST.md` §1–§4 (L78–L200), §32 (`LIM-01`, `LIM-17`)
- **Exit checks (automated):** `cargo test` for `PRD-01..14` (config merge, navigation guard, no-em-dash check, `call()` budget/error envelope, window state persistence); `node --test` for command registry, Simple/Power visibility, theme tokens, breakpoints, tab strip & status bar logic; Playwright CDP E2E proving window launch, 3 panes + splitters, Ctrl+B / Ctrl+Alt+B / Alt+1..3, all 4 themes, and clean exit (`WIN-01..16`, `THM-01..07`, `A11Y-01..07`).
- **Exit check (manual):** Launch `harness.exe`, confirm native Windows frame + "SH" tile + 3 panes at 300/480 px, switch Simple↔Power and all 4 themes (Light/Dark/High Contrast/System), drag splitters, and verify zero em dashes and clean shutdown.

## Milestone 2 — Project Folders, Sessions Core, Classic Engine, Conversation View, Composer & Queue/Steer/Stop

**Goal:** Implement project folder management & CLI arguments (`harness.exe <folder>`), read-only Sessions list from `~\.copilot\session-state` (grouping, filtering, pinning, rename, archive/delete, live badges), New Session flow with discovered models (`auto` default), effort & context selectors, Classic engine (`copilot -p --output-format json`), turn persistence, stuck-"Working" repair, 5-min stall warning, Classic idle-cutoff auto-continue, transient network-error recovery, recovered sub-agent reports, Conversation view (turn cards, markdown, tool calls, diffs, copy/jump), Composer (attachments, slash commands, voice input, `!` PowerShell runner), Queue / Steer / Stop, Undo bar, in-app toasts, and Error cards/catalogue.

- **01 Feature IDs (90):** `PRJ-01`..`PRJ-10`, `SES-01`..`SES-14`, `NEW-01`..`NEW-09`, `ENG-01`, `ENG-03`, `ENG-13`..`ENG-23`, `CNV-01`..`CNV-15`, `CMP-01`..`CMP-15`, `QUE-01`..`QUE-07`, `TST-01`, `ERR-01`..`ERR-02`, `UND-01`..`UND-02`, `LIM-08`, `LIM-13`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §4.1–§4.3 (L500–L610), §4.5–§4.8 (L664–L761), §10.2 (`!` PowerShell, L1881–L1912)
  - `02-UI-DESIGN-AND-FLOWS.md` §2 (Sessions/Conversation/Composer), §3 (New session, Folder manager), §6 (turn states & flows, L1400–L1702)
  - `01-FEATURE-LIST.md` §5–§7 (L201–L251), §8.1 (`ENG-01, 03, 13..23`), §9–§11 (L300–L351), §24 (`TST-01`, `ERR-01..02`), §25 (`UND-01..02`), §32 (`LIM-08`, `LIM-13`)
- **Exit checks (automated):** `cargo test` for session-state scanner, Classic `copilot -p` arg builder & JSON stream parser, stall/stuck-working repair, `!` PowerShell execution, and error catalogue regex matching; `node --test` for conversation rendering, composer state, queue/steer/stop transitions, and Undo; live Copilot CLI integration + Playwright E2E running a real Classic turn end-to-end and verifying streamed response, queue, stop, and session list refresh.
- **Exit check (manual):** Open a project folder, start a new Classic session on `auto`, run a prompt, queue a second prompt, test `! git status`, stop a running turn, and verify session reload from `~\.copilot\session-state`.

## Milestone 3 — ACP Engine, Warm Pool, Permissions Engine, `harness-ask`, Inbox, Relays & Sub-agents

**Goal:** Implement the ACP engine (`copilot --acp`, JSON-RPC 2.0 over stdio), engine routing rule (Scoped → ACP; first & model-change turns → Classic for long context), ACP process key, warm pool cap (default 8, 1–64), orphan sweep (`~\.simple-harness\acp\<pid>.json`), and cancel semantics. Build the fail-closed PowerShell permissions parser (`shellperm.rs`, completed & test-pinned `NEVER_ALWAYS` + `GIT_BUILTINS` / runner tables), `permask` broker, permission cards, and JSONL audit log. Build `harness-ask.exe` + `<ws>\.simple-harness\asks\` file exchange + read-only ` ```harness-question ` fallback, cooperative inbox, detached relays, and sub-agent tracking/model routing.

- **01 Feature IDs (53):** `ENG-02`, `ENG-04`..`ENG-12`, `PRM-01`..`PRM-13`, `ASK-01`..`ASK-13`, `INB-01`..`INB-02`, `RLY-01`..`RLY-05`, `SUB-01`..`SUB-05`, `LIM-05`..`LIM-07`, `LIM-09`..`LIM-10`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §4.4 (L611–L663), §4.7 (L696–L727), §5 (L815–L970), §6.1–§6.7 (L971–L1080), §12 (hard-won constraints)
  - `02-UI-DESIGN-AND-FLOWS.md` §3 (permission & question cards, inbox, relay/sub-agent indicators), §6 (ACP & permission flows)
  - `01-FEATURE-LIST.md` §8.1 (`ENG-02, 04..12`), §8.2 (`PRM-01..13`), §12 (`ASK-01..13`, `INB-01..02`, `RLY-01..05`), §13 (`SUB-01..05`), §32 (`LIM-05..07, 09, 10`)
- **Exit checks (automated):** `cargo test` covering `shellperm.rs` fail-closed parsing (`git -C x push`, compound `;`, `NEVER_ALWAYS`, `GIT_BUILTINS`, and verifying `shell(git -)` on Classic per Open Question #11), `permask` broker timeout/cancel/audit, ACP JSON-RPC framing + warm-pool eviction + orphan sweep, `harness-ask.exe` round-trip & fallback parser, inbox & relay files; live ACP integration + Playwright E2E exercising a Scoped permission card (Allow once / Always / Deny) and a `harness-ask` question card.
- **Exit check (manual):** Start a Scoped ACP session, trigger a shell permission card and approve it, run `harness-ask` from an agent turn and answer from the UI, verify sub-agent chips and warm ACP cleanup on tab close.

## Milestone 4 — Context Gauge, Cache Chip, Credits, Hand-off, Large Sessions, Attention Center & Notifications

**Goal:** Implement context usage gauge, prompt-cache chip, credits readout, and UI-orchestrated session hand-off; windowed tail loading & "Load earlier" for large sessions; Attention Center drawer (`Ctrl+J`, filter pills, jump-to-next attention item); Windows WinRT toast notifications (`SimpleHarness.App` AUMID in HKCU); and user guidance surfaces (startup hint cards, 6-step Start here checklist, What's new modal, dotted-underline plain-language terms, and Finish setup banner).

- **01 Feature IDs (19):** `CTX-01`..`CTX-05`, `CRD-01`, `LRG-01`..`LRG-03`, `ATT-01`..`ATT-03`, `NTF-01`, `HNT-01`, `STH-01`, `WNW-01`, `TRMS-01`, `FIN-01`, `LIM-12`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §4.9–§4.10 (L762–L814), §10.3 (`notify.rs`, L1913–L1934)
  - `02-UI-DESIGN-AND-FLOWS.md` §2 (status/header chips, Attention drawer), §3 (Start here, What's new, Hand-off), §6 (hand-off & attention flows)
  - `01-FEATURE-LIST.md` §14 (`CTX-01..05`, `CRD-01`), §15 (`LRG-01..03`), §24 (`ATT-01..03`, `NTF-01`, `HNT-01`, `STH-01`, `WNW-01`, `TRMS-01`, `FIN-01`), §32 (`LIM-12`)
- **Exit checks (automated):** `cargo test` for large `events.jsonl` tail-window reader, context/cache/credits parser, and AUMID HKCU registration; `node --test` for hand-off prompt assembly, Attention Center grouping/jump order, Start here progress, and What's new gating; Playwright E2E testing `Ctrl+J` Attention Center drawer, large-session "Load earlier", and Start here / What's new UI.
- **Exit check (manual):** Open a multi-turn session, inspect context gauge + cache chip + credits, trigger Hand-off to a new session, background the window to confirm a Windows toast fires, and press `Ctrl+J` to jump via Attention Center.

## Milestone 5 — Right Pane (Artifacts / Steps / Help), Embedded Browser, Viewers & Links

**Goal:** Implement the Right pane (`Artifacts`, `Steps`, `Help` tabs, routing, artifact history/pinning/open/reveal/download), embedded child WebView2 browser (`embed.rs`, Tauri unstable child webview with geometry sync & hide-on-resize/modal), item viewer framework (EMV safe HTML viewer, actions, Save as text `.txt`, attachments bar), file & folder viewers (syntax/markdown/CSV/image/PDF/folder browser), and link interception (`http(s)`, local file paths, `session:`, download handling).

- **01 Feature IDs (24):** `RPN-01`..`RPN-08`, `BRW-01`..`BRW-03`, `EMV-01`..`EMV-04`, `FVW-01`..`FVW-03`, `LNK-01`..`LNK-05`, `LIM-15`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §10.1 (`embed.rs`, L1835–L1880), §12 (WebView2 child bounds & modal z-order constraints)
  - `02-UI-DESIGN-AND-FLOWS.md` §2 (Right pane, L360–L446), §3 (Viewers, Folder manager, L840–L920), §5–§6
  - `01-FEATURE-LIST.md` §16 (`RPN-01..08`, `BRW-01..03`, `EMV-01..04`, `FVW-01..03`), §17 (`LNK-01..05`), §32 (`LIM-15`)
- **Exit checks (automated):** `cargo test` for file/folder previewers, link classifier, download path safety, and child webview bounds math; `node --test` for right-pane tab routing, Steps live stream rendering, artifact deck & pinning; Playwright E2E opening markdown/CSV/image files, clicking links from conversation into right pane, and verifying embedded webview hides cleanly when opening a modal or dragging splitters.
- **Exit check (manual):** Click a file path and a web URL in a conversation; verify file preview, embedded browser navigation, splitter drag without webview clipping/overlap, Steps tab live output on an ACP turn, and Help tab rendering.

## Milestone 6 — Terminals (ConPTY) & Terminal Chat

**Goal:** Implement integrated ConPTY terminal tabs (`pty.rs`, xterm.js, `pwsh`/`cmd`/`copilot`, resize, copy/paste, layout-key passthrough `Alt+1..3`, fresh-shell restore on relaunch) and Terminal Chat (inline AI command helper bar in terminal tabs with model picker, generate/insert/run, and prompt history).

- **01 Feature IDs (16):** `TRM-01`..`TRM-08`, `TCH-01`..`TCH-07`, `LIM-14`
- **04 §9 Conformance Tests (0):** None
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §10.2 (`pty.rs`, L1881–L1912)
  - `02-UI-DESIGN-AND-FLOWS.md` §3 (Terminal & Terminal Chat wireframes, L820–L845), §6 (Terminal Chat flow)
  - `01-FEATURE-LIST.md` §18 (`TRM-01..08`, `TCH-01..07`), §32 (`LIM-14`)
- **Exit checks (automated):** `cargo test` for ConPTY spawn/write/read/resize/clean-kill (no orphan `pwsh.exe`); `node --test` for Terminal Chat state & command extraction; Playwright E2E opening a terminal tab, executing `echo ok`, verifying output and `Alt+1..3` passthrough, and testing Terminal Chat insert.
- **Exit check (manual):** Open a PowerShell terminal tab, run interactive commands, resize the window, invoke Terminal Chat to suggest & insert a command, and restart the app to verify the terminal tab restores as a fresh shell.

## Milestone 7 — Connector Runtime Foundation, Built-in Work Types, CLI Adapter, CLI List, Editor & Secrets

**Goal:** Implement Work mode in the left pane (accordion, refresh timers, single-flight "still reading…", backoff, last-good dimming, `⊘ Unavailable` error cards, default filters), built-in `Git repos` (`GIT-01`) and `My items` (`MYI-01..07`), work-type definition schema & validator (`connectors::defs`, schemaVersion gate, trust/approval hash), `cli` source adapter (sanitised env allowlist/denylist, process-tree kill on budget, exit-code mapping, templating, `.cmd` guard, secret injection via `SH_SECRET_*`, leak redaction, structured logging & 14-day log pruning, temp cleanup, concurrency cap 4), CLI list hook kind (`HOOK-CLI-01..05` incl. "Find it for me"), Settings ▸ Connectors editor + Add work type dialog, Windows Credential Manager secrets (`SimpleHarness:<typeId>:<name>`, fingerprints only, `ACC-08`/`ACC-09`), Doctor connector rows, item snapshot folders, and the generic CLI reference stub + all 40 M7 conformance tests.

- **01 Feature IDs (36):** `WRK-01`..`WRK-05`, `WRK-07`, `WRK-09`, `GIT-01`, `MYI-01`..`MYI-02`, `MYI-04`..`MYI-07`, `HOOK-CLI-01`..`HOOK-CLI-05`, `HOOK-GEN-01`..`HOOK-GEN-08`, `HOOK-GEN-10`..`HOOK-GEN-12`, `ACC-08`..`ACC-09`, `LIM-20`, `LIM-22`..`LIM-24`
- **04 §9 Conformance Tests (40):** `CT-01`..`CT-26`, `CT-28`..`CT-31`, `CT-33`, `CT-35`, `CL-01`..`CL-08`
- **Spec sections to read:**
  - `04-CONNECTOR-HOOKS.md` §1–§2 (L34–L403), §3.1 (L406–L569), §4.4 (L1001–L1047), §5.1, §5.8–§5.12 (L1050–L1077, L1251–L1317), §6.1–§6.13 (L1318–L1511), §7.1–§7.2, §7.6, §7.10–§7.18 (L1536–L1569, L1653–L1671, L1753–L1978), §8.1–§8.4, §8.8 (L1979–L2043, L2094–L2109), §9.1–§9.2, §9.4 (`CT-*`, `CL-*`), Appendix A (L2400–L2538)
  - `03-ARCHITECTURE.md` §7 (L1228–L1407), §8.7 (L1538–L1548)
  - `02-UI-DESIGN-AND-FLOWS.md` §3 (Connectors editor, Add work type, Add to My items, Accounts)
  - `01-FEATURE-LIST.md` §19.1 (`WRK-01..05, 07, 09`), §19.2–§19.3 (`GIT-01`, `MYI-01..07`), §19.7 (`HOOK-CLI-01..05`), §19.8 (`HOOK-GEN-01..08, 10..12`), §28 (`ACC-08`, `ACC-09`), §32 (`LIM-20, 22..24`)
- **Exit checks (automated):** All 32 `CT-*` (`CT-01..26, 28..31, 33, 35`) and 8 `CL-01..08` conformance tests automated against the reference CLI echo stub (`cargo test` + Playwright E2E), plus tests for `GIT-01`, `MYI-01..07`, Credential Manager round-trip with zero plaintext leaks, Undo-remove restoring secrets within 10 s, and elevated-app refusal (`CT-28`).
- **Exit check (manual):** Add a CLI list work type via the Add work type dialog, store a secret in Settings ▸ Accounts (verify fingerprint only), refresh in Work mode, test ▶ item snapshot creation, and verify redaction in connector logs.

## Milestone 8 — Web Adapter, Web List, Email & Messaging Kinds (`cli` & `web`), Work Cache, New-Item Notifications, Triage & `item:` Links

**Goal:** Implement the `web` source adapter (direct HTTP + `auth: none | header | browser` via WebView2 in-page `fetch` with `credentials: "include"` and `html-table` fallback, JSONPath subset, CSV/JSON/HTML extraction, per-verb web requests for email & messaging), Web list kind (`HOOK-WEB-01..05`, 500-row cap, lazy-scroll), Custom email kind (`HOOK-EM-01..06`, `list`/`get`/`attachment`, strict HTML sanitisation, Save as text `.txt`), Custom text messaging kind (`HOOK-MS-01..06`, `conversations`/`messages`/`directory`/`photo`, watch picker `maxWatched=50`, seen watermarks), DPAPI-encrypted work cache (`~\.simple-harness\cache\work\<typeId>\`, `cacheDays=30`, `cacheMaxMB=200`, offline reading with "Cached <time>", Clear cache per type/global), new-item Windows toasts (`notify` `off`/`unread`/`all`, `notifyFilter`, 5-min rate limit, master switch, Attention Center **Work / NEW WORK ITEMS**), triage ledger (`WRK-11`, 90d/30d pruning), `item:<typeId>/<itemId>` links (`WRK-12`, `CT-32`), and the reference web stub server + all 71 M8 conformance tests.

- **01 Feature IDs (28):** `WRK-11`..`WRK-12`, `HOOK-WEB-01`..`HOOK-WEB-05`, `HOOK-EM-01`..`HOOK-EM-06`, `HOOK-MS-01`..`HOOK-MS-06`, `HOOK-GEN-13`..`HOOK-GEN-18`, `LIM-19`, `LIM-21`, `LIM-25`
- **04 §9 Conformance Tests (71):** `CT-32`, `WB-01`..`WB-18`, `EM-01`..`EM-20`, `MS-01`..`MS-14`, `NT-01`..`NT-09`, `WC-01`..`WC-07`, `WC-09`..`WC-10`
- **Spec sections to read:**
  - `04-CONNECTOR-HOOKS.md` §3.2–§3.4 (L570–L776), §4.1–§4.3 (L783–L1000), §5.2–§5.7 (L1078–L1250), §6.8.2 & §6.14 (L1410–L1447, L1512–L1535), §7.3–§7.5, §7.7, §7.9 (L1570–L1652, L1672–L1711, L1740–L1752), §8.5–§8.7 (L2044–L2093), §9.3–§9.4 (`CT-32`, `WB-*`, `EM-*`, `MS-*`, `NT-*`, `WC-01..07, 09..10`)
  - `03-ARCHITECTURE.md` §7.2–§7.3 (L1258–L1350), §8.1 (work cache layout)
  - `01-FEATURE-LIST.md` §19.1 (`WRK-11`, `WRK-12`), §19.4–§19.6 (`HOOK-EM-01..06`, `HOOK-MS-01..06`, `HOOK-WEB-01..05`), §19.8 (`HOOK-GEN-13..18`), §32 (`LIM-19, 21, 25`)
- **Exit checks (automated):** All 71 conformance tests automated against the reference web stub server & CLI stub (`CT-32`, `WB-01..18`, `EM-01..20`, `MS-01..14`, `NT-01..09`, `WC-01..07, WC-09..10`), verifying DPAPI encryption at rest (no plaintext subject/body on disk), HTML sanitisation XSS strips, browser-auth cookie fetch + `html-table` fallback, triage ledger retention, and `item:` link opening.
- **Exit check (manual):** Connect local stub email, messaging, and web-list work types; open an email and verify offline reopen from DPAPI cache; trigger a new unread item while app is unfocused to verify Windows toast + Attention Center **Work** group; triage an item and open an `item:<typeId>/<itemId>` link.

## Milestone 9 — Automations, Send To, Instructions & Engine Rule, Skills Hub, Custom Agents, Profiles, Settings & Palette

**Goal:** Implement Automations dialog (scheduled/manual/chained prompts, run history), Send to (`SND-01`), Standing & startup instructions + per-type instruction tokens (`CT-34`) + built-in engine rule written to `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` (`INS-*`, `RUL-*`), Skills hub & Custom agents (`SKL-01..07`, `AGT-01`), Profiles export/import with diff preview and disabled/Needs-review trust gate for imported connectors (`PRF-01..05`, `HOOK-GEN-09`, `CT-27`), full Settings tab (`SET-01..11`) with instant save, "applies on next launch" badges, and live Settings search, Command palette ("Go to…", `PAL-01..05`), and Help ▸ Keyboard shortcuts view + complete key table (`KEY-01`, `KEY-02`).

- **01 Feature IDs (57):** `AUT-01`..`AUT-11`, `SND-01`, `INS-01`..`INS-04`, `INS-06`..`INS-08`, `RUL-01`..`RUL-04`, `SKL-01`..`SKL-07`, `AGT-01`, `PRF-01`..`PRF-05`, `HOOK-GEN-09`, `SET-01`..`SET-11`, `PAL-01`..`PAL-05`, `KEY-01`..`KEY-02`, `LIM-11`, `LIM-16`
- **04 §9 Conformance Tests (2):** `CT-27`, `CT-34`
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §6.8–§6.9 (L1081–L1227), §8.8 (Profile JSON, L1549–L1576), §9.10 (Skills hub, L1816–L1832)
  - `04-CONNECTOR-HOOKS.md` §7.8 (L1712–L1739), §7.13 (L1811–L1821), §9.4 (`CT-27`, `CT-34`)
  - `02-UI-DESIGN-AND-FLOWS.md` §3 (Automations, Instructions, Skills, Profile import diff, Settings, Palette), §7 (Keyboard map & command registry, L1703–L1842)
  - `01-FEATURE-LIST.md` §3.4 (`PAL-01..05`), §20–§23 (`AUT-01..11`, `SND-01`, `INS-*`, `RUL-*`, `SKL-*`, `AGT-01`, `PRF-*`), §19.8 (`HOOK-GEN-09`), §26 (`SET-01..11`), §31 (`KEY-01`, `KEY-02`), §32 (`LIM-11`, `LIM-16`)
- **Exit checks (automated):** `cargo test` for engine-rule file generation, profile export/import (confirming zero secrets exported & `CT-27` disabled/Needs-review gate), instruction token expansion (`CT-34`), and skills install; `node --test` for Automations scheduler/chains, Settings search, Command palette fuzzy match, and complete `KEY-02` keybinding table; Playwright E2E exercising Profile import diff dialog, Settings search, Command palette, and Keyboard shortcuts view.
- **Exit check (manual):** Create and run an automation chain, inspect generated `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` rule files, export a profile and re-import it to confirm the diff view + connector review gate, test Settings search and `Ctrl+K` / `Ctrl+/`.

## Milestone 10 — Accounts, Doctor, Updates, Setup Wizard, Install/Uninstall, Backup/Restore, Packaging & Final Audit

**Goal:** Implement Copilot CLI sign-in/sign-out & Accounts view (`ACC-01..03`), Doctor diagnostics (`DOC-01..04`, UI view, `--doctor`, end-of-install check), About & manual Updates (`ABT-01`, `UPD-01..03`, `updateUrl`), Backup & restore (`BAK-01..02`, `WC-08` excluding `cache\work\` unless **Include work caches** is ticked), the single Rust per-user HKCU installer engine (`installer.rs`, `setup.rs`, `zipread.rs`), Setup wizard (`--setup`), `harness-setup.exe`, headless CLI (`--install`, `--uninstall`, `install.ps1`), packaging script (`package\build-package.ps1` producing `SimpleHarness-v<ver>-win-x64.zip` and `SimpleHarness-Setup-v<ver>.exe`), and final verification audit across all 419 `01` IDs, 114 `04 §9.4` conformance tests, `04 §9.5` rebuild checklist, and `03 §12` hard-won constraints.

- **01 Feature IDs (25):** `ACC-01`..`ACC-03`, `DOC-01`..`DOC-04`, `ABT-01`, `UPD-01`..`UPD-03`, `SWZ-01`..`SWZ-06`, `PKG-01`..`PKG-04`, `BAK-01`..`BAK-02`, `LIM-02`, `LIM-18`
- **04 §9 Conformance Tests (1):** `WC-08`
- **Spec sections to read:**
  - `03-ARCHITECTURE.md` §1.5–§1.6 (L130–L149), §8.6 & §8.9 (L1526–L1537, L1577–L1584), §9.1–§9.9 (L1585–L1815), §12 (L2008–L2082)
  - `04-CONNECTOR-HOOKS.md` §7.17 (L1958–L1968), §9.4 (`WC-08`), §9.5 (Rebuild checklist, L2359–L2399)
  - `02-UI-DESIGN-AND-FLOWS.md` §3 (Setup wizard, Accounts, Doctor, About, Backup/Restore)
  - `01-FEATURE-LIST.md` §27 (`DOC-01..04`, `ABT-01`, `UPD-01..03`), §28 (`ACC-01..03`), §29 (`SWZ-01..06`, `PKG-01..04`), §30 (`BAK-01..02`), §32 (`LIM-02`, `LIM-18`)
- **Exit checks (automated):** `cargo test` for `installer.rs` (isolated `SH_HOME`/temp dest + HKCU-only verification), `zipread.rs`, `doctor.rs`, `update.rs`, `accounts.rs`, and `backup.rs` including `WC-08` (work cache excluded by default, included encrypted when ticked); end-to-end packaging run producing `SimpleHarness-v<ver>-win-x64.zip` + `SimpleHarness-Setup-v<ver>.exe`, headless `--install` → `--doctor` → `--uninstall` verification into a temp folder; full regression sweep of all M1–M10 suites.
- **Exit check (manual):** Run `SimpleHarness-Setup-v<ver>.exe` into an isolated test directory, step through the Setup wizard + Doctor, run Backup & Restore (with and without work caches), check About & Updates UI, and run Uninstall to confirm clean removal.

---

## Questions & Defaults (Never Block Building)

Per `spec/README.md` and `KICKOFF.md`, every open question below has a prescribed default that we will implement unless decided otherwise:

| # | Question / Clarification | Prescribed Default (Will Build Unless Changed) |
|---|---|---|
| R1 | **Repo root & `spec\` placement**: `spec\` is currently under `build-specs\spec\`. Should `C:\working\projects\agent-omega` be the git repo root with `spec\` copied/moved to `C:\working\projects\agent-omega\spec\`? | Initialize git at `C:\working\projects\agent-omega` and keep `build-specs\spec\` mirrored (or moved) to `spec\` at the repo root so every `KICKOFF.md` path works verbatim. |
| R2 | **Copilot CLI sign-in state**: `copilot --version` (`1.0.103`) is confirmed; live engine tests in M2/M3 require an active `copilot login`. | Verify `copilot` auth before M2 live engine tests; unit tests use mock/stub streams so CI never blocks. |
| Q1 | `auth: "browser"` reads of `json` / `csv` via in-page `fetch`: SameSite/CSP cookie handling vs per-type "fetch from page" URL (`03 Q`, `04 C5`). | Navigate to origin or `signInUrl`, run `fetch` with `credentials: "include"`, fall back to `html-table` extraction. |
| Q2 | Raw `.eml` download for email connectors (`02 §10.4`). | No `.eml`: **Save as text** (`.txt`) plus attachments. |
| Q3 | Auto-steer bound conversation messages (`02 §10.5`). | No auto-send: `"n new"` chip fills the composer only. |
| Q4 | Triage-ledger retention setting (`02 §10.6`). | Fixed: unseen pruned after 90 days; removed type entries kept 30 days. |
| Q5 | Default UI mode for upgraded install (`02 §10.1`). | New installs start Simple; existing installs keep their saved mode. |
| Q6 | Pane widths vs older CCMC mocks (`02 §10.2`). | `300 px` left / `480 px` right (per `02`, overriding older `280 / 400 px` mocks). |
| Q7 | Final brand mark (`02 §10.3`). | `"SH"` monogram placeholder tile driven by accent tokens. |
| Q8 | Secondary string wording (`02 §10.7`). | Plain sentence case, Unicode `…` for ellipses, zero em dashes. |
| Q9 | Exact `NEVER_ALWAYS` (~160 names) and `GIT_BUILTINS` / runner tables (`03 Q`). | Complete from `03 §5.3` / `§5.4` classes and required members, then pin with unit tests in M3. |
| Q10 | ACP `"Model default"` effort resolution (`03 Q`). | Verify against live Copilot CLI `1.0.103` during M3; no spec behavior depends on it. |
| Q11 | Classic `shell(git -)` catching every `git -<x>` spelling (`03 Q`). | Measure and pin with a live/integration test against Copilot CLI in M3. |

---

## Coverage Table (Every 01 ID & 04 §9 Test Assigned to Exactly One Milestone)

### 1. `01-FEATURE-LIST.md` Coverage (419 / 419 Active IDs)

| Done | Feature ID | Milestone | Done | Feature ID | Milestone | Done | Feature ID | Milestone |
|---|---|---|---|---|---|---|---|---|
| [ ] | `PRD-01` | M1 | [ ] | `PRD-02` | M1 | [ ] | `PRD-03` | M1 |
| [ ] | `PRD-04` | M1 | [ ] | `PRD-05` | M1 | [ ] | `PRD-06` | M1 |
| [ ] | `PRD-07` | M1 | [ ] | `PRD-08` | M1 | [ ] | `PRD-09` | M1 |
| [ ] | `PRD-10` | M1 | [ ] | `PRD-11` | M1 | [ ] | `PRD-12` | M1 |
| [ ] | `PRD-13` | M1 | [ ] | `PRD-14` | M1 | [ ] | `WIN-01` | M1 |
| [ ] | `WIN-02` | M1 | [ ] | `WIN-03` | M1 | [ ] | `WIN-04` | M1 |
| [ ] | `WIN-05` | M1 | [ ] | `WIN-06` | M1 | [ ] | `WIN-07` | M1 |
| [ ] | `WIN-08` | M1 | [ ] | `WIN-09` | M1 | [ ] | `WIN-10` | M1 |
| [ ] | `WIN-11` | M1 | [ ] | `WIN-12` | M1 | [ ] | `WIN-13` | M1 |
| [ ] | `WIN-14` | M1 | [ ] | `WIN-15` | M1 | [ ] | `WIN-16` | M1 |
| [ ] | `TAB-01` | M1 | [ ] | `TAB-02` | M1 | [ ] | `TAB-03` | M1 |
| [ ] | `TAB-04` | M1 | [ ] | `TAB-05` | M1 | [ ] | `TAB-06` | M1 |
| [ ] | `TAB-07` | M1 | [ ] | `TAB-08` | M1 | [ ] | `TAB-09` | M1 |
| [ ] | `SB-01` | M1 | [ ] | `SB-02` | M1 | [ ] | `SB-03` | M1 |
| [ ] | `SB-04` | M1 | [ ] | `RIB-01` | M1 | [ ] | `RIB-02` | M1 |
| [ ] | `RIB-03` | M1 | [ ] | `RIB-04` | M1 | [ ] | `RIB-05` | M1 |
| [ ] | `RIB-06` | M1 | [ ] | `RIB-07` | M1 | [ ] | `RIB-08` | M1 |
| [ ] | `RIB-09` | M1 | [ ] | `RIB-10` | M1 | [ ] | `RIB-11` | M1 |
| [ ] | `FIL-01` | M1 | [ ] | `PAL-01` | M9 | [ ] | `PAL-02` | M9 |
| [ ] | `PAL-03` | M9 | [ ] | `PAL-04` | M9 | [ ] | `PAL-05` | M9 |
| [ ] | `THM-01` | M1 | [ ] | `THM-02` | M1 | [ ] | `THM-03` | M1 |
| [ ] | `THM-04` | M1 | [ ] | `THM-05` | M1 | [ ] | `THM-06` | M1 |
| [ ] | `THM-07` | M1 | [ ] | `A11Y-01` | M1 | [ ] | `A11Y-02` | M1 |
| [ ] | `A11Y-03` | M1 | [ ] | `A11Y-04` | M1 | [ ] | `A11Y-05` | M1 |
| [ ] | `A11Y-06` | M1 | [ ] | `A11Y-07` | M1 | [ ] | `PRJ-01` | M2 |
| [ ] | `PRJ-02` | M2 | [ ] | `PRJ-03` | M2 | [ ] | `PRJ-04` | M2 |
| [ ] | `PRJ-05` | M2 | [ ] | `PRJ-06` | M2 | [ ] | `PRJ-07` | M2 |
| [ ] | `PRJ-08` | M2 | [ ] | `PRJ-09` | M2 | [ ] | `PRJ-10` | M2 |
| [ ] | `SES-01` | M2 | [ ] | `SES-02` | M2 | [ ] | `SES-03` | M2 |
| [ ] | `SES-04` | M2 | [ ] | `SES-05` | M2 | [ ] | `SES-06` | M2 |
| [ ] | `SES-07` | M2 | [ ] | `SES-08` | M2 | [ ] | `SES-09` | M2 |
| [ ] | `SES-10` | M2 | [ ] | `SES-11` | M2 | [ ] | `SES-12` | M2 |
| [ ] | `SES-13` | M2 | [ ] | `SES-14` | M2 | [ ] | `NEW-01` | M2 |
| [ ] | `NEW-02` | M2 | [ ] | `NEW-03` | M2 | [ ] | `NEW-04` | M2 |
| [ ] | `NEW-05` | M2 | [ ] | `NEW-06` | M2 | [ ] | `NEW-07` | M2 |
| [ ] | `NEW-08` | M2 | [ ] | `NEW-09` | M2 | [ ] | `ENG-01` | M2 |
| [ ] | `ENG-02` | M3 | [ ] | `ENG-03` | M2 | [ ] | `ENG-04` | M3 |
| [ ] | `ENG-05` | M3 | [ ] | `ENG-06` | M3 | [ ] | `ENG-07` | M3 |
| [ ] | `ENG-08` | M3 | [ ] | `ENG-09` | M3 | [ ] | `ENG-10` | M3 |
| [ ] | `ENG-11` | M3 | [ ] | `ENG-12` | M3 | [ ] | `ENG-13` | M2 |
| [ ] | `ENG-14` | M2 | [ ] | `ENG-15` | M2 | [ ] | `ENG-16` | M2 |
| [ ] | `ENG-17` | M2 | [ ] | `ENG-18` | M2 | [ ] | `ENG-19` | M2 |
| [ ] | `ENG-20` | M2 | [ ] | `ENG-21` | M2 | [ ] | `ENG-22` | M2 |
| [ ] | `ENG-23` | M2 | [ ] | `PRM-01` | M3 | [ ] | `PRM-02` | M3 |
| [ ] | `PRM-03` | M3 | [ ] | `PRM-04` | M3 | [ ] | `PRM-05` | M3 |
| [ ] | `PRM-06` | M3 | [ ] | `PRM-07` | M3 | [ ] | `PRM-08` | M3 |
| [ ] | `PRM-09` | M3 | [ ] | `PRM-10` | M3 | [ ] | `PRM-11` | M3 |
| [ ] | `PRM-12` | M3 | [ ] | `PRM-13` | M3 | [ ] | `CNV-01` | M2 |
| [ ] | `CNV-02` | M2 | [ ] | `CNV-03` | M2 | [ ] | `CNV-04` | M2 |
| [ ] | `CNV-05` | M2 | [ ] | `CNV-06` | M2 | [ ] | `CNV-07` | M2 |
| [ ] | `CNV-08` | M2 | [ ] | `CNV-09` | M2 | [ ] | `CNV-10` | M2 |
| [ ] | `CNV-11` | M2 | [ ] | `CNV-12` | M2 | [ ] | `CNV-13` | M2 |
| [ ] | `CNV-14` | M2 | [ ] | `CNV-15` | M2 | [ ] | `CMP-01` | M2 |
| [ ] | `CMP-02` | M2 | [ ] | `CMP-03` | M2 | [ ] | `CMP-04` | M2 |
| [ ] | `CMP-05` | M2 | [ ] | `CMP-06` | M2 | [ ] | `CMP-07` | M2 |
| [ ] | `CMP-08` | M2 | [ ] | `CMP-09` | M2 | [ ] | `CMP-10` | M2 |
| [ ] | `CMP-11` | M2 | [ ] | `CMP-12` | M2 | [ ] | `CMP-13` | M2 |
| [ ] | `CMP-14` | M2 | [ ] | `CMP-15` | M2 | [ ] | `QUE-01` | M2 |
| [ ] | `QUE-02` | M2 | [ ] | `QUE-03` | M2 | [ ] | `QUE-04` | M2 |
| [ ] | `QUE-05` | M2 | [ ] | `QUE-06` | M2 | [ ] | `QUE-07` | M2 |
| [ ] | `ASK-01` | M3 | [ ] | `ASK-02` | M3 | [ ] | `ASK-03` | M3 |
| [ ] | `ASK-04` | M3 | [ ] | `ASK-05` | M3 | [ ] | `ASK-06` | M3 |
| [ ] | `ASK-07` | M3 | [ ] | `ASK-08` | M3 | [ ] | `ASK-09` | M3 |
| [ ] | `ASK-10` | M3 | [ ] | `ASK-11` | M3 | [ ] | `ASK-12` | M3 |
| [ ] | `ASK-13` | M3 | [ ] | `INB-01` | M3 | [ ] | `INB-02` | M3 |
| [ ] | `RLY-01` | M3 | [ ] | `RLY-02` | M3 | [ ] | `RLY-03` | M3 |
| [ ] | `RLY-04` | M3 | [ ] | `RLY-05` | M3 | [ ] | `SUB-01` | M3 |
| [ ] | `SUB-02` | M3 | [ ] | `SUB-03` | M3 | [ ] | `SUB-04` | M3 |
| [ ] | `SUB-05` | M3 | [ ] | `CTX-01` | M4 | [ ] | `CTX-02` | M4 |
| [ ] | `CTX-03` | M4 | [ ] | `CTX-04` | M4 | [ ] | `CTX-05` | M4 |
| [ ] | `CRD-01` | M4 | [ ] | `LRG-01` | M4 | [ ] | `LRG-02` | M4 |
| [ ] | `LRG-03` | M4 | [ ] | `RPN-01` | M5 | [ ] | `RPN-02` | M5 |
| [ ] | `RPN-03` | M5 | [ ] | `RPN-04` | M5 | [ ] | `RPN-05` | M5 |
| [ ] | `RPN-06` | M5 | [ ] | `BRW-01` | M5 | [ ] | `BRW-02` | M5 |
| [ ] | `BRW-03` | M5 | [ ] | `EMV-01` | M5 | [ ] | `EMV-02` | M5 |
| [ ] | `EMV-03` | M5 | [ ] | `EMV-04` | M5 | [ ] | `FVW-01` | M5 |
| [ ] | `FVW-02` | M5 | [ ] | `FVW-03` | M5 | [ ] | `RPN-07` | M5 |
| [ ] | `RPN-08` | M5 | [ ] | `LNK-01` | M5 | [ ] | `LNK-02` | M5 |
| [ ] | `LNK-03` | M5 | [ ] | `LNK-04` | M5 | [ ] | `LNK-05` | M5 |
| [ ] | `TRM-01` | M6 | [ ] | `TRM-02` | M6 | [ ] | `TRM-03` | M6 |
| [ ] | `TRM-04` | M6 | [ ] | `TRM-05` | M6 | [ ] | `TRM-06` | M6 |
| [ ] | `TRM-07` | M6 | [ ] | `TRM-08` | M6 | [ ] | `TCH-01` | M6 |
| [ ] | `TCH-02` | M6 | [ ] | `TCH-03` | M6 | [ ] | `TCH-04` | M6 |
| [ ] | `TCH-05` | M6 | [ ] | `TCH-06` | M6 | [ ] | `TCH-07` | M6 |
| [ ] | `WRK-01` | M7 | [ ] | `WRK-02` | M7 | [ ] | `WRK-03` | M7 |
| [ ] | `WRK-04` | M7 | [ ] | `WRK-05` | M7 | [ ] | `WRK-07` | M7 |
| [ ] | `WRK-09` | M7 | [ ] | `WRK-11` | M8 | [ ] | `WRK-12` | M8 |
| [ ] | `GIT-01` | M7 | [ ] | `MYI-01` | M7 | [ ] | `MYI-02` | M7 |
| [ ] | `MYI-04` | M7 | [ ] | `MYI-05` | M7 | [ ] | `MYI-06` | M7 |
| [ ] | `MYI-07` | M7 | [ ] | `HOOK-EM-01` | M8 | [ ] | `HOOK-EM-02` | M8 |
| [ ] | `HOOK-EM-03` | M8 | [ ] | `HOOK-EM-04` | M8 | [ ] | `HOOK-EM-05` | M8 |
| [ ] | `HOOK-EM-06` | M8 | [ ] | `HOOK-MS-01` | M8 | [ ] | `HOOK-MS-02` | M8 |
| [ ] | `HOOK-MS-03` | M8 | [ ] | `HOOK-MS-04` | M8 | [ ] | `HOOK-MS-05` | M8 |
| [ ] | `HOOK-MS-06` | M8 | [ ] | `HOOK-WEB-01` | M8 | [ ] | `HOOK-WEB-02` | M8 |
| [ ] | `HOOK-WEB-03` | M8 | [ ] | `HOOK-WEB-04` | M8 | [ ] | `HOOK-WEB-05` | M8 |
| [ ] | `HOOK-CLI-01` | M7 | [ ] | `HOOK-CLI-02` | M7 | [ ] | `HOOK-CLI-03` | M7 |
| [ ] | `HOOK-CLI-04` | M7 | [ ] | `HOOK-CLI-05` | M7 | [ ] | `HOOK-GEN-01` | M7 |
| [ ] | `HOOK-GEN-02` | M7 | [ ] | `HOOK-GEN-03` | M7 | [ ] | `HOOK-GEN-04` | M7 |
| [ ] | `HOOK-GEN-05` | M7 | [ ] | `HOOK-GEN-06` | M7 | [ ] | `HOOK-GEN-07` | M7 |
| [ ] | `HOOK-GEN-08` | M7 | [ ] | `HOOK-GEN-09` | M9 | [ ] | `HOOK-GEN-10` | M7 |
| [ ] | `HOOK-GEN-11` | M7 | [ ] | `HOOK-GEN-12` | M7 | [ ] | `HOOK-GEN-13` | M8 |
| [ ] | `HOOK-GEN-14` | M8 | [ ] | `HOOK-GEN-15` | M8 | [ ] | `HOOK-GEN-16` | M8 |
| [ ] | `HOOK-GEN-17` | M8 | [ ] | `HOOK-GEN-18` | M8 | [ ] | `AUT-01` | M9 |
| [ ] | `AUT-02` | M9 | [ ] | `AUT-03` | M9 | [ ] | `AUT-04` | M9 |
| [ ] | `AUT-05` | M9 | [ ] | `AUT-06` | M9 | [ ] | `AUT-07` | M9 |
| [ ] | `AUT-08` | M9 | [ ] | `AUT-09` | M9 | [ ] | `AUT-10` | M9 |
| [ ] | `AUT-11` | M9 | [ ] | `SND-01` | M9 | [ ] | `INS-01` | M9 |
| [ ] | `INS-02` | M9 | [ ] | `INS-03` | M9 | [ ] | `INS-04` | M9 |
| [ ] | `INS-06` | M9 | [ ] | `INS-07` | M9 | [ ] | `INS-08` | M9 |
| [ ] | `RUL-01` | M9 | [ ] | `RUL-02` | M9 | [ ] | `RUL-03` | M9 |
| [ ] | `RUL-04` | M9 | [ ] | `SKL-01` | M9 | [ ] | `SKL-02` | M9 |
| [ ] | `SKL-03` | M9 | [ ] | `SKL-04` | M9 | [ ] | `SKL-05` | M9 |
| [ ] | `SKL-06` | M9 | [ ] | `AGT-01` | M9 | [ ] | `SKL-07` | M9 |
| [ ] | `PRF-01` | M9 | [ ] | `PRF-02` | M9 | [ ] | `PRF-03` | M9 |
| [ ] | `PRF-04` | M9 | [ ] | `PRF-05` | M9 | [ ] | `ATT-01` | M4 |
| [ ] | `ATT-02` | M4 | [ ] | `ATT-03` | M4 | [ ] | `NTF-01` | M4 |
| [ ] | `TST-01` | M2 | [ ] | `ERR-01` | M2 | [ ] | `ERR-02` | M2 |
| [ ] | `HNT-01` | M4 | [ ] | `STH-01` | M4 | [ ] | `WNW-01` | M4 |
| [ ] | `TRMS-01` | M4 | [ ] | `FIN-01` | M4 | [ ] | `UND-01` | M2 |
| [ ] | `UND-02` | M2 | [ ] | `SET-01` | M9 | [ ] | `SET-02` | M9 |
| [ ] | `SET-03` | M9 | [ ] | `SET-04` | M9 | [ ] | `SET-05` | M9 |
| [ ] | `SET-06` | M9 | [ ] | `SET-07` | M9 | [ ] | `SET-08` | M9 |
| [ ] | `SET-09` | M9 | [ ] | `SET-10` | M9 | [ ] | `SET-11` | M9 |
| [ ] | `DOC-01` | M10 | [ ] | `DOC-02` | M10 | [ ] | `DOC-03` | M10 |
| [ ] | `DOC-04` | M10 | [ ] | `ABT-01` | M10 | [ ] | `UPD-01` | M10 |
| [ ] | `UPD-02` | M10 | [ ] | `UPD-03` | M10 | [ ] | `ACC-01` | M10 |
| [ ] | `ACC-02` | M10 | [ ] | `ACC-03` | M10 | [ ] | `ACC-09` | M7 |
| [ ] | `ACC-08` | M7 | [ ] | `SWZ-01` | M10 | [ ] | `SWZ-02` | M10 |
| [ ] | `SWZ-03` | M10 | [ ] | `SWZ-04` | M10 | [ ] | `SWZ-05` | M10 |
| [ ] | `SWZ-06` | M10 | [ ] | `PKG-01` | M10 | [ ] | `PKG-02` | M10 |
| [ ] | `PKG-03` | M10 | [ ] | `PKG-04` | M10 | [ ] | `BAK-01` | M10 |
| [ ] | `BAK-02` | M10 | [ ] | `KEY-01` | M9 | [ ] | `KEY-02` | M9 |
| [ ] | `LIM-01` | M1 | [ ] | `LIM-02` | M10 | [ ] | `LIM-05` | M3 |
| [ ] | `LIM-06` | M3 | [ ] | `LIM-07` | M3 | [ ] | `LIM-08` | M2 |
| [ ] | `LIM-09` | M3 | [ ] | `LIM-10` | M3 | [ ] | `LIM-11` | M9 |
| [ ] | `LIM-12` | M4 | [ ] | `LIM-13` | M2 | [ ] | `LIM-14` | M6 |
| [ ] | `LIM-15` | M5 | [ ] | `LIM-16` | M9 | [ ] | `LIM-17` | M1 |
| [ ] | `LIM-18` | M10 | [ ] | `LIM-19` | M8 | [ ] | `LIM-20` | M7 |
| [ ] | `LIM-21` | M8 | [ ] | `LIM-22` | M7 | [ ] | `LIM-23` | M7 |
| [ ] | `LIM-24` | M7 | [ ] | `LIM-25` | M8 |  |  |  |

### 2. `04-CONNECTOR-HOOKS.md` §9.4 Conformance Tests Coverage (114 / 114 Tests)

| Done | Test ID | Milestone | Done | Test ID | Milestone | Done | Test ID | Milestone |
|---|---|---|---|---|---|---|---|---|
| [ ] | `CT-01` | M7 | [ ] | `CT-02` | M7 | [ ] | `CT-03` | M7 |
| [ ] | `CT-04` | M7 | [ ] | `CT-05` | M7 | [ ] | `CT-06` | M7 |
| [ ] | `CT-07` | M7 | [ ] | `CT-08` | M7 | [ ] | `CT-09` | M7 |
| [ ] | `CT-10` | M7 | [ ] | `CT-11` | M7 | [ ] | `CT-12` | M7 |
| [ ] | `CT-13` | M7 | [ ] | `CT-14` | M7 | [ ] | `CT-15` | M7 |
| [ ] | `CT-16` | M7 | [ ] | `CT-17` | M7 | [ ] | `CT-18` | M7 |
| [ ] | `CT-19` | M7 | [ ] | `CT-20` | M7 | [ ] | `CT-21` | M7 |
| [ ] | `CT-22` | M7 | [ ] | `CT-23` | M7 | [ ] | `CT-24` | M7 |
| [ ] | `CT-25` | M7 | [ ] | `CT-26` | M7 | [ ] | `CT-27` | M9 |
| [ ] | `CT-28` | M7 | [ ] | `CT-29` | M7 | [ ] | `CT-30` | M7 |
| [ ] | `CT-31` | M7 | [ ] | `CT-32` | M8 | [ ] | `CT-33` | M7 |
| [ ] | `CT-34` | M9 | [ ] | `CT-35` | M7 | [ ] | `EM-01` | M8 |
| [ ] | `EM-02` | M8 | [ ] | `EM-03` | M8 | [ ] | `EM-04` | M8 |
| [ ] | `EM-05` | M8 | [ ] | `EM-06` | M8 | [ ] | `EM-07` | M8 |
| [ ] | `EM-08` | M8 | [ ] | `EM-09` | M8 | [ ] | `EM-10` | M8 |
| [ ] | `EM-11` | M8 | [ ] | `EM-12` | M8 | [ ] | `EM-13` | M8 |
| [ ] | `EM-14` | M8 | [ ] | `EM-15` | M8 | [ ] | `EM-16` | M8 |
| [ ] | `EM-17` | M8 | [ ] | `EM-18` | M8 | [ ] | `EM-19` | M8 |
| [ ] | `EM-20` | M8 | [ ] | `MS-01` | M8 | [ ] | `MS-02` | M8 |
| [ ] | `MS-03` | M8 | [ ] | `MS-04` | M8 | [ ] | `MS-05` | M8 |
| [ ] | `MS-06` | M8 | [ ] | `MS-07` | M8 | [ ] | `MS-08` | M8 |
| [ ] | `MS-09` | M8 | [ ] | `MS-10` | M8 | [ ] | `MS-11` | M8 |
| [ ] | `MS-12` | M8 | [ ] | `MS-13` | M8 | [ ] | `MS-14` | M8 |
| [ ] | `NT-01` | M8 | [ ] | `NT-02` | M8 | [ ] | `NT-03` | M8 |
| [ ] | `NT-04` | M8 | [ ] | `NT-05` | M8 | [ ] | `NT-06` | M8 |
| [ ] | `NT-07` | M8 | [ ] | `NT-08` | M8 | [ ] | `NT-09` | M8 |
| [ ] | `WC-01` | M8 | [ ] | `WC-02` | M8 | [ ] | `WC-03` | M8 |
| [ ] | `WC-04` | M8 | [ ] | `WC-05` | M8 | [ ] | `WC-06` | M8 |
| [ ] | `WC-07` | M8 | [ ] | `WC-08` | M10 | [ ] | `WC-09` | M8 |
| [ ] | `WC-10` | M8 | [ ] | `WB-01` | M8 | [ ] | `WB-02` | M8 |
| [ ] | `WB-03` | M8 | [ ] | `WB-04` | M8 | [ ] | `WB-05` | M8 |
| [ ] | `WB-06` | M8 | [ ] | `WB-07` | M8 | [ ] | `WB-08` | M8 |
| [ ] | `WB-09` | M8 | [ ] | `WB-10` | M8 | [ ] | `WB-11` | M8 |
| [ ] | `WB-12` | M8 | [ ] | `WB-13` | M8 | [ ] | `WB-14` | M8 |
| [ ] | `WB-15` | M8 | [ ] | `WB-16` | M8 | [ ] | `WB-17` | M8 |
| [ ] | `WB-18` | M8 | [ ] | `CL-01` | M7 | [ ] | `CL-02` | M7 |
| [ ] | `CL-03` | M7 | [ ] | `CL-04` | M7 | [ ] | `CL-05` | M7 |
| [ ] | `CL-06` | M7 | [ ] | `CL-07` | M7 | [ ] | `CL-08` | M7 |
