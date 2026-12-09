# Simple Harness: authoritative feature list

> **Lineage.** Simple Harness is derived from CCMC 2.5.1 (branch `main`, commit `817b4f6`). It keeps that app's generic
> workplace for the GitHub Copilot CLI, drops every organisation-specific integration and adds a generic connector-hook
> system. Behaviour that intentionally differs from the CCMC reference is listed in Appendix X3; features removed from it,
> with their retired IDs, are in Appendix X4. Outside this note, CCMC is named only in those appendices (and X1 / X2 list superseded and unbuilt items).

**Product.** Simple Harness is a per-user Windows x64 desktop application that wraps the GitHub Copilot CLI (`copilot`) in an
Office-style workplace. It runs many Copilot CLI sessions side by side as tabs, on two engines (Classic `copilot -p` per turn,
and a warm `copilot --acp` process per session), with permission levels, permission cards and mid-turn questions
(`harness-ask`) that agents can raise, queueing and steering of prompts, sub-agent tracking, a context-window gauge and
prompt-cache timer, an artifact pane with an embedded browser and file / email / conversation viewers, embedded terminals
with a Terminal Chat, read-only "Work" sections (the built-in **Git repos** and **My items**, plus any number of **work
types** the user defines through four connector-hook kinds: Custom email, Custom text messaging, Custom list via web URL,
Custom list via CLI), scheduled automations, standing / startup instructions, a Skills hub, an Attention Center, a setup
wizard / installer / updater, a Doctor and an Accounts page. It is built with Tauri 2 (Rust core) and a Svelte 5 /
TypeScript UI on WebView2, plus a console helper `harness-ask.exe`. Connector hooks are external executables or web
sources declared per work type; the connector contract is specified in **04-CONNECTOR-HOOKS.md** (cited here as "04 §n").

**Scope.** This list is the authoritative feature set of Simple Harness. It ships with no work types configured and no
organisation-specific content; every integration with an external system (mail, chat, ticketing, lists) is a work type
defined by the user or imported with a profile (PRF).

**How to read.**
- Every feature has a stable ID (`AREA-NN`; connector-hook features `HOOK-<KIND>-NN`). Statements describe required behaviour
  and are meant to be testable. Exact UI labels are in **bold** or `code`; numbers, defaults and limits are exact.
- "Simple / Power": the UI has two layouts (WIN-01). Where a feature is hidden in Simple it says **[Power]**; hidden features stay
  reachable from Go to… (Ctrl+K) and still show while in use.
- IDs are not renumbered: gaps are IDs retired with the removed integrations (Appendix X4). Never reuse a retired ID.
- File locations: `~\.simple-harness\` = Simple Harness home (`SH_HOME` overrides); `<ws>` = the window's project folder;
  `~\.copilot\` = Copilot CLI home (`COPILOT_HOME` overrides).
- "Work type" = one configured connector (04 §1): an `id` (`<typeId>`), a `label`, a hook kind and a source. Items of a work
  type are cited as `[<title>](item:<typeId>/<itemId>)`.
- Appendix X1 lists old features NOT to build; X2 lists planned-but-not-built items; X3 lists intentional changes from the
  reference behaviour (bug fixes); X4 lists removed features and their retired IDs.

## Contents

1. [Product and platform](#1-product-and-platform) — PRD
2. [Window and layout](#2-window-and-layout) — WIN, TAB, SB
3. [Ribbon, File menu, Quick Access, command palette](#3-ribbon-file-menu-quick-access-command-palette) — RIB, FIL, PAL
4. [Themes, appearance, accessibility](#4-themes-appearance-accessibility) — THM, A11Y
5. [Project folders and command line](#5-project-folders-and-command-line) — PRJ
6. [Sessions list](#6-sessions-list) — SES
7. [Starting a session](#7-starting-a-session) — NEW
8. [Engines and permissions](#8-engines-and-permissions) — ENG, PRM
9. [Conversation view](#9-conversation-view) — CNV
10. [Composer](#10-composer) — CMP
11. [Queue, steer, stop](#11-queue-steer-stop) — QUE
12. [Questions (harness-ask), cooperative inbox, relays](#12-questions-harness-ask-cooperative-inbox-relays) — ASK, INB, RLY
13. [Sub-agents](#13-sub-agents) — SUB
14. [Context gauge, prompt cache, hand-off, credits](#14-context-gauge-prompt-cache-hand-off-credits) — CTX, CRD
15. [Large sessions](#15-large-sessions) — LRG
16. [Right pane: Artifacts, Steps, Help](#16-right-pane-artifacts-steps-help) — RPN, BRW, EMV, FVW, DL
17. [Links](#17-links) — LNK
18. [Terminal tabs and Terminal Chat](#18-terminal-tabs-and-terminal-chat) — TRM, TCH
19. [Work](#19-work) — WRK, GIT, MYI, HOOK-GEN, HOOK-EM, HOOK-MS, HOOK-WEB, HOOK-CLI
20. [Automations and Send to](#20-automations-and-send-to) — AUT, SND
21. [Instructions and the engine rule](#21-instructions-and-the-engine-rule) — INS, RUL
22. [Skills hub, Custom agents](#22-skills-hub-custom-agents) — SKL, AGT
23. [Profiles](#23-profiles) — PRF
24. [Attention, notifications, errors, guidance](#24-attention-notifications-errors-guidance) — ATT, NTF, TST, ERR, HNT, STH, WNW, TRMS
25. [Undo](#25-undo) — UND
26. [Settings](#26-settings) — SET
27. [Doctor, About, Updates](#27-doctor-about-updates) — DOC, ABT, UPD
28. [Sign-in and Accounts](#28-sign-in-and-accounts) — ACC
29. [Setup wizard, install, uninstall, packaging](#29-setup-wizard-install-uninstall-packaging) — SWZ, PKG
30. [Backup and restore](#30-backup-and-restore) — BAK
31. [Keyboard shortcuts](#31-keyboard-shortcuts) — KEY
32. [Known limits](#32-known-limits) — LIM
- [Appendix X1 — Excluded as superseded](#appendix-x1--excluded-as-superseded)
- [Appendix X2 — Planned / not built](#appendix-x2--planned--not-built)
- [Appendix X3 — Changes from the CCMC 2.5.1 reference behaviour](#appendix-x3--changes-from-the-ccmc-251-reference-behaviour)
- [Appendix X4 — Removed from the CCMC baseline](#appendix-x4--removed-from-the-ccmc-baseline)

---

## 1. Product and platform

| ID | Feature |
|---|---|
| PRD-01 | Windows x64 desktop app; Tauri 2 Rust core + Svelte 5 / TypeScript UI in WebView2. Built with the MSVC toolchain by default (`WebView2Loader.dll` ships next to `harness.exe` and `harness-ask.exe`); the gnullvm / llvm-mingw toolchain is an optional no-admin build alternative, in which case `libunwind.dll` also ships beside the exes. |
| PRD-02 | Product name **Simple Harness** (window caption, QAT brand text, Start-menu shortcut, Apps & features entry); short form **Harness** where a short form is needed (never "SH" in UI text). Brand mark: a neutral monogram tile reading "SH"; brand colours are one token set the rebuild may restyle. |
| PRD-03 | Binaries: `harness.exe` (GUI subsystem; also hosts headless CLI modes, see PRJ-05, SWZ, BAK), `harness-ask.exe` (console helper agents run from their shell; §12), `harness-setup.exe` (optional self-contained setup stub, distributed only when code-signed). The built-in work types (Git repos, My items) are read by the core; every other work type is read through its connector hook (04 §3), never through bundled scripts. |
| PRD-04 | Runs entirely per user with no admin rights; never elevates (`asInvoker` manifests). |
| PRD-05 | Prerequisites: Copilot CLI ≥ 1.0.80 on PATH and signed in (required); WebView2 Runtime (required); git (optional, for Git repos); Python ≥ 3.11 (optional; needed only when a work type's hook or a skill uses it). Nothing is bundled: no Copilot CLI, no Python, no skills. |
| PRD-06 | One generic backend command `call(cmd, args)` runs on a blocking thread with a per-command time budget (child processes killed at the budget) and single-flight joining of identical section reads; error strings prefixed `unavailable: ` mean "source unavailable" (connector greys out). One event channel `sh` carries arrays of `{kind,…}` objects; separate channels for terminals (`sh-pty`), `!` runs (`sh-shell`) and toast clicks (`sh-notify-open`). |
| PRD-07 | Navigation guard: the main webview may only navigate to the app's own origins (tauri.localhost, localhost, 127.0.0.1, tauri:, about:, data:, blob:); any other navigation is cancelled and surfaced as a link offer (LNK-01). |
| PRD-08 | Microsoft 365 / Azure AD single sign-on in every webview: Simple Harness adds `--enable-features=msSingleSignOnOSForPrimaryAccountIsShared` to `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (all Simple Harness processes sharing a data folder use the same args). |
| PRD-09 | Startup: load `config.json` (defaults overlaid, newly added default keys written back), resolve the project folder, enforce one window per project folder (PRJ-02), create the window hidden, colour the native title bar from the saved theme, show a short splash, then the window. Startup error `8007139F` (or "not in the correct state") shows the fatal box "Simple Harness could not start its browser view. … Another Simple Harness window from a different version is probably still open. Close every Simple Harness window (check the taskbar), then start it again." |
| PRD-10 | At start the core creates `~\.simple-harness\{turns,attachments}` and `<ws>\.simple-harness\asks`, starts the asks watcher, sweeps orphan ACP processes left by a crashed Simple Harness (ENG-12), prunes turn logs older than 3 days, connector temp files older than 15 min and connector logs older than 14 days, resolves `copilot` (and Python when configured), loads the work-type definitions (04 §2), loads the model store and starts model discovery (ENG-15). |
| PRD-11 | Close watchdog: on a window close request the UI must acknowledge within 5 s; if it does not and no turn is running, queued or prompting, the window is destroyed anyway (an idle window always closes, even when its page is busy). |
| PRD-12 | On exit: running ACP turns are cancelled (≤ 5 s), ACP stdin closed, 3 s grace, then only `copilot.exe` is killed (never the tree); terminals and `!` runs end; the window's instance file is removed. |
| PRD-13 | No user-visible em dashes in UI text, without exception (enforced by a unit test; the only lines marked `emdash-ok` are parsers that strip or read dashes the model or PowerShell writes). An ellipsis in UI text is always the single character "…", never "...". |
| PRD-14 | Environment variables read: `SH_HOME` (isolated instance), `COPILOT_HOME`, `SH_WAIT_PID` (a restarting window waits ≤ 20 s for the old PID before the one-window check), `SH_HINTS=0` (no startup hint cards), `SH_DOWNLOADS_DIR`, `SH_NOTIFY_LOG`, `SH_SHELL_COMMAND`, `SH_INSTALL_SANDBOX`, `SH_SETUP_*` (test seams), `GH_TOKEN` / `COPILOT_GITHUB_TOKEN` / `GITHUB_TOKEN`. |

## 2. Window and layout

### 2.1 Window, Simple / Power, panes

| ID | Feature |
|---|---|
| WIN-01 | **Simple and Power layouts.** Simple hides: the Automate ribbon tab and **Chain to another session…**; Custom agents; Work ▸ My items unless it has items; Work ▸ every configured work type whose definition sets `visibleInSimple: false` (04 §2, §7); a messaging work type unless it has watched conversations; the composer Effort selector (shown when ≠ default), Context and Engine selectors (shown when ≠ default); relay pills (an **exited** or **stalled** relay still shows); sub-agent chip details (Simple shows "**N helpers**"); the prompt-cache chip; the context-window table and agent rule text in Settings (shown while searched, jumped to or edited); triage chips and Noise buttons of email work types; Classic / ACP chips, engine tags and context % on session rows; the status-bar extras "waiting on agents" and Context %. Git repos always shows. Power shows everything. Everything hidden stays in Go to… (Ctrl+K); a hidden feature in use still shows. |
| WIN-02 | Layout is switched from View ▸ Layout (**Simple** / **Power**, `aria-pressed`), Settings ▸ General ▸ Layout (radio with one-line description: Simple = "The everyday controls. Advanced features stay reachable from Go to… (Ctrl+K)."), the setup wizard's Finish page **Layout** fieldset, or the palette (the current one is disabled). No restart. A new install starts **Simple**. Stored globally (`global.json uiMode`). |
| WIN-03 | Native Windows frame and caption (no custom caption). Window caption is `<project folder name> - Simple Harness`. Default size 1600×960, minimum 1000×600, resizable; created hidden and shown when the UI is ready; OS file drop disabled so the WebView handles HTML5 drag and drop. |
| WIN-04 | Page grid: ribbon (QAT + tabs + body) / optional Finish-setup banner / panes / status bar. The body never scrolls. |
| WIN-05 | Three panes: **left** (Needs attention + [Sessions \| Work]), **centre** (tab strip + conversation or view + composer), **right** (tabs **Artifacts · Steps · Help**). 4 px splitters (`role=separator`, "Resize the left pane" / "Resize the right pane") resize the side panes; a drag shield covers iframes during a drag. Widths saved per project folder (`workspace.json`). Defaults: left 300 px, right 480 px; minimums left 220, right 260. |
| WIN-06 | **Responsive breakpoints** in CSS px (follow zoom and Windows display scale): **≥ 1440** every pane in the grid; **1100–1439** the right pane opens as an overlay drawer; **< 1100** the left pane is the 40 px rail and also opens as an overlay drawer (Ctrl+B or the rail's expand button; right via Ctrl+Alt+B or the collapsed-edge icons). The conversation always keeps ≥ 480 px; the left pane is capped at min(saved, 40 % of window, window − 484). Drawers have a scrim; a click on the scrim or **Esc** closes either drawer. Narrow composer lists show as an icon with a tooltip instead of truncated text. |
| WIN-07 | **Left rail** (Ctrl+B collapses the left pane to 40 px): an expand button, a **⚑** Needs-attention button with a red count badge (click = next one, as Ctrl+J; with none it expands the pane), then a "Sessions" icon group (Pinned, Live, Started here, History) and a "Work" icon group (Git repos, My items, then one icon per configured work type, drawn with its definition's `icon`, in the Work-mode order of WRK-01). The current mode's group is highlighted; clicking an icon opens the pane in that mode and section. |
| WIN-08 | **Right pane collapse** (Ctrl+Alt+B): the pane hides and a 22 px **collapsed edge** on the window's right edge shows the three tab icons (Artifacts, Steps, Help) as a toolbar; Artifacts gets an accent dot when a new turn updated it; clicking an icon opens the pane on that tab. The right pane starts collapsed at launch; any user action that opens an item opens it; a new turn never opens it. |
| WIN-09 | **Maximize the conversation**: button at the right end of the tab strip or Ctrl+Shift+M: left pane to the rail and right pane hidden; pressing again restores both. |
| WIN-10 | **Layout keys** (also in a focused terminal): Alt+1 centre only; Alt+2 left + centre + right; Alt+3 left + centre; Alt+4 centre + right (left hidden = rail). The same Alt+n again within 5 s restores the previous layout. Alt+` / Alt+Shift+` step forward / back through the four layouts. Key auto-repeat is ignored; number-pad digits never count. |
| WIN-11 | **Reset layout** (View ▸ Panes): left 300, right 480, both panes shown. |
| WIN-12 | **Embedded web views** in the right pane are hidden briefly and re-placed after any pane, ribbon or zoom change. |
| WIN-13 | **Resume at launch** restores the window's session and terminal tabs (TRM-08), in saved order with the active tab; Settings, Doctor and other view tabs are not restored. An unsent new-session draft comes back only if you typed in it. |
| WIN-14 | **Close with running turns**: dialog "N turn(s) is/are running" (`aria-label` "Turns are running"); the button verb follows what started it — *close* (window close), *exit* (Exit) or *restart* (Restart). Classic turns: **Let them finish and <verb>** (default focus; any question they ask gets NO ANSWER at once) / **Stop them and <verb>**; ACP turns stop either way ("what they did so far stays"; with only ACP turns a single **<Verb> anyway**, e.g. **Close anyway** / **Exit anyway**); **Cancel** (Esc). On Restart, questions instead wait for you after the restart. If the backend does not answer within 2 s the UI's own view of running turns decides. After the choice, the backend starts no queued prompts. |
| WIN-15 | **Exit** (QAT, File menu): closes this window through WIN-14; Classic turns may keep running in the background. |
| WIN-16 | Short launch splash (the About logo panel). |

### 2.2 Tab strip

| ID | Feature |
|---|---|
| TAB-01 | One tab per session, view (Settings, Doctor, Keyboard shortcuts, Skills hub, Custom agents, Search conversations) or new-session draft; terminal tabs share the strip (§18). The empty Home shows Start here (STH-01). |
| TAB-02 | Chrome-like tabs: 128–230 px wide, shrink to fit then scroll with the mouse wheel (scrollbar hidden); rounded 8 px top corners; inactive tabs show only thin dividers; the active tab has the content colour, semibold title, a 2 px accent line on its top edge and concave "feet" joining the content. Title font = theme text size + 1 px. |
| TAB-03 | Tab contents: activity icon — **working** (animated Copilot icon), **waiting** (dimmed icon with orbiting dot and `⏳n` badge while the main agent is idle and sub-agents run), **cancelled** (red ⚠), **failed** (red ✕), **❓** (question pending); title (ellipsis); context ring (CTX-01); 📌 pin (on hover, always while pinned; session tabs only); close ×. Badges: black `>_` chip on terminal tabs, view, new, unread dot, ask pulse. |
| TAB-04 | Strip end: **+** (new session), **⌄** all-tabs menu (340 px; its label counts hidden tabs; the active tab is always scrolled into view), **⤢** maximize. |
| TAB-05 | Tab right-click menu: **Rename…**, **Close**, **Close others**, **Pin / Unpin** (Terminal Chat sessions also **Reopen with terminal**). Double-click the title renames (**Rename…** opens the app's modal dialog, never a browser prompt). Rename is local to the app (stored in `global.json` meta; the CLI session is not renamed); one rename for every surface. |
| TAB-06 | **Drag to reorder**: drag starts after 5 px; other tabs slide out of the way live; the strip auto-scrolls within 36 px of its edges (≤ 18 px/frame); Esc cancels; presses on the tab's own controls never start a drag; order saved with the project folder. Ctrl+Shift+PgUp / PgDn moves the active tab. |
| TAB-07 | Ctrl+Tab / Ctrl+Shift+Tab next / previous tab; Ctrl+1…Ctrl+8 tab N, Ctrl+9 last tab (number row or numpad); Ctrl+Q closes the current tab (asks first, in the app's modal dialog, while a turn runs: "a turn is running. Close the tab? The turn keeps running…"; a terminal tab asks "Its terminal process ends."); Ctrl+Q never quits the app. Ctrl+Shift+T reopens the last closed tab (the last 10 are remembered). |
| TAB-08 | **The list follows your tab**: switching to a session tab by user action (click, tab list, Ctrl+Tab, palette, search hit) switches the left pane to Sessions, opens the row's section and scrolls the row into view (only when the left pane is expanded and in Sessions mode); tabs that open by themselves do not. |
| TAB-09 | **Tab switching performance**: the last 5 visited chat tabs keep their conversation view alive; rendered Markdown is cached per message; a first open draws the newest 50 items first and older ones (up to 300) just after, 50 per frame; off-screen messages are neither laid out nor painted (`content-visibility:auto`). A timing mark per switch is recorded in `window.__shPerf` (total, load, scan, render, links). |

### 2.3 Status bar

| ID | Feature |
|---|---|
| SB-01 | 24 px high, 12.5 px text, one line, never wraps; three zones in a `1fr auto 1fr` grid so the centre stays centred. Every item is a borderless button. **Zero counts never show.** Stays at 100 % under zoom. |
| SB-02 | Left zone: `📁 <project folder name>` (accent, bold; full path on hover; click reveals it in Explorer); **■ Stop reading** (amber) while anything is read aloud — stops everything including the Auto-read queue. |
| SB-03 | Centre zone: the **Attention entry** — a green ● only while turns run, and a summary like "2 running · **1 question** · **1 permission** · 1 failed" (questions and permissions bold), "N items" or "Nothing running"; click toggles the Attention Center (`aria-expanded`); tooltip includes "Turns running: N of at most M at once" (`maxConcurrent`). Then `⏳ waiting on N agent(s)` (amber) **[Power]**; `⚡ N source(s) down` (red; tooltip lists each error; click shows a 12 s warning toast listing each source's error; always shown); `◔ Context N%` for the active session **[Power]** (amber from 60 %, red bold from 85 %). |
| SB-04 | Right zone: account badge `👤 <login>` or bold red "**⚠ Signed out**" (not colour-only); click opens a 240 px menu: Signed in as …, other accounts, **Sign in…** / **Sign in another account…**, **Sign out…**, **Refresh**, **Accounts…** (opens Settings ▸ Accounts on the Copilot card). A warning shows when a token environment variable overrides the stored login. Then **AI credits** (CRD-01), `⌨` (opens Keyboard shortcuts; tooltip "Keyboard shortcuts (Ctrl+/)"), and the zoom `100%` (click resets to 100 %). |

## 3. Ribbon, File menu, Quick Access, command palette

### 3.1 Command registry

| ID | Feature |
|---|---|
| RIB-01 | **One command registry** (`APP_COMMANDS`) defines every app command once: id, label, short label, icon, group, keys, help text, search words, palette flag, enabled/visible predicates, run. The ribbon, File menu, palette, session-row menu and Keyboard shortcuts view all read it. A tooltip is the title followed by `(keys)`. A disabled or invisible command is not offered. Groups: Help · Window · Layout · File · Session · Automate · View · Library · Account · Attention. The full command table is in KEY-02. |

### 3.2 Quick Access Toolbar and ribbon

| ID | Feature |
|---|---|
| RIB-02 | **Quick Access Toolbar** (30 px row that looks like a title bar; accent blue `#005a9e` with white text in Classic): 18 px "SH" monogram tile, bold **Simple Harness**, icon buttons **New session**, **Go to…**, **Stop** (disabled unless a turn runs), **Settings**, a spacer, and **Exit** at the right end (red fill on hover). Not customisable. |
| RIB-03 | **Ribbon tabs**: **File** (a menu button, accent-styled) · **Home** · **Session** · **Automate** **[Power]** · **View** · **Help**. Active tab: 2 px accent underline, weight 600. Roving ←/→ focus. |
| RIB-04 | **Ribbon body** 90 px with groups separated by 1 px lines and an 11 px caption at the bottom; big buttons 64×62 (24 px icon, 11.5 px label, ≤ 2 lines); small buttons 16 px icon + label; toggled buttons get the selection fill. Scrolls horizontally if needed. |
| RIB-05 | **Home** groups: **Refresh** (big Refresh, F5); **New** (big **New session**, Ctrl+N; small **Open folder…** = Open project folder…); **Find** (big **Go to…**, Ctrl+K); **Turn** (big **Stop**, disabled unless running; small **Clear queue (n)**, disabled at 0, with Undo toast); **Share** (big **Send to…** — sends the last reply to another tab; small **Chain to another session…** **[Power]**); **Open** (big split **Console ▾**: click = PowerShell tab in the project folder; menu: **PowerShell**, **Copilot CLI (new)** = new interactive `copilot` there; works with no session open; small **Explorer** = Go to the project folder); **Library** (big **Skills**, **Custom agents** **[Power]**; each is toggled on while its view is the active tab). Console ▾ and Explorer use the home folder when the project folder no longer exists. |
| RIB-06 | **Session** groups: **Permissions (next turns)** — one big toggle per level **Read only** (eye), **Scoped** (shield), **Allow all** (checkmark) plus a model `<select>` with a "More models" optgroup; **Session** — big **Rename**, small **Copy ID**, **Close tab**, **Reopen closed tab**, **Pin / Unpin**. |
| RIB-07 | **Automate** [Power]: big **Automations** (opens the Automations dialog); **Control**: **Pause all**, **Resume all**. |
| RIB-08 | **View** (display only): **Theme** gallery of 4 swatches (Classic, Light, Dark, High contrast; 92 px each, selected = 2 px accent border); **Show**: radios **All tabs** / **This tab** (disabled without a session) + a **reset tab** link when the tab overrides the defaults, checkboxes **Tool calls**, **Skill loads**, **Sub-agents**, **Notifications**, **Session events**, **Compact tools**; **Panes**: big **Left pane**, **Right pane**, small **Reset layout**; **Zoom**: − / select (80–175 %) / +; **Speech**: big **Auto-read** toggle; **Layout**: big **Simple** / **Power**. |
| RIB-09 | **Help**: big **Getting started** (opens the guide's Getting started part in the Help tab), **User guide** (F1), **Keyboard shortcuts** (Ctrl+/), **Hints…**, **What's new**, **Doctor**, **Report issue** (only when the profile sets `reportIssueUrl`; opens that URL), **Updates** (reads "**Update <ver>**" and is toggled on when a newer version exists). Second group **About**: big **About** plus a text block "Simple Harness v<version>" / backend "Tauri · Rust" / dim home-folder path. Shortcuts, Doctor and What's new are toggled on while open. |
| RIB-10 | **Ribbon layout** (Settings ▸ Appearance): **Full** (big buttons + captions) or **Simplified** (one 34 px line, no captions, big buttons become icon + label). **Automatically one-line when the window is under 600 CSS px tall**; the saved choice returns when taller. |
| RIB-11 | **Collapse the ribbon** (Ctrl+F1, or Settings ▸ Appearance checkbox): only the QAT and tab row show; clicking a tab expands it again. |

### 3.3 File menu

| ID | Feature |
|---|---|
| FIL-01 | **File menu** (one column, 380 px, `role=menu`, keys right-aligned as dim `<kbd>`; a full-window catcher closes it; **Alt+F** opens it except in a terminal or with a modal open, Esc closes): **New session** `Ctrl+N` · **Open project folder…** · heading RECENT PROJECT FOLDERS (up to 8; name + dim path) · ── · **Go to the project folder** · **Copy conversation as Markdown** · **Import profile…** · **Export profile…** · **Backup state…** · **Restore state…** · ── · **Settings…** `Ctrl+,` · heading COPILOT CLI ACCOUNT: <login \| not signed in> · **Sign in…** / **Sign in another account…** · **Sign out…** · **Doctor…** · **About Simple Harness** · ── · **Exit**. |

### 3.4 Command palette ("Go to…")

| ID | Feature |
|---|---|
| PAL-01 | **Ctrl+K** (or QAT/Home **Go to…**) opens/closes a modal palette, 640 px wide at 8 vh from the top: input "Search commands, settings, sessions and transcripts"; prefix links under the box `> commands  # settings  @ sessions  ? transcripts` (click types the prefix); a count line "N groups · M results". |
| PAL-02 | Four groups in order: **COMMANDS** (every visible, enabled registry command with its keys, incl. the 4 themes and Simple / Power with the current one disabled, Next / Previous session that needs you, one entry per waiting item, listed first: *Answer the question (…)*, *Review pending permission (…)*, *Open the failed turn (…)*, *Open the stalled turn (…)*, *Open the finished turn (…)*; commands with `palette: false` such as Next tab, Go to tab N, Next pane, Move the tab, Go to the prompt box, Close/Esc, Layouts, Next layout and **Sign out…** are never listed); **SETTINGS** (only when you type or after `#`: every setting as *Page › Setting* with its current value; Enter opens Settings at that control with its disclosure open); **SESSIONS** (up to 12, 60 with `@`, with attention state such as *Waiting for permission*, *Question*, and age); **TRANSCRIPTS** (from 3 characters, debounced 250 ms: up to 4 conversation-search hits, 20 with `?`; plus, for any typed text, *Search conversations: <text>* which opens the search tab). |
| PAL-03 | Matching: every query word must appear in the row's label + search words; the first matched word is drawn bold-underlined. |
| PAL-04 | Keys: ↑↓ move; Enter runs / opens (a transcript hit opens the session **at the hit**); **Ctrl+Enter** opens the selected session or transcript in a new tab, or goes to its tab (same as Enter on other rows); Esc closes. Footer: "↑↓ move · Enter run / open · Ctrl+Enter open in a new tab" and "Signed in as **x**" or **Sign in…**. |
| PAL-05 | Account commands in the palette: **Sign in to GitHub…** (signed out), **Sign in another account…** (signed in), **Accounts**. **Sign out…** is a registry command but `palette: false` (File menu and status-bar account menu only). **Ctrl+Shift+P** = *Change permissions for this session…* (focuses the composer's Permissions list and opens its picker; "Open a session first" toast without one). |

## 4. Themes, appearance, accessibility

| ID | Feature |
|---|---|
| THM-01 | **Four themes**, skins only (identical layout): **Classic** (default; soft blue/grey, accent `#005a9e` QAT, gradient section headers, green big / blue small ribbon icons), **Light**, **Dark**, **High contrast** (black, white text, yellow focus and selection, every text pair ≥ 7:1). Chosen in View ▸ Theme, Settings ▸ Appearance or the palette; global to all windows. |
| THM-02 | **Design tokens**: every colour comes from one token set per theme (surfaces, text, accent, status, syntax `--hl-*`, avatar `--avatar-1..12`, shades). The native title bar (DWM caption/text colours) and the terminal palette follow the theme (High contrast has its own terminal palette and title bar). |
| THM-03 | **Windows contrast themes** (`forced-colors`): tokens map to system colours; every colour-only state gets an outline, underline or glyph; the focus ring is `Highlight`; active tab, selected ribbon tab and status dots get a border or mark. |
| THM-04 | **Zoom** of the content via native WebView2 zoom: steps 80 / 90 / 100 / 110 / 125 / 150 / 175 %, default **100 %**; View ▸ Zoom, Settings ▸ Appearance, Ctrl+= / Ctrl+- / Ctrl+0 (= 100 %), status-bar zoom click. Nothing renders below 11 px. Chrome stays at 100 % (`zoom: 1/z` counter-zoom): ribbon, status bar, tab strip, menus, toasts, tooltips, setup banner; left pane, conversation, composer, right pane and dialogs zoom. |
| THM-05 | **Density**: **Comfortable** (default) or **Compact** (smaller font, tighter rows everywhere; hides the third line of email rows). |
| THM-06 | **Animations**: **Follow Windows** / **On** (default) / **Off**, for the working icon, green working dot, question pulse. On animates even when Windows animation effects are off. |
| THM-07 | Selected rows stand out in every section; the active Work section gets a 4 % accent tint and a 2 px inset accent bar. |
| A11Y-01 | **F6 / Shift+F6** cycle focus through left pane, conversation, right pane, status bar (and the Attention Center when open); hidden panes are skipped; each pane remembers its last focused control. |
| A11Y-02 | **Roving focus**: ←/→/↑/↓, Home, End within the left-pane lists, ribbon tabs, right-pane tab bar, tab bars and the conversation. Enter on a focused row, tab or section header opens / toggles it. |
| A11Y-03 | **One focus ring**: a 2 px accent outline on the focused control everywhere. |
| A11Y-04 | **Modal dialogs** (palette, Automations, Send to, Add to My items, Add work type, the conversation picker of a messaging work type, confirm dialogs, close and link dialogs, Import profile, What's new, Update, About): `role=dialog aria-modal`, accessible name, focus moves in, Tab wraps inside, Esc closes, focus returns. Every dialog opens **centred** and is **movable by its title bar** (≥ 40 px stays on screen; position never remembered; it re-centres each time). The palette stays at the top. |
| A11Y-05 | **Screen-reader announcements**: two live regions announce outcomes only (toasts, turn finished / failed, a question, connector down / up, setup and update milestones, the Ctrl+J target), at most one message per 2 s; streaming transcript text is never announced. Icon-only buttons and fields have accessible names. |
| A11Y-06 | **Clear ×** in every filter and search box (left-pane search, conversation picker, palette, Commands menu, terminal find, Skills / Agents view search, Skills hub Find, Connectors editor search): shown while the box has text; a click or Esc clears it and keeps the caret; Esc on an empty box keeps its normal meaning. |
| A11Y-07 | Primary buttons keep their label on hover; status and badges never rely on colour alone. |

## 5. Project folders and command line

| ID | Feature |
|---|---|
| PRJ-01 | A **project folder** is the folder a window works in. It owns its window, tabs and order, active tab, automations and their run history, chains, drafts, pane widths, left-pane mode, collapsed sections, per-tab view overrides, refresh intervals and work-type filter toggles, stored in `<ws>\.simple-harness\workspace.json`. Global state (session metadata: permissions, model, name, engine, agent, pins; My items; theme, zoom, density, animations, UI mode; view defaults; hints; instructions; favourites) is in `~\.simple-harness\global.json`. |
| PRJ-02 | **One window per project folder**: launching one that is already open brings its window forward (instance file `<ws>\.simple-harness\instance.json` holds the owner PID / HWND) and exits. |
| PRJ-03 | `harness.exe` with no argument opens the most recently used project folder if it still exists, else the **Default project folder**. MRU list `~\.simple-harness\workspaces.json` (cap 15). |
| PRJ-04 | `harness.exe .` opens the current folder; `harness.exe Name` opens `.\Name` relative to the current folder (created if missing); `harness.exe <full path>` opens that folder (created if missing; a missing drive or share is refused). |
| PRJ-05 | Other CLI modes: `backup [file.zip]`, `restore <file.zip> [--out F]` (BAK), `--setup [--step welcome\|location\|check\|install\|connectors\|signin\|finish]`, `--install …`, `--uninstall …` (§29), `--doctor --out F`, `--doctor-fix ID [--opts JSON\|@file] --out F` (JSON result, exit 0 = core OK / fix OK). |
| PRJ-06 | **Open project folder** dialog (File ▸ Open project folder…, Home ▸ Open folder…): a full path only (`X:\…` or `\\server\share\…`; a new folder is created; a plain name is refused with a toast); **Browse…** (starts in the parent of this window's folder); **Recent** list with a "this window" badge. Opens the folder in a new window (or focuses its window). |
| PRJ-07 | **Default project folder** (Settings ▸ Project folder; config `defaultWorkspaceRoot`, default `~\_SimpleHarness-home\Default`): **Change…** picks an existing folder, **Default** resets it. The page also shows this window's project folder with **Go to project folder** and **Open project folder…**. |
| PRJ-08 | **Go to the project folder** (File menu, Home ▸ Explorer, status-bar folder click) opens it in Explorer. |
| PRJ-09 | **Item folders**: ▶ on a work item starts the session in a folder under the project folder, created on demand and reused, marked with a hidden `.simple-harness-item` file: `<ws>\<typeId>-<slug>` for every work type (slug from the item's title or id, made path-safe; a definition's `itemFolder` template may override it, 04 §2.10); the item snapshot `item.json` is written into it (HOOK-GEN-12, 04 §7.6). Git repos start in the repo folder itself; a My items folder connector or folder item starts in that folder (MYI-06). |
| PRJ-10 | Window title shows the project folder name (WIN-03); the status bar shows it (SB-02). |


## 6. Sessions list

The left pane, top to bottom: **Needs attention**, the mode switch **[💬 Sessions | ✉ Work]** (`role=tablist` "Left pane mode", plus a collapse-to-rail button; mode remembered per window as `workspace.json leftMode`), **one search box** for the current mode, then the mode's sections.

| ID | Feature |
|---|---|
| SES-01 | **Needs attention** (always on top in both modes, always rendered; when nothing waits only its header shows, dimmed, with count 0 and no rows or hint): one row per session that needs you, with a reason chip — **? Question**, **⛨ Permission** (a pending permission card), **✕ Failed**, **⏸ Stalled** (no event for 10 min, or sub-agents cancelled at the CLI cut-off), **✓ Finished** (ended while you were elsewhere, unread) — then title and age; ordered question, permission, failed, stalled, finished, longest-waiting first (= Ctrl+J order). Header shows ⚑, the count and a "next `Ctrl+J`" hint. Enter / click focuses that tab and scrolls to the question or the newest message. The sessions also stay in their own sections. It is the compact view of the Attention Center (ATT-01). |
| SES-02 | **Search box**: placeholder "Filter sessions… (Enter: search conversations)" in Sessions, "Filter work items…" in Work. In Sessions it filters every session on disk and the last row reads "⌕ Search conversations for '<q>'" (`Enter`), which runs SES-12 inline. While a query is typed every section keeps its header with count 0 (Pinned shows its 0 header only while filtering). Esc clears it. |
| SES-03 | **Sections** (stable ids): **📌 Pinned** (`pinned`) · **Live** (`live`) · **Started here** (`hosted`) · **History** (`history`). Each section header: chevron, icon, name, count, a `⟳ · Xs ago` refresh button; right-click sets the refresh interval. Default intervals: Live 10 s, Started here 30 s, History 30 s. Timers pause while the window is minimised. |
| SES-04 | **📌 Pinned**: pin from a row's hover pin, the tab's 📌, Ribbon ▸ Session ▸ Pin / Unpin, the row menu or the palette. Listed first; never filtered by type chips; drag to reorder (2 px accent drop line); global to all windows. |
| SES-05 | **Live**: sessions a process holds right now (a live `inuse.<pid>.lock`, counted only while a Copilot CLI that started before the lock holds that PID). One flat list, newest activity first. Each row has a pill: **In use elsewhere** (CLI terminals, VS Code, other Simple Harness windows; read-only here; source tag; tooltip names the holder) or **Harness** (this window's warm ACP sessions and running turns). A session whose terminal tab is open (incl. Terminal Chat) is listed under Live. |
| SES-06 | **Started here**: idle sessions started in Simple Harness, by last activity. Rows have a ◷ Classic / ⚡ ACP engine mark and the section has **Classic** / **ACP** filter chips (none on = both) **[Power]**. × removes a session from this list (it stays under History). |
| SES-07 | **History**: every other session on disk (`~\.copilot\session-state`), with a source tag **CLI** / **VS Code** / **Harness**. Probe and test sessions are hidden (config `sessionHideClients` default `["harness-probe","probe"]`, `sessionHideNames`, `sessionHideCwds` regex lists); `sessionListLimit` (150) rows first, **Load more** adds 100. |
| SES-08 | **Type chips** filter Started here and History: one chip per configured work type (its `label`), then **Repo · General** (none on = all; default none; Settings ▸ Connectors ▸ Default filters sets the start state). |
| SES-09 | **Session row**: status dot (grey idle; orange glow = idle Live; **green glowing pulse** while Copilot works), title (ellipsis), optional pills (Live origin, source tag, engine tag **[Power]**, context % **[Power]**, queued count, ❓ ask dot), right-aligned age. Tooltip: session id and folder. Hover shows ▶ open and 📌 pin. Selected row: accent fill + 3 px inset bar + weight 600. |
| SES-10 | **Session label**: the Simple Harness name if renamed, else the `workspace.yaml` name (first line of a YAML block scalar), else its summary, else the first line of the first prompt, else the folder name. |
| SES-11 | **Row menu** (right-click): **Rename…**, **Pin / Unpin**, **Open** (+ **Reopen with terminal** for a Terminal Chat session). Opening a History or Started here session resumes it in Simple Harness as a hosted session; opening an **In use elsewhere** session shows it **read-only** and auto-refreshing, with *Open another terminal on it* offered. |
| SES-12 | **Search conversations** (Sessions search Enter, palette transcripts, or the search tab): full-text search of prompts and replies of every session using the CLI's own index (`~\.copilot\session-store.db` FTS5 `search_index`, read-only; compaction summaries included; tool output excluded). Words match as prefixes; `"phrases"`, `a OR b`, `-word`; other characters are literal (the query is always quoted for FTS5). Filters: period, folder, **you** (prompts) or **agent** (replies). Results grouped per session (best first, 5 matches each) with highlighted snippets. A click opens the session **at that turn** (located in `events.jsonl` by text and time; earlier history is loaded first if needed) with the find bar open on the words. Archived or deleted sessions are left out. |
| SES-13 | **Rename / Copy ID / Close tab** are also on Ribbon ▸ Session; **Copilot CLI: resume this session** is on the conversation header's Console ▾ (TRM-02). |
| SES-14 | A session held by another process cannot be sent to: the turn fails with "session is open in another copilot process … read-only"; no false CLI-cut-off banner is shown for such sessions. |

## 7. Starting a session

| ID | Feature |
|---|---|
| NEW-01 | **New session** (＋ on the tab strip, Ctrl+N, QAT, Home, File menu) opens a new-session draft tab whose composer has two extra rows (folder, name + instructions). |
| NEW-02 | **Folder** field with the 5 most recent session folders as suggestions (typing filters; ↑/↓/Enter/Esc), 📂 **Browse** (native folder dialog), a **★ favourites** select, ☆ save as favourite, ⚙ manage (Settings ▸ General), ⌂ make the default folder. Suggestions exclude per-item folders, Temp, `~\.copilot`, `harness-scratch` and `.simple-harness` folders. Default = Settings ▸ General ▸ default folder, else the project folder. |
| NEW-03 | **Name**: auto-suggested from the first context chip or `<folder> · MM/DD HH:MM` (italic dim until edited); editing keeps your text. A name containing `"` is passed to the CLI with `'` and kept as the label; control characters become spaces. |
| NEW-04 | Selectors with small captions inline to their left (hidden on a composer under 640 px): **Permissions** (Allow all / Read only / Scoped; starts at the default permissions; Allow all shown in amber), **Model** (Auto by default; "More models" optgroup), **Effort** **[Power]**, **Context** (Long — default — or Default; fixed at creation) **[Power]**, **Engine** (Default engine / ⚡ ACP / ◷ Classic) **[Power]**. Tooltips list every option with one line: Allow all — every tool runs without asking; Scoped — file edits, git/python and named read-only commands, no git push, anything else asks (ACP); Read only — no file edits, no shell commands; model price class hi / mid / low. Choosing Scoped selects ACP. |
| NEW-05 | **Instructions strip**: "Instructions · Global + <category> · standing N line(s) · startup …" with **Skip standing**, **Skip startup** (per session) and **Edit…** (Settings ▸ Instructions). |
| NEW-06 | The first prompt box is pre-filled with the category's startup prompt (INS-02); auto-send categories send it at once. **Start ▶** (label **Starting…** while it starts) runs the first turn. |
| NEW-07 | If the first turn fails, the tab returns to the form with everything kept and the error shown. |
| NEW-08 | **▶ on a work item** starts a new tab on that item in its item folder (PRJ-09) with the item as the first chip / artifact and the category's instructions. If a hosted session for that item already exists, a modal dialog asks first: **Continue it** (default) / **Start a new one** / **Cancel**. |
| NEW-09 | Simple Harness generates the session UUID itself and passes `--session-id` on the first Classic turn; the session's permissions, model, engine and agent are saved in `global.json` meta and updated on every send. |

## 8. Engines and permissions

### 8.1 Engines

| ID | Feature |
|---|---|
| ENG-01 | **Classic** engine: `copilot -p <prompt> --session-id <sid> --output-format json --no-color <policy flags> [--allow-tool=shell(harness-ask:*)] [--model m] [--agent a] [--effort e] --context long_context\|default [--name n]`, one process per turn, hidden (`CREATE_NO_WINDOW`), stdin null, cwd = request → the session's `workspace.yaml cwd` → `defaultCwd` → home. Stdout goes to `~\.simple-harness\turns\<sid>-<ms>.out.jsonl` (a file, so the turn finishes in the background even if Simple Harness closes) and is tailed every 80 ms; stderr to `.err.log`; noise event types (`session.skills_loaded`, `assistant.tool_call_delta`, `session.background_tasks_changed`, `session.mcp_servers_loaded`, `session.tools_updated`) are dropped. Stop = kill the process tree. A Classic turn on a session with a warm ACP process ends that process first (never two writers). Turn logs are pruned after 3 days. |
| ENG-02 | **ACP** engine: one warm `copilot --acp` process per session speaking JSON-RPC 2.0 over stdio: `initialize` (90 s) → `session/load {sessionId,cwd,mcpServers:[]}` (300 s; replayed history dropped) → per turn optional `session/set_config_option` for `agent` and `reasoning_effort` (60 s) → `session/prompt` (no timeout). A follow-up turn takes about 4 s instead of 16–30 s. Streaming: `agent_message_chunk`, `tool_call_update` partial output (tail 12,000 chars) and `agent_thought_chunk` (reasoning) are merged with the live `events.jsonl` tail (120 ms). Unsupported incoming methods get JSON-RPC error -32601 "Simple Harness does not support <method>". |
| ENG-03 | **Engine per session**: chosen in the new-session Engine box (default from Settings ▸ Sessions & models ▸ Session engine; **Classic** unless changed), frozen after the first turn and shown as a pill **⚡ ACP** (green when warm) or **◷ Classic** **[Power]**. Choosing **Scoped** on a Classic session moves it to ACP permanently. |
| ENG-04 | **Engine routing rule**: a turn runs on ACP when its permissions are Scoped, or when the session is ACP and the turn is not unattended. So non-Scoped unattended turns (automations, chains, auto-continue) run on Classic, and **Scoped turns always run on ACP, unattended ones included** (an unanswerable permission card is then denied after the unattended timeout, PRM-07). |
| ENG-05 | **Long context, always**: the first turn of a new ACP session, and any turn that **changes the model** of an ACP session, run on Classic (`-p`, long-context tier, event `acp-via-p`); the warm ACP process is re-warmed in the background right after. The model is never changed over ACP. |
| ENG-06 | **ACP process key** = permissions + args + engine-rule flag + ask mode/timeout + standing-instructions hash: a turn whose key differs restarts the process before it runs. Agent and effort changes use `set_config_option` (no restart; effort re-applied after every load, keeping the long-context tier). |
| ENG-07 | **ACP start failure**: the turn runs on Classic with a warning; the session stays ACP. |
| ENG-08 | **Warm ACP cap**: at most N per window (default **8**, 1–64; Settings ▸ Sessions & models; about 250 MB each). When full, the least recently used idle process is ended — never one running a turn, one the agent wrote to in the last 20 s, or one whose session has open sub-agents (then the cap is exceeded). The page shows **Warm now** and **End all**. |
| ENG-09 | ACP lifecycle: opening an ACP session's tab keeps its process; closing the tab ends it now or after its running / queued turns. ACP processes are never put in a kill-on-close job and never tree-killed, so processes an agent starts with `detach: true` (password-manager tray, dev servers, apps) outlive Simple Harness; attached shells end with the process. |
| ENG-10 | ACP environment: `SH_SESSION_ID=acp-<nonce>` (mapped to the real session id through `<ws>\.simple-harness\asks\acp-<nonce>.sid`), `SH_ASK_DIR/MODE/TIMEOUT`, `SH_ACP_OWNER=<harness pid>`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` = existing + standing copy + `_engine-acp` rule + ask-rule dir, `PATH` with the exe dir first. Classic gets the same with the real session id and `_engine`. |
| ENG-11 | **Cancel** on ACP: `session/cancel`; open permission requests answered `cancelled`; the process is killed if still prompting after 5 s. |
| ENG-12 | **Orphan sweep**: warm hosts are registered in `~\.simple-harness\acp\<harness pid>.json`; at start, hosts of a dead Simple Harness whose session lock is still live are ended (`copilot.exe` only). |
| ENG-13 | **Max concurrent turns** `maxConcurrent` (config, default 4) sessions run at once; each session has its own FIFO queue (QUE-01). |
| ENG-14 | **Effort and Context**: each session has a reasoning **Effort** (Model default, or the levels the CLI offers, none … max; Classic `--effort`, ACP `reasoning_effort` option) and a new session a **Context** tier (Long default, or Default; Classic `--context long_context` always, `default` only for a new session that chose it). New sessions start with Settings ▸ Sessions & models ▸ Defaults for new sessions. |
| ENG-15 | **Discovered models**: model boxes (composer, ribbon) list what the CLI offers the account, read from an ACP reply: **Auto** and the latest Opus, Sonnet, Gemini and GPT on top (highest version, then price class; `-codex` variants never count as latest), each with a price tag (`· hi` / `· mid` / `· low`); the rest under "More models". A hidden probe (`copilot --acp`, client name `harness-model-probe`, throwaway session closed and purged from disk and the session store, never listed) runs 20 s after start unless the list is under 10 min old, then every 24 h (`modelDiscovery:false` disables). A warm session's `session/load` reply refreshes it too. Cached in `~\.simple-harness\models.json`; **Refresh now** in Settings. Fallback = config `models`. |
| ENG-16 | New sessions start on **Auto**, passed explicitly as model `auto`. A saved model (session, automation) that is no longer offered runs on Auto with a one-time notice. |
| ENG-17 | **Custom agent per session** (`/agent`, CMP-08): Classic `--agent <name>`; ACP `set_config_option agent`. Name validated `[A-Za-z0-9._-]{1,80}`, not starting with `-` or `.`. |
| ENG-18 | **Turn end**: open questions of the session are withdrawn, context usage is read, the red-line flag computed, the slot released, `end` emitted, the next queued request started. |
| ENG-19 | **Stuck "Working" repair**: when `events.jsonl` shows the turn's end and no copilot process has held the session for 30 s, the tab is marked finished (logged to `~\.simple-harness\turns\harness-notes.log`). |
| ENG-20 | **Stall warning**: a running turn with no new event for 5 minutes and no tool call or sub-agent of its own in flight shows "⚠ No activity for N min: the model call may be stuck (last event <time>)". |
| ENG-21 | **Auto-continue**: when a sub-agent is cancelled at the Classic CLI cut-off (`copilot -p` exits ~10 min after the main agent goes idle), or a Classic cut-off follows a transient network error (exit code 1), Simple Harness continues the turn automatically, at most 2 times in a row; then a **Continue** button shows. |
| ENG-22 | **Recover from network errors** (Settings ▸ Sessions & models, default on): a transient model error (connection reset/closed, TLS EOF, timeouts, HTTP 429/502/503/504; never sign-in, quota or content errors) while sub-agents run shows one warning naming them and sends nothing (a new prompt would cancel them); on Classic it gives the idle cut-off time and recommends ⚡ ACP for long delegations. A turn that failed on such an error with no sub-agents gets **Retry** (toast + line under the conversation) that re-sends the last prompt. |
| ENG-23 | **Recovered sub-agent reports** (Classic): after a Classic steer or Stop ends the process, Simple Harness reads `events.jsonl` and adds to the next prompt "Sub-agent X (id) finished while the previous process was stopped. Its final message: …" (or a note that it was still running and did not finish); each is reported once. |

### 8.2 Permissions

| ID | Feature |
|---|---|
| PRM-01 | Three levels, labelled **Allow all**, **Read only**, **Scoped** everywhere (composer, ribbon, session badge, Settings, wizard, toasts): Allow all = `--allow-all --no-ask-user`; Read only = `--deny-tool=write --deny-tool=shell --no-ask-user`; Scoped = `--allow-tool=write --allow-tool=shell(git:*) --allow-tool=shell(python:*) --deny-tool=shell(git push) --no-ask-user` plus the runtime rules below. Config `policies`; an unknown policy is treated as read-only. |
| PRM-02 | **Default permissions for new sessions** (`defaultPolicy`, default **allow-all**): Settings ▸ Sessions & models (one radio line per level: label, a **Recommended** chip on Allow all, a dim one-line meaning; note that Scoped asks only on ACP; the wizard's Finish page chip reads *Recommended: most skills need it*) and the setup wizard Finish page. Applies to sessions started from then on, queued prompts and automations that name none, and Terminal Chat. Toast "New sessions start with …" on change. |
| PRM-03 | **Change permissions** of the current session: Ribbon ▸ Session gallery, composer Permissions box, Ctrl+Shift+P. Applies to the next turns. Scoped is ACP-only: choosing it on a Classic session switches the session to ACP; a Classic session otherwise offers Allow all and Read only. |
| PRM-04 | **Scoped on ACP — permission card**: Simple Harness keeps the CLI's `session/request_permission` open and shows a card above the composer: *Copilot wants to run a command* (or *Copilot asks to use a tool: X*), the exact command, the folder, and "not in your always-allowed commands". Buttons **Allow once** (Alt+O), **Allow this exact command for this session** (Alt+S; a pending question keeps Alt+S), **Deny** (Alt+D; the CLI ends the turn), and **Always allow commands starting with X** (saves the prefix to config `permissionRules` and allows this one once). Keys act on the active tab's target card. |
| PRM-05 | **Runs without asking** under Scoped: file edits; `git` (except push) and `python`; named read-only commands — named `Get-` commands (`Get-ChildItem`, `Get-Content`, `Get-Item`, `Get-Location`, …), `Test-Path`, `Select-String`, `cd`/`Set-Location`, `ls`/`dir`, `cat`/`type`, `git status/log/diff/show`, `python -m <skill> --help` — never with a `>` redirect; and saved prefixes. `harness-ask` is always allowed. **`git push`** and anything that could hide one (`git -c …`, `git -C <dir> push`) is **always denied**. |
| PRM-06 | **Compound commands**: on ACP no shell allow rules are passed to the CLI; Simple Harness splits each command at `;`, `&&`, `\|\|`, `\|` and new lines outside quotes and allows it only when every part is allowed; anything it cannot split safely is asked, never auto-allowed. Never savable as always-allowed: interpreters (e.g. `python`), script hosts (`pwsh`, `cmd`, …) and commands that run or define other commands (`iex`, `Start-Process`, …); for them, and unsplittable commands, the always-allow option is not offered. |
| PRM-07 | **Unattended permission timeout** (`permissionTimeoutMin`, default **2**, 1–60; Settings ▸ Agents & automation ▸ Permission requests nobody answers): a card in an open, recently seen tab waits with no limit; otherwise (and in unattended turns) it is denied after the timeout. The last 10 timed-out denials are listed in the Attention Center. |
| PRM-08 | Every answer adds a transcript note — *✓ Allowed once*, *✓ Allowed for this session*, *✕ Denied*, *✕ Denied after N min, nobody answered*, *✕ Not answered* — and a JSON line in `~\.simple-harness\permissions\<session>.jsonl`. |
| PRM-09 | **Always-allowed commands** (Settings ▸ Sessions & models): the read-only chips, your saved prefixes with ×, and "git push · always denied". |
| PRM-10 | **Classic Scoped rules** (applied to the Classic `-p` turns of Scoped sessions, i.e. first / model-change turns): read-only commands and saved prefixes as `--allow-tool=shell(<cmd>:*)`, git deny flags (all `git push` spellings; `git -C <dir> …` refused), global denies; an unlisted command is refused (Classic cannot ask). |
| PRM-11 | ACP permission requests under **Allow all** / **Read only** that the flags do not allow are answered Deny and show as a red `Denied: …` step; a denied tool ends the turn (the ACP engine rule tells the agent not to retry next turn and to explain what was needed). |
| PRM-12 | **Read-only ask fallback**: when shell is denied the `harness-ask` helper cannot run; the agent ends its turn with a fenced `harness-question` block instead, shown as a question card (no countdown; Skip dismisses), and the answer is sent as the next prompt. |
| PRM-13 | An automation step that needs a permission nobody can give fails the run with *failed: permission denied (unattended)* (or *failed: permission denied by a rule*). |

## 9. Conversation view

| ID | Feature |
|---|---|
| CNV-01 | **Conversation header**: name (14 px bold), state text ("Working · step 3"), id and folder on one line (cut with …). Chips: **Sub-agents** chip (SUB-01), engine pill **[Power]**, cache chip **[Power]** (CTX-04). Right side: **Live steps** (opens the Steps tab), **Stop** (while running), **Console ▾** (header variant, TRM-02), relay pills (RLY-03), **🔔 Notify when done** (per-tab notification override), a `?` help link; on a session started on a work item, an item button (the work type's icon and label, e.g. **✉ Email**) that opens the item in the right pane; on a session bound to a messaging conversation, a conversation button that opens its transcript (HOOK-MS-06). |
| CNV-02 | **Streaming turns**: your prompt on the right ("You · 13:02", surface-user fill, 10 % left margin; a steer message has a 3 px accent left border); Copilot's reply on the left ("Copilot · 13:02 · <model>", dashed border while streaming); a typing indicator. |
| CNV-03 | **Markdown**: tables (1 px borders), code blocks, inline code, blockquotes, links. The "Context items attached by the user" header the app adds to prompts is stripped for display. |
| CNV-04 | **Syntax highlighting** of code blocks by fence tag, VS Code Light+/Dark+-like palette per theme from `--hl-*` tokens; untagged blocks auto-detected only when clearly PowerShell, Bash, Python, JSON, YAML or XML; over 200 KB or 5,000 lines: plain with a note. Code blocks have a hover toolbar (Copy, drag grip). Copy, drag and → prompt give plain text. |
| CNV-05 | **Working steps roll-up**: each turn's narration, tool calls, sub-agent messages and notes fold into one collapsed **▸ N steps · <preview of latest step>** element (live name in green); only your prompt and the final answer stay visible. A failed step keeps its own red error note and the group adds a red "· N error(s)" and a red left border (the group itself does not turn red). |
| CNV-06 | **Tool cards**: ✓ name + arguments; output in a scrolling `<pre>` capped at 320 px; 2 px left line (green while pending, red on failure). Arguments coloured: a PowerShell or Bash command in its grammar, the rest as JSON; results plain. **Compact tools** folds runs of tool calls into one line. |
| CNV-07 | **Sub-agent labels**: messages from sub-agents read *Sub-agent · name*; start and end lines show inside the steps; a failed sub-agent shows "✗ sub-agent failed: name: error (transient / permanent; it did not finish, files it changed may remain)". |
| CNV-08 | **Show toggles** (View ▸ Show): Tool calls, Skill loads, Sub-agents, Notifications, Session events, Compact tools — global defaults with a per-tab override (**This tab**), reset by the **reset tab** link / *tab view* badge. Errors are always shown. |
| CNV-09 | **Per-message buttons** (on hover): **Copy**; **Read aloud** 🔊 toggle (reads ⏹ while playing; a click stops it; 🔊 on another message switches; whole text read in chunks; code blocks read as "code block omitted"); **Send this reply to another session** (SND-01). |
| CNV-10 | **Auto-read** (View ▸ Speech) reads new replies of the active session aloud, queued so none is skipped. Status-bar **■ Stop reading** stops everything. |
| CNV-11 | **Waiting line** (amber): names the background agents and counts down to the CLI cut-off (red and bold when close). **Cancelled note**: "sub-agent cancelled at the CLI cutoff" with **Continue**. **Failed** line: red "Background agent … failed" with **Resume work…** (SUB-04). The last error of a turn shows as an error card (ERR-01). Footer: "turn N · M items". |
| CNV-12 | **`!` PowerShell blocks** sit in the conversation by time: command, folder, output, exit code, duration, marked **not sent to the agent**, with **Add to prompt**, **Copy**, **Re-run**, **Stop** (while running) and × remove. Stored per session in `~\.simple-harness\shell\<session>.json` (last 50, output cut at 64 KB), survive a restart, never written into the Copilot session. |
| CNV-13 | **Find in the conversation** (Ctrl+F): a find bar over the open session; every match highlighted, tool arguments and output included (the current match's collapsed group or tool call opens); Enter / Shift+Enter or ▼ / ▲; "3 / 17" counter; Esc closes. Only the loaded part of a large session is searched. |
| CNV-14 | **Copy conversation as Markdown** (File menu). |
| CNV-15 | **Read-only view** of a session held elsewhere: the composer is replaced by an orange read-only line; the view refreshes automatically. |

## 10. Composer

| ID | Feature |
|---|---|
| CMP-01 | Textarea (3 rows, `aria-label` "Message to Copilot"). Placeholder **Message Copilot…** (key help in its tooltip), **First prompt for the new session…** on a draft, **Answer…** while a question is pending (amber border and halo; the box shows which question card it answers). **Enter** sends, **Shift+Enter** new line. |
| CMP-02 | **↑/↓ prompt history** per session, newest first, only when the caret is on the first / last line; ends back on your draft; **Esc** returns to the draft. |
| CMP-03 | **Chips** = context attached to the prompt: files, URLs, work items of any work type, My items rows, skill/agent cards, artifacts. Each chip shows a number badge `#1`, `#2`… (renumbered on removal), the kind in bold, a label and ×. The prompt embeds them under a "Context items attached by the user" header with the same numbers (`#1 [file] C:\x.pdf`), so prompts can say "#1: summarize; #2: compare with #1". |
| CMP-04 | **Drag and drop** onto the composer (dashed accent outline + label "Drop to attach as a chip · hold Shift to insert as text (files: an @path)"): from the conversation (links, code blocks, selected text), the right pane (artifact chips, the title), left-pane rows, skill and agent cards. A drop becomes a chip; **Shift** inserts the plain-text reference (`@path`, URL, `[<title>](item:<typeId>/<itemId>)`). **Paste or drop files and images** from Explorer: saved under `~\.simple-harness\attachments\` and attached as file chips; **Shift+drop** inserts an `@path` (of the saved copy, quoted when it has a space) at the caret. After any drop the caret returns to the box and the app window comes to the front. Drops onto a read-only composer are refused. |
| CMP-05 | **＋ on a work row** adds it to the **active** session as a chip: the item link `item:<typeId>/<itemId>`, its title, URL and mapped fields (04 §7); the full item (e.g. an email body) is not pasted. |
| CMP-06 | **Control row** (never wraps): captions **Permissions** (Allow all amber), **Model**, **Effort** **[Power, or when ≠ default]**, **Context** / **Engine** (new sessions only, **[Power]**) — or the engine pill after the first turn —, 🎤 dictation, an `Esc Esc` hint while running, and the **primary button**. On a narrow composer the `Ctrl ⤳` hint goes first (< 560 px), then the captions (< 640 px); the button never shrinks. |
| CMP-07 | **Primary button**: **Send ▶** · **Start ▶** / **Starting…** (draft) · **Queue ▶** while a turn runs · **Steer ⤳** while **Ctrl** is held and steering is possible (a dim `Ctrl ⤳` hint beside it; Ctrl+click on Queue ▶ also steers; Ctrl state resets when the window loses focus) · **Answer ▶** when a question is pending. Tooltip: "a turn is running: Enter queues · Ctrl+Enter steers". |
| CMP-08 | **Slash commands**: `/` as the first character of an empty box, or **Ctrl+Space**, opens the **Commands** menu (filtered as you type; ↑/↓ Enter; Esc closes, Esc/Backspace in a sub-list goes back) with exactly four commands: **`/agent`** — searchable list of custom agents (name, description); picking one runs this session's next turns as that agent, shown as a 🤖 badge in the composer whose × (or *No agent*) clears it; saved with the session (a draft keeps it until its first turn); **`/agents`** — opens the Custom agents view; **`/skill`** — searchable skill list; Enter inserts "Use the `<name>` skill: " at the caret, **Ctrl+Enter** (or the row's terminal icon) opens the skill's terminal (SKL-06); **`/skills`** — opens the Skills hub. |
| CMP-09 | **`!` PowerShell**: a `!` as the first character shows a **PowerShell** badge; Enter (or **Run ▶**) runs the rest in the session's folder with no model: a new `pwsh` (else Windows PowerShell) with your profile, no keyboard input, UTF-8 output (1 MiB cap), allowed while a turn runs; result as CNV-12. A prompt that must start with `!` is sent as `\!…` (backslash dropped). |
| CMP-10 | **Switch warning**: changing the model or effort of an existing session whose prompt cache is warm (or unknown) asks "Switching to X rewrites ~Nk tokens (~N credits)" with **Switch** / **Cancel**; a cold cache switches at once. |
| CMP-11 | **Compact first?**: a prompt to an idle session whose prompt cache has expired and whose context exceeds the threshold (default 200k tokens) asks "Cache expired, <N>k context: compact first?" with **Compact and send** (`/compact`, then your prompt) and **Send as is**. Mode in Settings ▸ Sessions & models ▸ Prompt cache: **Ask** (default) / **Auto** (compacts then sends) / **Off**; and the threshold. Skipped while the session runs or is live. |
| CMP-12 | **Caret returns to the prompt box** after every composer control: Permissions / Model / Engine dropdowns, Browse, favourite-folder controls, Instructions toggle and Skip boxes, a chip's ×, the first-turn error's ×, 🎤, the Commands menu, Send / Queue / Steer / Answer. Text inserted from the menu leaves the caret at its end. Ctrl+L puts the caret in the box from anywhere (not in a terminal). |
| CMP-13 | **Resizable**: drag the grip on the box's top edge from 3 lines up to 40 % of the centre pane (re-clamped on window/zoom change); one height for all tabs, kept across restarts; double-click the grip resets it. |
| CMP-14 | **🎤 push-to-talk** using WebView2 speech recognition (`en-US`); where unavailable a toast says "Voice input is not built in. Use Win+H (Windows dictation)." |
| CMP-15 | Every send writes the composer's permissions / model choice into the session meta (the pick persists). |

## 11. Queue, steer, stop

| ID | Feature |
|---|---|
| QUE-01 | **Queue**: prompts sent while a turn runs (Enter or **Queue ▶**) are listed above the composer (max 180 px, numbered `1.`, `2.`): each can be edited (Enter saves, Esc cancels), moved up / down or removed (×, with Undo); **Clear all** (with Undo). The queue is versioned so an edit never clobbers a prompt that has just started. Home ▸ **Clear queue (n)** clears it too. |
| QUE-02 | **Red-line hold**: queued, scheduled and chained prompts pause while the session's context is at red (CTX-02); a prompt you type while idle still goes through. |
| QUE-03 | **Gentle steer** (Ctrl+Enter while a turn runs, or Ctrl + **Steer ⤳**): the correction is held and sent at the next tool boundary. The **steer strip** reads "Steer waiting for the current step (tool · Ns)" with **Interrupt now** and **Cancel**; the text stays editable until sent. ACP sends it as a mid-turn `session/prompt`; Classic queues "Correction to my previous request (the turn was stopped after step N): <text>. Continue from where you were." at the front (plus any recovered sub-agent reports, ENG-23), stops the running process and resumes; the stopped turn shows no error. |
| QUE-04 | While any background sub-agent runs the steer is delivered through the cooperative inbox instead ("Steer waiting for N running sub-agents… in the agent's inbox"; the agent checks about every 90 s). |
| QUE-05 | **Interrupt now** sends at once and warns if it cancels running sub-agents; on Classic: "N background agents will be lost; their finished reports will be recovered". |
| QUE-06 | No steering while a question is pending: the typed answer is the steering channel (Ctrl+Enter then sends a normal prompt). |
| QUE-07 | **Stop**: QAT Stop, Home ▸ Stop, the conversation header Stop, the Attention Center's **Stop** and **Esc Esc** (twice within 1 s, prompt box empty, nothing else open) all behave the same: with no sub-agent running they cancel the running turn at once and withdraw its pending question; while sub-agents are running every one of them asks first in the app's modal dialog ("Stop the turn? N sub-agents still running (…) will be cancelled too." **Stop** / **Cancel**). |

## 12. Questions (harness-ask), cooperative inbox, relays

### 12.1 Questions

| ID | Feature |
|---|---|
| ASK-01 | Agents ask the user mid-turn by running `harness-ask "question" ["choice" …] [--recommend N] [--from NAME] [--timeout SECONDS]` or `harness-ask --file QUESTION.md [choice …]` (≤ 64 KB; UTF-8 with BOM dropped, or UTF-16 LE/BE with BOM; no NULs; non-empty; all positional args are then choices). The answer returns in the same turn as `USER ANSWER: <answer>`, or `NO ANSWER: <why>. Proceed on a stated assumption and say so in your final answer.` |
| ASK-02 | **Transport** (files, survives a Simple Harness restart) in `<ws>\.simple-harness\asks\`: `<rid>.req.json` (rid = 12 hex; sid, question, choices, from, pid, created, timeout, recommend, parkedUntil, slices; written atomically), `<rid>.ans.json` (`{answer,at}` or `{answer:"",skip:true,reason,at}`), `closed` marker. Simple Harness polls every 300 ms; a request whose helper PID died is removed (unless parked and not expired). Env: `SH_ASK_DIR`, `SH_SESSION_ID`, `SH_ASK_MODE` (`off` → "NO ANSWER: questions are switched off…", `unattended` → "NO ANSWER: this turn runs unattended…"), `SH_ASK_TIMEOUT` (default 1800 s, min 5). Outside a Simple Harness turn: exit 2; folder not writable: exit 1. |
| ASK-03 | **Warm-cache waiting**: one call waits at most 255 s, then parks the request (+10 min) and prints `STILL WAITING: no answer yet to question <rid> (<n> min so far); it stays open in Simple Harness. Keep waiting: run \`harness-ask --wait <rid>\` now…`; `--wait <rid>` takes it over (same card, no new card; an answer given in between is picked up). After ~90 min total a call waits for the rest in one go. No card is shown for a `--wait` call itself. |
| ASK-04 | **Question card** above the composer (amber border/tint): head "Copilot asks", waiting time / countdown, **Skip (Alt+S)**; the question's **first line is the card title** (links work; stays in view); Markdown body; an inline run of ≥ 3 markers ("(a) … (b) … (c) …", "1) … 2) …", "A. … B. …") in one paragraph is shown as a bulleted list; a long question scrolls inside the card so the choices and composer stay visible. Choices are pill buttons. Sub-agents' questions are labelled with the sub-agent's name (`--from`). |
| ASK-05 | **Numbered choices** (Settings ▸ Agents & automation ▸ Questions): `1.` (default), `1)`, `a.`, `a)` or none; typing just `2` or `b` then Enter picks that choice. |
| ASK-06 | **★ Recommended**: `--recommend N` (wins), else a choice ending in `(recommended)` (case-insensitive) gets an accent border, halo and **Recommended** badge. **Alt+R** takes it. A choice marked destructive is never picked by Alt+R or a number key. |
| ASK-07 | **Answering**: the composer switches to **Answer…**; Enter answers; **Ctrl+Enter** sends a normal prompt instead; **Skip** / **Alt+S** dismisses (the agent goes ahead on a stated assumption). Keys act on the active tab's target card. |
| ASK-08 | **Wait for an answer** (`askTimeoutMin`, default 30 min, 1–1440); after it the agent goes ahead on an assumption. **Allow agents to ask me questions during a turn** (default on) can be switched off. |
| ASK-09 | Only a `harness-ask` in command position makes a card (text in quotes or here-strings never does); a card whose shell finished without an answer line closes as *not asked*. |
| ASK-10 | Unattended turns (automations, chains, auto-continue) never wait: questions get NO ANSWER at once. |
| ASK-11 | A question survives a Simple Harness restart; **Stop** withdraws it; closing Simple Harness while turns run skips pending questions with "Simple Harness was closed, so nobody can answer; the turn keeps running" (not on Restart). |
| ASK-12 | **Notifications**: ❓ on the tab, the session row and Needs attention, the status-bar Attention entry, a 12 s warning toast, a taskbar flash, a Windows notification when the app is not in front (NTF-01) and Auto-read. Links in the card (work items, files, URLs) behave like conversation links; work items are cited as `[<title>](item:<typeId>/<itemId>)` and open in the right pane (LNK-05). |
| ASK-13 | An answer is never an approval for sending something or for destructive actions (stated in the engine rule). |

### 12.2 Cooperative inbox

| ID | Feature |
|---|---|
| INB-01 | `harness-ask --inbox` returns at once with `INBOX: empty` or `INBOX: <messages joined with " \| ">` and consumes them. Store `<ws>\.simple-harness\asks\<sid>.inbox.json` (`{"messages":[{id,text,created}]}`) with a create-new lock file (stale after 5 s, give up after 3 s). |
| INB-02 | Simple Harness posts to the inbox for: Sub-agents chip **Ask for status** / **Ask to stop**, steers held while sub-agents run (QUE-04), and relay notices (RLY-04). The engine rule makes the main agent check the inbox between its `read_agent` waits, forward `@<name>` messages to that sub-agent with `write_agent`, and report replies. A badge on the Sub-agents chip counts waiting messages. Nothing is interrupted. |

### 12.3 Detached relays

| ID | Feature |
|---|---|
| RLY-01 | An agent that starts a detached `copilot -p` relay registers it with `harness-ask --relay <session-id> [--status-file <path>] [--name <label>]` (→ `RELAY REGISTERED: …`; record `<relay>.relay.json`), and checks it with `harness-ask --relay-status <id> [--wait N]` (works outside a turn; waits ≤ 255 s polling every 3 s; prints `RELAY STATUS: RUNNING\|STALLED\|FINISHED\|EXITED - <name> (<id>)[: error]`, `STATUS FILE: … (last line: …)`, `NEXT: …`; exit 0, 1 no session, 2 bad id). |
| RLY-02 | **Relay state** from the relay session's own `events.jsonl` and lock files: live lock → running (stalled after 10 min without events); no events → running for 2 min after registration, then exited; error/abort after the last turn end → exited; turn end after the last user message plus shutdown → finished; otherwise exited "the process ended before its turn finished". |
| RLY-03 | **Relay pill** on the launching tab **[Power; exited/stalled also in Simple]**: "<name> · running 2h13m · last event 1 min ago" (+ the status file's last line), green **Finished**, red **Exited: <error>** (toast + **Resume** = detached hidden `copilot --resume=<id> -p continue` in the relay's folder without Simple Harness variables, log `~\.simple-harness\turns\relay-<id>-<ms>.out.log`) or amber **Stalled**. Click opens the relay's session (read-only while it runs); × removes a finished or exited pill. |
| RLY-04 | **Relays report back**: when a relay finishes, exits or stalls, Simple Harness tells the launching session once per change — "Relay <name> <state>: read <status file and> its final answer (session <id>), then continue." — as an INBOX line while its turn runs, else a follow-up prompt. Settings ▸ Agents & automation ▸ Relays: **Inbox + prompt** (default) / **Inbox only** / **Off**. |
| RLY-05 | **Launched by**: a relay's row and tab show the session that launched it (click opens it), from `~\.simple-harness\relay-lineage.json` (`{relays:{<id>:{parent,name,registered,notified}}}`, with a lock file), surviving finish, pill dismissal and restart. |

## 13. Sub-agents

| ID | Feature |
|---|---|
| SUB-01 | **Sub-agents chip** in the session header: "Sub-agents N running · M done" plus "· K failed" / "· K stopped" when relevant (a failed one counted once, as failed); Simple shows "**N helpers**". Built from the session's events (no agent involvement). Its panel lists each sub-agent: name, running / done / cancelled / stopped / **failed ✗**, elapsed time, latest step and recent steps, plus an inbox badge. |
| SUB-02 | **Ask for status** and **Ask to stop** (per sub-agent) go through the cooperative inbox (INB-02). |
| SUB-03 | **Delegation hands control back**: the engine rule makes agents launch sub-agents in the background, carry on with the user, wait with `read_agent` in slices of up to 90 s, and never end a turn while a background agent runs. |
| SUB-04 | **Failed sub-agents**: a sub-agent that fails outright (e.g. after the CLI's network retries) shows as **failed**, never as running or cancelled-at-cut-off, so auto-continue and Continue never relaunch it. Simple Harness shows its name, a short error (credentials redacted), whether it was a network error already retried, and that files it changed may remain. A red line (and a toast if it arrives while you watch) offers **Resume work…**: it puts a fresh hand-off in the prompt box (new background sub-agent with the original objective, the failure, check what is already on disk, do not repeat pushes / tags / releases / tickets / comments / emails / messages, re-run the checks) and sends nothing until you do. |
| SUB-05 | **Sub-agent defaults** (Settings ▸ Agents & automation ▸ Sub-agent models): per kind (explore, research, task, general-purpose, custom agents) the model and effort the engine rule tells the agent to pass on `task` calls when the prompt names none. Built-ins: explore and research = latest Sonnet at medium; task = latest Gemini Flash; general-purpose and custom = the orchestrator's model. Saved in `config.json defaults` (only what differs), with **Reset**. Also holds the Terminal Chat default (TCH-02). |

## 14. Context gauge, prompt cache, hand-off, credits

| ID | Feature |
|---|---|
| CTX-01 | **Context ring** on each session tab: green < 60 %, amber 60–85 %, red ≥ 85 %; the % on session rows **[Power]** and in the status bar **[Power]**. Tooltip: tokens / window, model, and the session's **5 largest tool results** (tool, size, turn). Usage from `events.jsonl` / `session-store.db` (`session.usage_checkpoint`, `assistant.usage`, compaction events, model change), read at every turn end and polled. |
| CTX-02 | **Red line** (0.85): queued, scheduled and chained prompts pause; a typed prompt still goes through. The composer shows "Context N%" with **Compact** (`/compact`), **Hand off** and **Send anyway** (runs the paused prompts). |
| CTX-03 | **Hand off**: the session writes a summary and a new "<name> (cont.)" session continues from it, taking over its queue, automations and chains (marked handed-to / handed-from); a repeat paused at red resumes after Compact or Hand off. |
| CTX-04 | **Cache chip** **[Power]** next to the ring: **⏱3:12** counts down while the prompt cache is warm, restarting at every main-agent model request (from the CLI session store) with the TTL of the model's last checkpoint (else 5 min Claude / 30 min GPT); **● active** while a turn runs or a question waits (Compact first? and the switch warning stay quiet then); **❄cold** after expiry. Tooltip: prompt split (system / tool definitions / conversation tokens, from `session.shutdown`) and this session's **cold rewrites** (requests that wrote > half their prompt to the cache) and their share of its cost. |
| CTX-05 | **Window size per model** table (Settings ▸ Sessions & models ▸ Context window and compaction) **[Power]**: Default and Long-context tokens per model plus `*`; editable; measured values marked; **Reset to defaults**. A limit the CLI reports after compacting wins. Lookup order: CLI limit → table[model][tier] → table[*][tier] → table[model].default → table[*].default. |
| CRD-01 | **AI credits** in the status bar: `Credits: 264k / 300k` (tabular numerals) from GitHub's Copilot quota endpoint (`copilot_internal/user`) for the signed-in account, cached 5 min; tooltip with exact numbers, remaining, reset date and the credential entry that worked (never the token); tries the next token when one is rejected (CLI Credential Manager entries `https://github.com:<login>.copilot-cli`, `git:https://github.com`, then `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`); bold red under 10 % left (≥ 4.5:1 contrast); click opens Settings ▸ Accounts and re-reads. |

## 15. Large sessions

| ID | Feature |
|---|---|
| LRG-01 | A large session opens on its most recent part with the line **Large session: showing the most recent part only.** |
| LRG-02 | **Load earlier** reads the previous chunk, repeatable to the start; the view stays where it was. A turn cut by the load rolls up into a collapsed group headed **Earlier part of this turn not loaded**, joined up when Load earlier reaches its start. |
| LRG-03 | **History loaded when opening a session** (Settings ▸ Advanced ▸ Conversation history): **6 MB** (default) / **25 MB** / **Whole session**; applies to tabs opened afterwards. |

## 16. Right pane: Artifacts, Steps, Help

### 16.1 Tabs and routing

| ID | Feature |
|---|---|
| RPN-01 | Tab bar **📄 Artifacts · ⇶ Steps · ? Help** (`role=tablist`, roving focus, collapse button at the far right). Each tab keeps its own content. A 7 px dot marks Artifacts when a turn updated it unseen. |
| RPN-02 | **Routing**: a link, file, left-pane row or artifact chip selects **Artifacts**; **Live steps** (header button, clicking *Copilot is working…* or a live steps header) selects **Steps**; F1, Help ▸ User guide / Getting started and an error card's **What is this?** select **Help**. A new turn never switches the tab or opens a collapsed pane; every user action opens it. |

### 16.2 Artifacts tab

| ID | Feature |
|---|---|
| RPN-03 | **Origin line**: "turn 4 · <session>" or "Opened from Work ▸ <section label>", and a **☐ Keep this open** checkbox that stops new turns replacing the current view. |
| RPN-04 | **Artifact chip strip**: one chip per item of the current turn (files and folders the turn named, as whole paths; work items it cited with `item:` links; URLs…), kind icon, ≤ 220 px, active chip accent-bordered; chips can be dragged into the prompt; right-click: Download ▾ etc. |
| RPN-05 | **Item header**: kind icon, path or title, then **↓ Download ▾**, **📌 Pin under My items**, **↶ Attach to the active session**, **↗ Open externally**, plus **Page / Summary** where relevant. Empty state: a dim italic hint. |
| RPN-06 | **Download ▾** (header and chip menu): into Downloads (or `SH_DOWNLOADS_DIR`) without overwriting (` (1)`), with *Show in folder*; **Download to…** = Windows Save As in the last used folder (`~\.simple-harness\download.json`). File = copy; folder = `.zip`; work item = `.json` (the fields its `get` returned); email attachment = the attachment file (fetched with `attachment`, 04 §4.1); My items row = `.json`; any web page = `.pdf` printed by the pane's signed-in WebView2. Temp `.harness-partial-*` files; names ≤ 120 chars. |

### 16.3 Viewers by kind

| ID | Feature |
|---|---|
| BRW-01 | **Embedded browser**: a native child WebView2 placed over the pane. **Web mode**: back, forward, reload; shows `Loading <host>…` instead of the previous page. Microsoft 365 / SharePoint SSO uses the Windows work account (PRD-08). |
| BRW-02 | **Locked mode**: when a work type sets `lockPaneToItemUrl` (04 §2), its item page opens **locked to the item URL** (that URL plus the same site's sign-in round trips) with a bar "Locked to <title>. Links elsewhere open in your browser."; any other top-level navigation is cancelled in the pane and opened in the default browser. **Page / Summary** switches to a native compact summary card built from the item's mapped fields. |
| BRW-03 | **Hide site chrome**: when a work type sets `hideSiteChromeCss` (04 §2), that CSS is injected at document start on the item URL's host only (to hide the site's header, sidebars and footer); it fails open. **Site navigation** on the pane toolbar shows the site's chrome again for that artifact. |
| EMV-01 | **Email viewer** (renderer of `email` work types, 04 §4.1): header block (16 px subject, from, to, folder), sanitised HTML body in a sandboxed shadow root with embedded images inline (caps: 1.5 MB inline images, 4 MB HTML, 500 KB text), attachments to save or preview (each fetched lazily with `attachment <id> <attId>`) and "+N embedded", "Draft · not sent" label when the provider marks the item a draft. Body links open in the default browser. Opening an email never marks it read. A cached email (HOOK-GEN-17) shows at once and, while the source is unavailable, with the dim label "Cached <M/D h:mm>". |
| EMV-02 | **Triage box** **[Power]** on the item view of every work type: buttons from the profile (neutral defaults **Done**, **Not mine**, **No action needed**, **Ignore**, **Clear**); dashed border, solid green when triaged; stored locally in `~\.simple-harness\triage-ledger.json` keyed by `<typeId>/<itemId>` (never written back to the source). **Noise row** **[Power]** (email work types only): **Not noise**, **Mark as noise**, **Apply noise rules** (HOOK-EM-04). |
| EMV-03 | A session started on a work item finds its item by `<typeId>/<itemId>` through the work type's `get` verb, then by a match in the section's last list; if the source no longer has it (or the work type was removed), a message says so and the session keeps working. |
| EMV-04 | **Conversation transcript** (renderer of `messages` work types, 04 §4.2): grouped bubbles (yours on the right with an accent tint), avatars (from `photo`, initials fallback), day dividers and a **Last read** divider; **Open externally** (when the conversation has a `url`), **Refresh**, **Start a session on it**; read-only, last N messages; from the disk cache with "Cached <M/D h:mm>" while the source is unavailable (HOOK-GEN-17). |
| FVW-01 | **File previews**: image, PDF, video (a binary `.ts`/`.mts` opens as video), audio, HTML (sandboxed iframe), Markdown, CSV/TSV (table, "7 rows · 4 columns"), text; code syntax-highlighted by extension (PowerShell, Python, Rust, YAML, JSON, XML, VBScript…). Text previews cut at 2 MB (marked truncated); media (image, PDF, video, audio) up to 40 MB, larger shows "too large to preview". **Open in its default app**; for a program or script it asks first ("… is a program/script. Opening it outside Simple Harness may run it. Open it anyway?"). |
| FVW-02 | **Folder manager** wherever a folder opens (chat links, artifact chips, My items, skill/agent **Folder**): **Details** (Name, Date modified, Type, Size, small type icons) or **Medium icons**; folders first then files, Name ascending; click a column to sort / reverse; **Show hidden/system files** (off); **Back / Forward / Up** (Up stops at the folder that opened the manager); opening a file previews it in place and Back restores selection and scroll. A program (`.exe .msi .com .scr .lnk .dll`…) click only selects it; scripts (`.ps1 .bat .cmd .vbs .js .py .sh`…) open as read-only text and never run. Row menu: Open (not programs) · Open outside Simple Harness (asks for programs/scripts) · Show in Explorer · **Open terminal here** · Copy path · Copy link (`file:///`) · Add to prompt (`@path`) · Download / Save as (`.zip` for a folder); drag a row into the prompt for `@path`; empty-area menu: **Open terminal here**, Copy path. A missing path shows "not found" with Copy path. |
| FVW-03 | **Repo** view: status, recent commits (8), remotes, **▶ Start session in this repo**. **Work item** (list work types: the item's mapped fields as a key/value table, or its `itemUrl` page in the embedded browser when set), **My items row** (key/value table) and **text** kinds. |

### 16.4 Steps tab and Help tab

| ID | Feature |
|---|---|
| RPN-07 | **Steps tab** (live step view) follows the active tab: the running prompt, elapsed time, the tool in flight with full coloured arguments, elapsed time and live output, the streamed reasoning (ACP only), the latest intent, running sub-agents with their current step, finished steps with duration and pass/fail. Last 10 shown with **Show all N steps**. Every step row opens to its arguments + output (a failed step shows its error); sub-agents open to their own steps. Freezes as *Turn finished*. |
| RPN-08 | **Help tab** (in-app user guide): header toggles **User guide** / **Features**; a search box (headings and full text, next / previous with Enter / Shift+Enter); a numbered **Contents** list of the guide's five parts — 1 Getting started · 2 Concepts · 3 Everyday tasks · 4 Reference · 5 Troubleshooting & FAQ — at levels 1–3; the rendered guide with its pictures. It reads `docs\USER-GUIDE.md`, `docs\FEATURES.md` and `docs\guide-img\*.png` installed with the app, so it always matches the version. **?** links throughout the app open it at one topic; old anchors keep working through an alias table. |

## 17. Links

| ID | Feature |
|---|---|
| LNK-01 | **Links never navigate the app window.** App artifact links (`data-art="kind\|value"`: work items, files, folders, http(s) URLs in conversation Markdown) open in the right pane (http(s) in the embedded browser), including links in question and permission cards. Any other link or a blocked navigation shows the dialog **Open this link outside Simple Harness?** with the URL in a monospace box. |
| LNK-02 | Every link carries its real target (a URL, or `file:///` for paths). **Right-click any link**: **Open in artifact pane** (disabled for non-http URLs), **Open outside Simple Harness** (disabled for an `item:` link whose item has no URL), **Copy link** / **Copy path** (files) / **Copy item link** (work items), **Open terminal here** (file and folder links: the embedded PowerShell tab in the folder or the file's folder). |
| LNK-03 | **File paths in chat**: a link covers the whole path, with or without trailing `\`, dots in folder names or an extension; trailing sentence punctuation excluded. Opening checks the disk (folder → folder manager, file → preview, missing → not found). |
| LNK-04 | **Markdown file links** keep the agent's label (`[label](file:///C:/...)`, `[label](C:\...)`); a **relative** link (`[x](docs/x.md)`) resolves against the session's folder and is a link only if the path exists; a **backticked bare file name** (`` `PROPOSAL.md` ``) is a link when that file exists in the session's folder; plain prose names are not linked. |
| LNK-05 | **Item citations** `[<title>](item:<typeId>/<itemId>)` open the work item in the right pane in its kind's renderer, resolved through the work type's `get` verb (04 §7); an unknown type or a failed `get` shows "not found" with **Copy link**. |

## 18. Terminal tabs and Terminal Chat

### 18.1 Terminal tabs

| ID | Feature |
|---|---|
| TRM-01 | Terminal tabs in the session tab strip (black `>_` chip): a plain shell (PowerShell 7, else Windows PowerShell 5.1), `copilot --resume <session>`, a new interactive `copilot`, or a skill terminal (SKL-06). Tab titles: `pwsh: <folder>` for a shell, `copilot: <session title>` for a resume tab, `copilot (new): <folder>` for a new `copilot`. ConPTY + xterm.js; they keep running in the background with their scroll-back, follow the tab's size, and end with their whole process tree (job object) when the tab closes or Simple Harness exits. `SH_ASK_DIR`, `SH_ASK_MODE`, `SH_ASK_TIMEOUT`, `SH_SESSION_ID`, `SH_ACP_OWNER` and `COPILOT_AGENT_SESSION_ID` are stripped from their environment (other `SH_*` and an inherited `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` pass through; a `copilot --resume` terminal gets `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` + the session's standing-instructions folder). pty commands are granted to the main window only. |
| TRM-02 | **Console ▾**: on Home (click = PowerShell tab in the project folder; menu **PowerShell**, **Copilot CLI (new)**) and on the conversation header (**PowerShell here** in the session's folder, **Copilot CLI (new)**, **Copilot CLI: resume this session**, **Open in external window** = new console window running `copilot --resume`). **Open terminal here** in folder manager and link menus. |
| TRM-03 | **Colours follow the shell's Windows default**, not the Simple Harness theme: PowerShell 7 = Campbell (`#0C0C0C`), Windows PowerShell = classic console blue (`#012456` / `#EEEDF0`), both with the Windows console 16 colours; High contrast theme uses its own palette. |
| TRM-04 | Keys in a terminal: Ctrl+C copies a selection (else ^C); Ctrl+V or right-click pastes (right-click with a selection copies in `copilot` tabs); Ctrl+Shift+F find (Enter / Shift+Enter, Esc); Ctrl+L clears (^L to the program); Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+Shift+PgUp/PgDn, Alt+1..4 / Alt+` still work for Simple Harness; other keys go to the program. |
| TRM-05 | **Clipboard (OSC 52)**: writes from a program (e.g. the Copilot CLI's own Ctrl+C copy) go to the Windows clipboard with a *Copied* toast; reads are refused; payloads over ~1 MB are ignored. |
| TRM-06 | **Shell integration** in the app's PowerShell tabs: a small hook after the user's profile (prompt themes such as oh-my-posh keep working; key bindings untouched) reports each prompt, command line, exit code, duration and current folder (OSC 133 / 633 / 7). The tab follows `cd`. |
| TRM-07 | Terminal events `pty-exit` / `pty-ended`; a closed tab's process ends. |
| TRM-08 | **Terminals come back after a restart**: open PowerShell and skill tabs (max 20) are saved with the project folder and start again at launch as new shells in their folders, with their Terminal Chat attached (no scroll-back; `copilot` / `copilot --resume` tabs are not reopened). |

### 18.2 Terminal Chat

| ID | Feature |
|---|---|
| TCH-01 | **Terminal Chat** is docked under every PowerShell terminal tab (not `copilot` tabs). **Collapsed by default**: one line with the context chips, a box to type in ("Ask about this terminal… (Ctrl+Shift+A in the terminal)"), **Ask**, **👁 Watch** (TCH-07) and **▴ Chat**; **▴ Chat** (or the first question) expands the conversation (about a third of the terminal, resizable by its top edge up to 40 %). Enter asks; Esc collapses. |
| TCH-02 | **One Copilot session per terminal tab**, created by the first question, in the terminal's **current** folder, named `Terminal · <folder>`, with model and effort from the Terminal Chat default (`config.json defaults.terminalChat`; else the newest Sonnet at medium effort) and the default permissions. It is a normal session (listed in the session lists with a **Terminal** pill; ↗ opens it as a full chat; **Reopen with terminal** in row/tab menus). |
| TCH-03 | **Context chips**, each removable before sending: **Selection** (selected terminal text) else **Last N lines** (Settings ▸ Appearance ▸ Terminal Chat last lines, default 200, 10–5000, at most 20,000 characters, newest kept), the folder and the shell. No masking. **+ Last command** (command, exit code, output) and, after a failure, **⚠ Explain** (also shown on the terminal line) ask in one click. |
| TCH-04 | **Ctrl+Shift+A** in the terminal, or the terminal right-click menu (**Copy**, **Paste**, **Ask about selection**, **Explain last command**), opens the strip with the chip ready. |
| TCH-05 | **Drag**: a terminal selection dropped on the strip becomes a chip; text or a code block dragged from a conversation onto the terminal is typed on its command line, never with Enter. |
| TCH-06 | **Reply conventions** (Terminal Chat standing rule): every PowerShell code block has a header strip (language, ⠿ drag, **Insert** = typed on the command line, not run; **Run** = typed + Enter), no trailing blank line, chat code colours; a multi-line block is typed as one `. { ... }` command line. Lines quoted in a ```` ```hl ```` block are **highlighted** in the terminal (cleared at the next question; click scrolls to the line). Nothing is typed into the terminal without a click. |
| TCH-07 | **Watch**: *when the command finishes* or *when the output matches* a regular expression; Simple Harness watches by itself (no model) and fires one toast with **Ask**. |

## 19. Work

The **Work** mode of the left pane lists read-only work items. Two work types are built in (**Git repos**, **My items**); every
other section is a **configured work type**: a connector-hook definition (04 §2) of one of four kinds (§19.4 to §19.7). Simple
Harness never writes to a source: it reads lists and items, keeps its own triage and seen state locally, and hands items to
sessions.

### 19.1 Common behaviour

| ID | Feature |
|---|---|
| WRK-01 | **Work** mode sections in order: **Git repos** (`repos`), **My items** (`other`), then one section per configured work type (section id = the definition's `id`), in the order of Settings ▸ Connectors (drag to reorder there). Each work-type section shows its definition's `icon` and `label`. In Simple: Git repos always; My items only when it has items; a work type unless its `visibleInSimple` is false (a messaging work type only when it has watched conversations); see WIN-01. With no work types configured, Work mode shows the empty state *No work types yet. Add one in Settings ▸ Connectors or import a profile.* with **Add work type…** and **Import profile…**. |
| WRK-02 | **Accordion**: opening one section closes the open one; all may be closed. A work type whose `refreshMinutes` is > 0 and whose `refreshWhileClosed` is true (default for email and messaging types; false for lists, 04 §2.3) keeps refreshing while closed (its count stays live); other timed types wait while closed and read at once when opened if overdue; a work type with `refreshMinutes: 0` reads only when opened, on ⟳ and on F5; Git repos waits until opened; My items reads only when opened. |
| WRK-03 | **Refresh**: each section has `⟳ · Xm ago`; right-click the header sets the interval (saved per project folder; it overrides the definition). Defaults: Git repos 30 min; a work type its definition's `refreshMinutes`; **My items and any `refreshMinutes: 0` section have no timer at all** (no interval is created or stored; they read when opened, on ⟳, their ⚙ Refresh and F5). Timers pause while minimised, except those of work types that can notify (HOOK-GEN-15). **F5 / Refresh all** refreshes every section, bypassing caches. |
| WRK-04 | **Reads**: one read per source at a time (a second Refresh shows "still reading…" and joins the running one); a read is ended with its whole process tree at its budget. **One source of truth for budgets**: a work type's budget is its definition's `budgetSeconds` (default 90, max 600), and the backend's kill and the UI's own guard use that same value (the UI adds a fixed 5 s transport grace, so the backend's "timed out after N s (ended by Simple Harness)" always arrives first; 04 §6.1); the built-in Git repos and My items reads use 90 s. A late success clears the error. Every connector call is logged to `~\.simple-harness\logs\providers-YYYYMMDD.jsonl` (type id, verb, start, duration, outcome, error; no item content; secrets and URL query strings removed; kept 14 days; 04 §6.9). Leftover connector temp files are removed at start. |
| WRK-05 | **Source health**: a failing source shows a red **⊘ Unavailable** tag and an error card with **Retry**; the last good data stays visible, dimmed (45 % greyscale; email and messaging types also bring it back from their disk cache after a restart, HOOK-GEN-17); automatic retry with backoff 1 → 2 → 5 → 15 min; the status bar counts sources down. A source that returns nothing is not a failure. |
| WRK-07 | **Row actions**: click shows the item in the right pane in its kind's renderer; **▶** starts a NEW session on it (NEW-08) in its item folder (PRJ-09); **＋** adds it to the active session (CMP-05); rows can be dragged into the prompt (chip, or with Shift the `[<title>](item:<typeId>/<itemId>)` link). |
| WRK-09 | **Default filters** (Settings ▸ Connectors): the chips each section starts with (session type chips none; each work type the defaults of its definition's `filters`, 04 §2); **Reset to built-in defaults** restores the definitions' defaults. Chips clicked in the pane last for this run only. |
| WRK-11 | **Triage on every work type**: any item of any work type can be triaged from its item view (EMV-02) or the row menu with the profile's labels (neutral defaults **Done · Not mine · No action needed · Ignore · Clear**); triaged rows show at 55 % opacity with the label as a tag and are hidden unless the section's **Triaged** include chip **[Power]** is on. The triage ledger is local (`~\.simple-harness\triage-ledger.json`, keyed by `<typeId>/<itemId>`) and survives restarts; **Clear** removes the entry. |
| WRK-12 | **Item links**: every work item has the link `item:<typeId>/<itemId>`. The engine rule tells agents to cite items as `[<title>](item:<typeId>/<itemId>)` (RUL-02); such a link opens the item in the right pane through the work type's `get` verb (LNK-05). |

### 19.2 Git repos (built-in)

| ID | Feature |
|---|---|
| GIT-01 | Repositories under the configured repo roots (Settings ▸ Connectors ▸ Repo roots, one per line, **Add folder**; walked depth 2 for `.git`), with branch and status (`git status --porcelain -b`). **Folder chips** per root (labelled with the root folder's name). Click shows status, recent commits, remotes; **▶** starts a session in the repo folder itself. Needs git; without git the section shows the Doctor's git hint. |

### 19.3 My items (pinned items and simple connectors)

| ID | Feature |
|---|---|
| MYI-01 | **Custom connectors** read, one level deep: a folder, a Markdown / CSV / HTML file (≤ 5 MB, whitelisted extensions, ≤ 1000 rows) or pasted text. A **web page** or a **command / skill list** added here is stored as a work-type definition of kind Custom list via web URL (HOOK-WEB) or Custom list via CLI (HOOK-CLI) with `placement: "myItems"` and `refreshMinutes: 0`: it shows as a connector inside My items, not as its own section (04 §7.18). |
| MYI-02 | **Add to My items** dialog (modal): free-form field with **File…** / **Folder…** pickers; detects lists and tables and previews them; Enter saves, Esc closes. Tabs **Path, URL or note** · **Paste text / table** · **Command list** (pick a skill verb or any command, Preview, columns, **Find it for me**, Save). The footer link **Make it a work type…** opens the Add work type dialog (HOOK-GEN-03) pre-filled with the URL (kind Custom list via web URL) or command (kind Custom list via CLI) for a full section of its own. |
| MYI-04 | Each connector shows N rows then *Show more*; default from Settings ▸ Connectors ▸ Rows shown; the ⚙ menu overrides it per connector. Both offer the same list everywhere: **5, 10 (default), 15, 20, 30, 50**. |
| MYI-05 | **⚙ menu**: the source (shortened, full value in tooltip), **Rename…** (the app's modal dialog), **Rows shown**, **Refresh**, **Open the source**, **Remove…** (in-menu confirmation). |
| MYI-06 | ▶ on a folder connector or folder item starts a session in that folder. |
| MYI-07 | **Items**: single items pinned from the right pane (📌 Pin under My items: files, folders, URLs, work items, artifacts); click attaches the item to the active session; drag into the prompt. |

### 19.4 Custom email (hook kind `email`)

Contract: 04 §4.1 (verbs `list`, `get`, `attachment`, optional `health`; payloads 04 §5; source `cli` or `web`, HOOK-GEN-14).

| ID | Feature |
|---|---|
| HOOK-EM-01 | An email work type lists messages with its `list` verb (a program: `list --since <iso> [--folder <name>]`; a web address: the **List mail** request, HOOK-GEN-14; the window and folders come from the definition, 04 §4.1) and opens one with `get` (`get <id>`, or the **Open a message** request: headers, HTML and / or text body, attachment list). Attachments are fetched only on demand (`attachment <id> <attId>`, or the **Download an attachment** request). Simple Harness never marks mail read, moves, sends or deletes anything. |
| HOOK-EM-02 | **Rows**: grouped by day (Today, Yesterday, …), sender + time, subject (accent bold when the provider marks the message `unread`, plus a 3 px unread bar), a tags line (hidden in Compact). Triaged rows at 55 % opacity (WRK-11). |
| HOOK-EM-03 | **Include chips** **[Power]** (all off by default): **Triaged**, **CC'd** (only when the provider supplies the `cc` flag), **Read**, **Noise**. |
| HOOK-EM-04 | **Noise rules**: regex rules per email work type on sender and subject (in the definition or in Settings ▸ Connectors for that type); per-message overrides **Mark as noise** / **Not noise** are kept in the local triage ledger; **Apply noise rules** re-evaluates the list. Noise rows are hidden unless the **Noise** chip is on; the chip's tooltip gives the count. |
| HOOK-EM-05 | **Viewer**: the email viewer (EMV-01) with sanitised HTML in a shadow root, inline images, attachments to save or preview, the triage box and noise row (EMV-02). |
| HOOK-EM-06 | **▶** starts a session in `<ws>\<typeId>-<slug>` (slug from the subject); the message is the first artifact and the header gets the item button (CNV-01). **＋** adds it to the active session as a reference (CMP-05). The startup prompt comes from the definition (INS-07). |

### 19.5 Custom text messaging (hook kind `messages`)

Contract: 04 §4.2 (verbs `conversations`, `messages`, optional `directory`, `photo`, `health`; source `cli` or `web`, HOOK-GEN-14).

| ID | Feature |
|---|---|
| HOOK-MS-01 | A messaging work type is **read-only**: it reads conversations (id, title, type one-on-one / group / meeting / channel, members, last activity, optional avatar) with `conversations` and the last N messages of each watched conversation with `messages <convId> --last N [--since <iso>]` (a web messaging type: one **Messages** request per conversation with `{convId}`, `{last}`, `{since}`, HOOK-GEN-14). Simple Harness never posts. |
| HOOK-MS-02 | **Picker** (⚙ in the section, or Settings ▸ Connectors ▸ the type ▸ **Choose conversations…**; modal): search + type filter over `directory` (or the `conversations` list when the hook has no `directory`), tick to watch, ★ favourite, **Refresh list**, **Refresh photos** (only with `photo`). At most **50** watched conversations by default (`maxWatched`, 1-200; "You can watch up to N conversations."). |
| HOOK-MS-03 | **Section**: sub-groups ★ Favorites · 1-on-1 · Group · Meeting · Channel; one-line rows with avatar, name, time and unread count; filter pills **All · Unread · Chats · Channels**. Avatars from `photo` cached 7 days, initials fallback, stacked avatars for groups, a tile for channels. |
| HOOK-MS-04 | **Reads with partial results**: watched conversations are read in one batch call (programs only) or in parallel (`messages.concurrency`, default 4, at most 6), each with its own budget (`perConversationSeconds`, default 20 s), all within the definition's `budgetSeconds`; when the budget ends, unfinished conversations are marked *timed out* and keep their previous messages. |
| HOOK-MS-05 | **Unread** = the app's own "seen" watermark per conversation (own messages not counted; the source's read state is never used or changed). A conversation failing 3 reads in a row (timeouts excluded) shows **⚠ unreadable** with **Stop watching**. |
| HOOK-MS-06 | **▶** binds a new session to the conversation (`<ws>\<typeId>-<slug>`): a conversation button in the session header, the transcript (EMV-04) as first artifact, and an **"n new"** chip on the bound session that, when clicked, puts the new messages into the composer as context (not sent; 04 §4.2.7). |

### 19.6 Custom list via web URL (hook kind `list`, source `web`)

Contract: 04 §3.2 and §4.3.

| ID | Feature |
|---|---|
| HOOK-WEB-01 | A web list reads rows from a `url` (templated with `{since}` / `{page}`), method GET or POST, with headers that may hold `{secret:<name>}` placeholders (filled from Connector secrets at request time, never stored in the definition), or with `auth: "browser"`: a hidden WebView2 that shares the right pane's sign-in (a page that needs interactive sign-in opens in the right pane first; sign-in is detected when the page stays on another origin for 40 s or shows a password / user-name box for 12 s). |
| HOOK-WEB-02 | **Response formats**: `json` (rows found by a rows path, a JSONPath subset), `csv`, `html-table` or `html-links` (a table or the links on a page; long virtualised lists are scrolled to read). **Pagination** by a `next`-link path or a page parameter; at most **500** rows per read. |
| HOOK-WEB-03 | **Field mapping** (id, title, URL and further columns; up to 3 extra columns shown on the row) and an `itemUrl` template. Click on a row shows its fields as a key/value table, or opens `itemUrl` in the embedded browser; with `lockPaneToItemUrl` the pane is locked to it (BRW-02) and `hideSiteChromeCss` hides the site's chrome (BRW-03). |
| HOOK-WEB-04 | **Filter chips** from a mapped field's values (e.g. a status field), with the defaults the definition names (WRK-09). |
| HOOK-WEB-05 | A plain **web page** (an intranet page or a list site) is a web list with `auth: "browser"` and `html-table`; adding an http(s) URL in Add to My items creates one (MYI-02). |

### 19.7 Custom list via CLI (hook kind `list`, source `cli`)

Contract: 04 §3.1 and §4.4.

| ID | Feature |
|---|---|
| HOOK-CLI-01 | A CLI list runs any executable with templated arguments (an argument array, never a shell string), hidden, in the definition's working folder, `PYTHONIOENCODING=utf-8`, stdin closed, within `budgetSeconds` (the process runs in a kill-on-close Job object, so the whole tree is ended at the budget and when Simple Harness exits); each declared secret reaches the process only as the environment variable `SH_SECRET_<NAME>` of that one process (04 §3.1.3, §8.2), never as an argument (`{secret:…}` is refused in command templates). stdout must be one JSON document; rows are found by a rows path and mapped like HOOK-WEB-03. |
| HOOK-CLI-02 | **Skill as a source**: the Add work type dialog can start from a skill: it reads the skill's `--help` and lists list-like verbs (`list…`, `show…`, `get…`, `search…`; *All verbs* shows the rest) with an **Arguments** box; the command becomes `python -m <package> <verb> <arguments> --json` in the skill folder (its `.venv` if present). Any other command can be typed instead. |
| HOOK-CLI-03 | **Preview** runs the command once, finds the biggest array of rows (other arrays offered), and lets you pick the **title column** and **up to 3 more** from a sample; name it and **Save**. Reads never use the model. |
| HOOK-CLI-04 | **Find it for me**: describe what you want and ONE read-only Copilot turn reads the command's or skill's help and proposes command, arguments and columns, then previews them; nothing is saved until you press **Save**. |
| HOOK-CLI-05 | **Rows**: click shows the fields as a key/value table under the row; **＋** adds the row (command, fields); **▶** starts a session whose prompt names the work type, command and fields. |

### 19.8 Work-type definitions, editor, secrets and runtime (all hook kinds)

| ID | Feature |
|---|---|
| HOOK-GEN-01 | **Definition**: every work type is one JSON definition (04 §2) with `id`, `label`, `icon` (Fluent icon name), kind and source, `refreshMinutes` (0 = no timer), `budgetSeconds` (default 90, max 600), `fields` mapping, `filters`, `itemFolder` template, `instructionCategory` (default = `id`), `startupPrompt`, `standingInstructions`, `secrets[]` (names only), `visibleInSimple`, `notify` / `notifyFilter` (HOOK-GEN-15) and, for email and messaging, `cacheDays` / `cacheMaxMB` (HOOK-GEN-17), plus the kind's own fields (04 §4). A definition never contains a secret value. |
| HOOK-GEN-02 | **Settings ▸ Connectors editor**: lists every work type (icon, label, kind, source, last read result) with **Add work type…**, **Edit**, **Duplicate**, **Test**, **Remove…** (modal confirm, then a 10 s Undo toast; its stored secrets are deleted from Credential Manager with it, 04 §6.11) and drag to reorder (= Work-mode order). Invalid definitions are refused with the failing field named; nothing is half-saved. |
| HOOK-GEN-03 | **Add work type** dialog (modal; also from the Work mode, Add to My items and the setup wizard's Connectors step): steps **Kind → Source → Secrets → Test → Show → Review**: pick one of the four kinds, choose **A program on this computer** or **A web address** (offered for every kind) and fill the source (for web email and messaging, one request per verb, each with its own **Test**, HOOK-GEN-14), paste any declared secrets, **Test** (runs `health` when declared, then a one-page read) and see a **preview** of the first 10 rows as they will look (map fields for lists), choose how it shows, then tick **I trust this program to run on my computer.** (web with sign-in: **I trust this address to be read with my sign-in.**) and **Save** (04 §7.16). |
| HOOK-GEN-04 | **Connector secrets**: each name in `secrets[]` is a card in Settings ▸ Accounts (ACC-09), stored in Windows Credential Manager as `SimpleHarness:<typeId>:<name>`, shown only as a fingerprint `len=N sha256:xxxx`, with **Paste**, **Replace**, **Remove** and **Test** (runs the type's `health`). A missing secret makes the section show the **Connector secret missing** card, a rejected one **Connector secret rejected** (02 §9.5), each with **Add secret…** (opens Accounts at that secret) and **Read again**. |
| HOOK-GEN-05 | **Runtime rules** (04 §6): single-flight reads, budgets per WRK-04, refresh and backoff per WRK-03 / WRK-05, last good data cached, logs redacted (no secrets, no query strings, no item content), hooks run with the user's rights and without a shell. |
| HOOK-GEN-06 | **Errors**: a hook that exits non-zero, times out, prints invalid JSON or breaks the payload schema (04 §5) shows the compact error card of 02 §9.5 for its code (04 §7.14), e.g. **The connector did not answer**, **<label> is unavailable** or **Connector output does not match the schema**, with **Read again**, **Edit work type…** and **Details ▸** (redacted error text); a structured error object from the hook (04 §5) is shown as its message. |
| HOOK-GEN-07 | **Per-type instructions**: each work type has its own instruction category (INS-03) with its tokens, including `{field.<name>}` for every mapped field (INS-04), and its startup prompt (INS-07). |
| HOOK-GEN-08 | **Health in the Doctor**: one Doctor row per work type from its `health` verb (or a test list read when it has none), with **Edit work type** and **Open Accounts** fixes (DOC-01). |
| HOOK-GEN-09 | **Profiles carry work types**: Export profile writes `workTypes[]` without secrets; Import profile shows each added or changed work type in its diff (PRF-04). |
| HOOK-GEN-10 | **Conformance**: each kind ships with a reference stub connector used only by the tests of 04 §9; every kind passes them. No vendor-specific definition is shipped. |
| HOOK-GEN-11 | **Trust before anything runs** (04 §8.4): saving a work type requires ticking **I trust this program to run on my computer.** (web with sign-in: **I trust this address to be read with my sign-in.**); Simple Harness stores a fingerprint of the definition's execution fields (program, arguments, folder, environment, address, method, headers, sign-in, `lockAllow`, site CSS, secret names). A work type that is imported from a profile, edited by hand or restored, or whose execution fields change, is disabled with the status **Needs review** (no call runs) until **Review…** ▸ **Approve and enable**. |
| HOOK-GEN-12 | **Item snapshot**: ▶ on any work item creates or reuses its item folder (`<ws>\<typeId>-<slug>` by default, marker file `.simple-harness-item`) and, unless the definition sets `writeItemSnapshot: false`, writes `item.json` there (fields, email headers and text body, a conversation's transcript text, attachment names only; overwritten at each ▶, not on ＋). The engine rule tells the agent the item is described in `item.json` (04 §7.6). |
| HOOK-GEN-13 | **Source rules**: every kind may use a program (`cli` source) or a web address (`web` source): a web list reads one URL (HOOK-WEB), a web email or messaging type declares one request per verb (HOOK-GEN-14). Every read keeps at most **500 rows** (`maxRows`, default and hard cap 500; the rest is dropped with the notice "Showing the first N rows.", 04 §3.2.6). |
| HOOK-GEN-14 | **Web email and web messaging** (04 §3.2.8): with the `web` source an email or messaging work type has a **Base address**, a sign-in (**None**, **Secret in a header** with `{secret:<name>}`, or **My browser sign-in**), common headers and one **request** per verb: email **List mail** (`{since}`, cursor / page pagination), **Open a message** (`{id}`), **Download an attachment** (`{id}` / `{attId}` / `{attUrl}`; a binary download or base64 in JSON, at most 50 MB, saved with the same path-safety rules as program attachments); messaging **Conversations**, **Messages** (`{convId}`, `{last}`, `{since}`; one request per watched conversation), optional **Directory** (`{query}`) and **Photo** (an image, at most 2 MB). Each request has its address template, method, extra headers, body, response format, rows or object path and a field mapping onto the kind's payload; the editor has a **Test** per request. Every request stays on the base address's origin, and budgets, single-flight, redaction, the 500-row cap and TLS rules apply as for every connector call (tests EM-13 to EM-20, MS-10 to MS-14). |
| HOOK-GEN-15 | **Windows notifications for new work items** (04 §6.14, §7.7): each work type has **Notify me** (`notify`: **Off** / **New unread items** / **All new items**; default New unread items for email and messaging, Off for lists) and an optional **Only when** filter (`notifyFilter`: a field matching a pattern or one of some values). Items that were not in the previous successful read (the first read after start-up, or after the type is added or changed, is a baseline and never notifies), are not triaged or noise and pass the filter produce ONE Windows notification per type per refresh, only when Simple Harness is not in front and **Settings ▸ General ▸ Notifications ▸ New work items** is on (default on): one item shows its title and sender / subtitle, several show "N new items in <type label>"; **Open** brings Simple Harness to the front in Work mode on that section with the item in the right pane. At most one notification per type per 5 minutes (later items are combined); Windows Focus Assist / Do Not Disturb applies; never any body, preview or message text; the taskbar flashes only when **Flash the taskbar for new work items** is on (default off). Messaging: watched conversations only; the bound session's "n new" chip is unchanged. Types that can notify keep their timer while the window is minimised (tests NT-01 to NT-09). |
| HOOK-GEN-16 | **New work items in the Attention Center**: a **Work** filter pill and a **NEW WORK ITEMS** section list one row per work type with unseen new items ("N new items", or the single item's title) and **Open**; opening the section (or Open) clears it. The rows follow the type's **Notify me** (Off = no row) whatever the Windows-notification switch says, count in the Attention Center total, and never appear in the left pane's Needs attention list or in Ctrl+J (ATT-01, ATT-02). |
| HOOK-GEN-17 | **Email and messages cached on disk** (04 §6.8.2): every opened email (headers, body as received, inline images, attachment list; attachment bytes only once opened or saved), the last email list and every watched conversation's recent messages are kept in `~\.simple-harness\cache\work\<typeId>\` (one file per item, file names hashed from the item id), encrypted with Windows DPAPI for the current user. An item reopens at once from the cache while the source is read again in the background; when the source is unavailable the cached copy stays with "Cached <M/D h:mm>", and after a restart the section shows its cached rows. Limits per type: **Keep for offline reading** `cacheDays` 30 (0 = off) and `cacheMaxMB` 200 (least recently opened evicted first). List work types have no disk cache. Item content in the cache is never logged or sent to the model (tests WC-01 to WC-10). |
| HOOK-GEN-18 | **Clearing work caches**: **Clear cache** in a type's ⋯ menu in Settings ▸ Connectors (confirm first), **Clear work caches** in Settings ▸ Advanced (shows the total size); removing a type deletes its cache when the Undo window ends; changing its program or address clears it. Backups leave work caches out unless **Include work caches** is ticked (BAK-01). |

## 20. Automations and Send to

### 20.1 Automations dialog

| ID | Feature |
|---|---|
| AUT-01 | **Automations dialog** (modal) opened from Automate ▸ **Automations** **[Power]**, Home ▸ **Chain to another session…** **[Power]**, Settings ▸ Agents & automation ▸ **Open Automations…**, Start here, or the palette. Two parts: **Repeat** and **Chain**. Stored per project folder in `workspace.json` with their run history. |
| AUT-02 | **Repeat** fields: optional **name**, the **prompt**, the **recurrence** — **every N minutes** (1–10080), **every N hours** (1–720), **daily at** HH:MM, **weekdays (Mon–Fri) at** HH:MM, or a **cron expression** (5 fields minute hour day month weekday; `*` `,` `-` `/`; 0 and 7 = Sunday) validated as you type with "*<meaning>. Next runs: a, b, c*"; the **target** — an existing session (the open tabs) or **a new session in** a folder (datalist + Browse); **max runs** (0 = unlimited) and **stop when the reply matches** a regex. Buttons **Add** and **Add and run now**. |
| AUT-03 | **Targets**: an existing-session run sends to that session (a closed tab is opened in the background at run time; a busy session runs when its turn ends). A new-session run creates its own session named "*<automation> · MM/DD HH:MM*" in the folder with the default permissions, model and effort, listed under Started here, with no tab opened. The stop-regex is checked on the target session's reply (for new-session runs, once the run finished). |
| AUT-04 | **Rows**: enable checkbox, state chip, *to <target>*, status line (*Next 14:30 · last run …*, *Off · …*, *Paused: context red (Compact or Hand off resumes it)*), **Run now ▶**, **Edit** (prompt, schedule, target, limits; banner "*Editing: X (its history is kept)*"; **Save** / **Cancel**), **Duplicate**, **History**, and × delete (no confirm; an Undo toast restores it with its history). Leaving a half-typed new automation shows a **Discard this automation?** bar. |
| AUT-05 | **Run history**: last 20 runs per automation: time, result (*running*, *✓ finished*, *failed: permission denied (unattended)*, *failed: permission denied by a rule*, *skipped: …*, *result unknown: Simple Harness closed before the run finished*; suffixes *(catch-up for N missed)*, *(Run now)*), the session, and **Open** (jumps to that run's prompt). |
| AUT-06 | **Restart and catch-up**: automations run only while Simple Harness (that project folder's window) is open; they carry on after a restart, and runs missed while closed run **once** at start (catch-up count capped at 1000), then the schedule continues. |
| AUT-07 | **Unattended runs**: each run is an unattended turn with the target session's permissions (new session: the default permissions). Questions get NO ANSWER at once. A non-Scoped run uses Classic; a **Scoped run uses ACP** and a permission card is denied after the unattended timeout (ENG-04, PRM-07). |
| AUT-08 | **Context red**: a repeat whose run hits the red line is skipped and paused (*Paused: context red*) and resumes after Compact or Hand off (it follows the hand-off to the new session), or when switched on. |
| AUT-09 | **Chain** (when A finishes, prompt B): source session, target session, a template with `{{reply}}` (A's reply) and `{{from}}` (A's name), **once** option, enable checkbox and × (with Undo). A chain sends without opening a closed target tab. |
| AUT-10 | **Pause all / Resume all** (Automate tab, palette): Pause all also cancels a pending Run now and a catch-up run that has not started. |
| AUT-11 | The Attention Center's **Automations** group lists every automation with its status and **Run now** (or **Open** after a failure). Settings ▸ Agents & automation shows the counts. |

### 20.2 Send to

| ID | Feature |
|---|---|
| SND-01 | **Send to another session** (Home ▸ **Send to…** = the last reply of the active tab, or a message's send button): modal with a preview, an optional "From session …" header, the target list (not live sessions), **Edit first** (puts it in the target's prompt box) or **Send now**, and **＋ Into a new session**. |

## 21. Instructions and the engine rule

### 21.1 Standing and startup instructions

| ID | Feature |
|---|---|
| INS-01 | **Standing instructions**: a system-level rule on every Simple Harness turn of a session, never shown in the chat; written to `~\.simple-harness\instructions\<sid>\harness.instructions.md` (front matter `---\napplyTo: '**'\n---`) and delivered by adding that folder to `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`. Composed as "# Simple Harness instructions (all sessions)" + "# Simple Harness instructions for <category> sessions" (with "Where these conflict with the instructions above, THESE take precedence."). |
| INS-02 | **Startup prompt**: a one-time kickoff pre-filled in the new session's composer, with optional **auto-send** per category. |
| INS-03 | Both are set **globally** and **per category**; a category is layered after the global text or, with **Replace global entirely**, replaces it. Categories (labels; ids): **Blank session** (`blank`, ＋/Ctrl+N), **Git repo** (`repo`), **My items** (`other`), plus **one category per configured work type** (label = the work type's `label`; id = its `instructionCategory`, by default its `id`). A work type's `standingInstructions` and `startupPrompt` are that category's built-in defaults. Removing a work type keeps its edited category text until the work type returns or **Restore this tab** is used. |
| INS-04 | **Tokens** (unknown/empty tokens resolve to nothing and are reported): `{item}` (the item id: repo name, work-item id, My items row title), `{title}`, `{url}`, `{kind}` ("email" for email types, "conversation" for messaging types, "item" for lists and My items, "repo" for Git repos; 04 §7.8), `{type}` (the work type's label), `{folder}`, `{workspace}` (project folder), `{date}` (YYYY-MM-DD), `{time}` (HH:MM), `{login}`, `{field.<name>}` for any field the work type maps (e.g. `{field.sender}`, `{field.status}`), and `{link}` (the Markdown item link `[<title>](item:<typeId>/<itemId>)`). |
| INS-06 | **Editor** (Settings ▸ Instructions): Global and one tab per category (built-in ones, then one per work type), standing and startup text, auto-send, Replace global entirely, a live **preview** against real items of that category, **Restore this tab** / **Restore all** (built-in or definition defaults; each asks first in the app's modal dialog), and **Insert recommended rules** on the global standing text, which inserts an optional snippet (prefer Python for parsing, file operations and system queries; use the grep / glob / view tools for search and reads). |
| INS-07 | **Neutral built-in defaults**: global standing and startup empty; Blank empty; Git repo "Then work in the {item} repo ({folder}). Start with git status and summarise where it stands."; My items "Then look at {title} ({url}) and tell me what it needs from me."; a work type its definition's `startupPrompt`, else "Look at {kind} {item}: {title} and tell me what it needs from me." Team-specific prompts come from profiles (PRF) or work-type definitions. |
| INS-08 | New sessions show the Instructions strip (NEW-05) with Skip standing / Skip startup per session. |

### 21.2 Engine rule (the app's built-in system rules)

| ID | Feature |
|---|---|
| RUL-01 | **Engine rule files** under `~\.simple-harness\instructions\` (each `*.instructions.md` with `applyTo: '**'` front matter and the header comment "Written by Simple Harness (built-in engine rule). Switch off in Simple Harness > Settings > Sessions & models."; rewritten only when the text changes, to keep the prompt prefix cache-stable): `_engine\harness-engine.instructions.md` (Classic), `_engine-acp\harness-engine-acp.instructions.md` (ACP), `_engine-ask\harness-ask.instructions.md` (ask bridge, shell allowed), `_engine-ask-ro\…` (read-only: end the turn with a ```` ```harness-question ```` block), `_engine-ask-unattended\…` (unattended). |
| RUL-02 | **Engine rule content** (copy the texts verbatim from `core.rs` / `ask.rs`): never end a turn while a background agent runs (the CLI exits ~10 min after going idle and cancels them); wait with `read_agent` in slices of ≤ 90 s, checking `harness-ask --inbox` between waits; launch sub-agents in background and carry on with the user; before waiting, ask the user with `harness-ask` what else to do meanwhile; relay `@<name>` inbox messages to that sub-agent with `write_agent`; cite work items as `[<title>](item:<typeId>/<itemId>)`; every single wait ≤ 270 s (`initial_wait`, `read_powershell` delay, `read_agent` timeout; one long wait only after ~90 min); lean context (view ranges of files > ~300 lines, filter shell output, send output > ~10,000 chars to a file; explorations/research to a cheaper `explore`/`research` sub-agent; ≤ ~3 quick lookups directly); register detached relays with `harness-ask --relay` and poll `--relay-status --wait 240`; the **sub-agent defaults** paragraph (SUB-05). The ACP variant adds: a tool call denied by policy ends the turn — on the next turn do not retry, explain what was needed. The engine rule contains no tool-preference (Python-first) paragraph; that text is only the optional snippet of INS-06. |
| RUL-03 | **Ask rule content** (`harness-ask` bridge): how to ask (one question per call, optional choices, bold one-line headline then `- ` bullets, `--file` for long questions, `--recommend N` except for approvals / sends / destructive actions, `--from` for sub-agents, name work items by their `item:` link), `STILL WAITING` → `harness-ask --wait <id>` at once, never re-ask, never end the turn while a question is pending; `NO ANSWER` → proceed on a stated assumption; an answer is not an approval. |
| RUL-04 | Settings ▸ Sessions & models (disclosure *Engine and the rule text sent to the model*): **Engine rule** on/off (default on), both rule texts read-only **[Power]**. |

## 22. Skills hub, Custom agents

| ID | Feature |
|---|---|
| SKL-01 | **Skills hub** (Home ▸ Library ▸ **Skills**, `/skills`, Settings ▸ Skills ▸ **Open the Skills hub…**, Doctor skill fixes, palette) opens as a centre tab with three tabs: **Installed**, **Install**, **Backups**. |
| SKL-02 | **Installed**: skill cards from `skillsDir` (`~\.copilot\skills`): name, description, version, a model-pin tag and a "no frontmatter" warning; search + **Reload**; **SKILL.md** (opens the file), **Folder** (opens in the app's folder manager) and a small **↗** (Explorer); **Use in session** (attaches the card to the session used last and switches to it; with none open it starts a new session with the card attached; a read-only or still-starting session is skipped); cards drag into the prompt. Note line "Read-only. Drag a card into the prompt, or use **Use in session**." |
| SKL-03 | **Install & update**: every skill in `~\.copilot\skills` with version and a **Find** box, plus **Install from folder / zip…** (SKL-04). **Uninstall…** asks first in the app's modal dialog, naming the folder and any work types whose CLI hook runs in it, then moves the folder to `~\.copilot\skills-backup\harness-<time>\<skill>`. |
| SKL-04 | **Install from folder / zip…** (**Choose folder…**, **Choose .zip…**, or type a path and press **Review**): a folder or `.zip` with one or several skills (each top-level folder with a `SKILL.md`); a review panel shows name, version, description, files and size, scripts and `requirements.txt` before **Install**; an installed name turns it into **Replace** (installed copy backed up). Refused: zip entries escaping their folder, links, encryption, > 50 MB, reserved names, a `SKILL.md` without `name` + `description`. Its `requirements.txt` is then installed with the configured Python (`pythonExe`) as a visible step; without Python the step is skipped with a note. |
| SKL-05 | **Backups**: **Restore** from the skills backups (an installed copy is backed up first). |
| SKL-06 | **Skill terminal**: a terminal icon on every skill card ("Open a PowerShell tab in this skill's folder") and `/skill` + Ctrl+Enter: an embedded PowerShell tab in the skill folder with its `.venv` activated when present, `PYTHONIOENCODING=utf-8`, a header (name and version from SKILL.md) and `python -m <package> --help` (package = the folder holding `__main__.py`), or the SKILL.md path when there is no package. |
| AGT-01 | **Custom agents** view **[Power, or while open]** (Home ▸ Library, `/agents`, palette): read-only cards from `~\.copilot\agents` with search, Reload, open the agent file, **Folder** / ↗, **Use in session**, drag into the prompt, model-pin tag, "no frontmatter" warning. An agent is applied to a session with `/agent` (CMP-08). |
| SKL-07 | The Skills hub and Custom agents views are read by the core (skills dir, `~\.copilot\agents`; list in `skills.rs`), installs in `skillinstall.rs` (staging + backup). |

## 23. Profiles

| ID | Feature |
|---|---|
| PRF-01 | **Team profile** = one JSON file: `format:"simple-harness-profile"`, `version:1`, optional `name`, `exportedFrom`; all settings optional: `instructions.global{standing,startup}`, `instructions.categories[cat]{standing,startup,replaceGlobal,autoSend}`, `triageLabels` (`done`, `not-mine`, `no-action`, `ignore`, `clear` keys → labels), `reportIssueUrl`, `workTypes[]` (definitions per 04 §2, never secrets), `defaultFilters`. Never includes sessions, credentials, secrets, folders or tokens. The package ships one neutral example profile with no work types (`profiles\example.json`). |
| PRF-02 | **File ▸ Export profile…**: Save-as, default name `harness-profile.json`, every setting and every work type (secret names only, never values), `exportedFrom` "Simple Harness <version>". |
| PRF-03 | **File ▸ Import profile…**: file picker; checks in order: `.json` extension; readable text, not truncated; valid JSON; `format` matches; `version` whole number and ≤ 1 (higher = "made by a newer Simple Harness"); text fields ≤ 20,000 chars; chip labels non-empty and ≤ 60 chars; `reportIssueUrl` `^https?://\S+$` or empty; every entry of `workTypes` valid against 04 §2 (ids unique; a definition holding anything that looks like a secret value is refused); booleans are booleans. Wrong types are refused with a message and nothing changes; unknown keys, categories or chips are ignored with a note listed in the dialog. |
| PRF-04 | **Import dialog** (modal): file name, path, profile name, exported-from; lead line "Importing changes N settings" / "changes nothing"; a diff table **Setting · Now · After import** (work types listed one row each as **New**, **Changed** (execution fields highlighted) or **Same**, with the program path or URL origin shown); an "Unchanged" line; the note "Sessions and credentials are never touched."; **Apply** (disabled when N = 0) / **Cancel** (Esc). Apply overwrites only what the file holds, all or nothing; chips merge key by key; work types merge by `id`: for an existing id the row offers **Replace mine** / **Keep mine** / **Import as a copy** (stored secrets of a replaced type are kept); every imported or replaced command / web type arrives disabled as **Needs review** (HOOK-GEN-11, 04 §7.13). A toast confirms; secrets a new work type declares show as *Not set up* in Accounts. |
| PRF-05 | **Neutral defaults** without a profile: triage chips **Done**, **Not mine**, **No action needed**, **Ignore**, **Clear**; no Report-issue URL (Help ▸ Report issue hidden); no work types; instructions per INS-07. |

## 24. Attention, notifications, errors, guidance

| ID | Feature |
|---|---|
| ATT-01 | **Attention Center** (Ctrl+J, the status-bar Attention entry, palette): a right drawer (≤ 520 px, `role=dialog`, focus trapped, Esc closes). Header "Attention Center", "N items", `Ctrl+J`, ×. Filter pills with counts **All · Needs you · Running · Automations · Work** (Automations in Power or when in use; **Work** while there are new work items, HOOK-GEN-16). Sections NEEDS YOU / RUNNING / AUTOMATIONS / NEW WORK ITEMS. Footer "Ctrl+J next · Ctrl+Shift+J previous · Enter action · Esc close". Empty: *Nothing is running or waiting for you.* |
| ATT-02 | Rows: status chip (`? Question`, `⛨ Permission`, `✕ Failed`, `⏸ Stalled`, `✓ Finished`, `◐ Turn`, `⑂ Sub-agents`, `→ Relay`, `↻ Every 60 min`…), bold title + one-line detail, age, one action. **Needs you**: question → **Answer** (primary); permission card → **Review**; failed turn → **Retry** (when the error offers it) else **Open**; stalled turn → **Stop**; unread finished turn → **Open**; the last 10 permission requests denied because nobody answered → **Open**. **Running**: turns (*Working* or *Waiting on N sub-agents* · N queued) → **Stop**; sub-agents → **Open**; running or stalled relays → **Open relay**; a session already under Needs you is not repeated. **Automations**: each with status → **Run now** (or **Open** after a failure). **New work items**: chip `● New`, one row per work type with unseen new items (title = type label, detail "N new items" or the single item's title, age of the newest) → **Open** (Work mode on that section, the newest item in the right pane; clears the row). These rows are never in the left pane's Needs attention list and Ctrl+J skips them. |
| ATT-03 | **Ctrl+J** with the panel closed opens it and jumps to the next session that needs you (focuses its tab, scrolls to the question / newest message, announces it); with it open Ctrl+J / Ctrl+Shift+J select the next / previous row (wrapping), focus its tab and put focus on its button (Enter runs it). |
| NTF-01 | **Windows notifications** (WinRT toasts, AUMID `SimpleHarness.App` registered under `HKCU\Software\Classes\AppUserModelId`): when Simple Harness is not the window in front, a question (and a permission card), a failed turn or a finished turn flashes the taskbar and shows a notification with **Open** (brings Simple Harness to the front on that session); new work items show one notification per work type per refresh with **Open** (HOOK-GEN-15). Settings ▸ General ▸ Notifications: one checkbox each (all on), plus **Flash the taskbar for new work items** (off). **🔔 Notify when done** in a session's header sets it for that tab. |
| TST-01 | **In-app toasts** bottom right (≤ 440 px, 560 for multi-line), coloured left border (info / ok / warn / error), bold title + dim second line; a toast about a session opens it on click and has **Open** and ×; hover pauses it; finished / failed toasts show the reply's first line; question toast is a 12 s warning. Undo toasts last 10 s (UND). |
| ERR-01 | **Error cards**: every error is one card — red error, amber warning, grey "Something went wrong" (*Not a known error*) — with one sentence, the fix as its first button, **What is this?** / F1 (Help tab at the entry in the guide's Errors section), **Details ▸** (redacted raw text) and **Copy details**; announced once. Surfaces: turn (with the session's permissions), connector sections, toasts, Attention Center, setup wizard, uninstall, update dialog, backend-not-started note. |
| ERR-02 | **Error catalogue** (regex classification of the raw text, first match wins; context turn / connector / setup / update / backend / automation / permission): Turn stopped; Scoped refused a command (title "Read only refused a command" under Read only); Permission timed out; Sign-in expired (**Sign in again**, **Retry the turn**); Monthly quota used up; Rate limit reached; Effort not supported; Too many images; Model not available; Conversation too large (**Compact the conversation**); Blocked by the content filter; Not allowed by policy; Copilot service unavailable; Network problem; Copilot CLI not found (**Open the Doctor**); Copilot CLI too old; The connector did not answer (**Read again**, **Edit work type**); The connector returned data Simple Harness could not read (**Read again**, **Edit work type**); Connector command not found (**Edit work type**); Sign-in needed (**Open Accounts**); Python not found (**Open the Doctor**); Python package missing; Skill not installed (**Open the Skills hub**); Not enough disk space; A file is in use; Update did not verify (**Check again**, **Release page**); Could not check for updates; Update download failed; Install failed; Uninstall failed; Update failed; The Simple Harness engine did not start (**Try again**, **Copy diagnostics**, **Open log folder**). Other actions: **Permissions settings** (Settings ▸ Sessions & models). |
| HNT-01 | **Startup hint cards**: once the window is ready, a card bottom right shows 3 hints one at a time (**1/3**, **Next**, **✕**, *Don't show hints at startup*): unseen first, then least recently shown, from the hint catalogue (`hints.ts`) covering the main features, work types and the Connectors page included. They stop after the first 20 sessions started here; Settings ▸ General ▸ Hints (**Show hints at startup**, **Reset seen hints**, **Show hints now**) and Help ▸ **Hints…** show them any time. `SH_HINTS=0` suppresses them. |
| STH-01 | **Start here** (on the empty Home; also palette *Start here*): a 6-step checklist with "N of 6 done" and a progress bar, one action per step, the first open one primary, auto-ticking: Sign in to GitHub (**Sign in…**; done when logged in), Choose default permissions (**Change**; done when `defaultPolicy` was ever chosen or Change pressed; its button stays), Open a project folder (**Open project folder…**; done when pressed or the window is not the built-in `~\_SimpleHarness-home\Default`), Start your first session (**New session**; done when a session was started or continued in Simple Harness, or pressed), Try a skill or a connector (**Browse skills**; done when pressed), Set up an automation (**New automation…**; done when an automation exists). Done items lose their button (except Change). **Hide** hides it (the palette command brings it back). |
| WNW-01 | **What's new** card (modal): shown once at the first start after an upgrade (instead of the hint cards; never on a new install), "You upgraded from X…", five bullets each with **Show me** (opens the guide topic in the Help tab), and **Release notes** (the changelog). Help ▸ **What's new** reopens it. |
| TRMS-01 | **Plain-language terms**: the first use of a Simple Harness term in a view has a dotted underline; hover or keyboard focus shows its definition (also the accessible description). The guide's Glossary is generated from the same list (session, tab, turn, conversation, chat, project folder, Started here, History, My items, Scoped, …). |
| FIN-01 | **Finish setup banner** (32 px, under the ribbon, counter-zoomed) when the Doctor is not green at start: "Simple Harness isn't fully set up on this machine:" (or "Simple Harness needs your attention:" when only a connector check failed) with up to three reasons each naming the problem ("Copilot CLI is not signed in", "Connector secret `<name>` of <work type> is missing", "<work type>: health check failed at the last check"); **Finish setup** (opens the setup wizard at the Check step for this install) / **Not now** (remembered per version in `~\.simple-harness\setup-banner.json`). The banner follows every Doctor run and disappears when green. |

## 25. Undo

| ID | Feature |
|---|---|
| UND-01 | **Undo toasts** (10 s) after: **Clear all** queued prompts or removing one (restored at their old positions after reloading the queue), Home ▸ **Clear queue (n)**, deleting an automation (restored with its history), deleting a chain. |
| UND-02 | **Reopen closed tab** (Ctrl+Shift+T, Ribbon ▸ Session) restores the last closed tabs (up to 10) instead of an undo toast. |

## 26. Settings

| ID | Feature |
|---|---|
| SET-01 | **Settings** opens as a centre tab (File ▸ Settings…, QAT ⚙, Ctrl+,, palette, deep links from cards and the palette's `#` group). Left page list (190 px): **General, Appearance, Sessions & models, Agents & automation, Connectors, Skills, Instructions, Project folder, Accounts, Advanced**; page area ≤ 860 px with a narrow layout under 680 px. Each page: heading with icon and description, grouped fieldsets, rows (label + control), dim hints, `<details>` disclosures for advanced blocks. |
| SET-02 | **Save as you change.** Fields that live in `config.json` show *applies on next launch* and a **Restart now** bar (restart goes through the running-turns dialog). `set_config` accepts only `repoRoots`, `updateUrl` (an http(s) URL or empty) and `defaultPolicy` (a configured policy). Work-type definitions are saved by the Connectors editor (HOOK-GEN-02) and apply at once, without a restart. |
| SET-03 | **Search settings** box at the top ("Search settings (for example: permissions, zoom, connectors)"): shows the matching groups of every page under their page names, plus link rows for Skills, Instructions and Accounts; *No setting matches …* otherwise. Searching or jumping to a Power-only control shows it in Simple. |
| SET-04 | **General**: **Layout** (Simple / Power radios with one-line descriptions); **New sessions ▸ Default folder** (blank = the project folder; Browse; **Use the project folder**); **Favorite folders** (inline list, seeded presets; listed under ★ in new-session forms); **Start-up**: *Open the Doctor at launch when a core check fails* (on); **Notifications**: a question is waiting / a turn failed / a turn finished / **New work items** (all on; only when Simple Harness is not in front; permission cards follow the question setting; new work items per HOOK-GEN-15) and **Flash the taskbar for new work items** (off); **Hints**: *Show hints at startup* (on), **Reset seen hints**, **Show hints now**. |
| SET-05 | **Appearance**: Theme (4 swatches), Zoom, Density (Comfortable / Compact), Animations (Follow Windows / On / Off), Ribbon (Full / Simplified) + *Collapse the ribbon*, **Terminal Chat: last lines** (200, 10–5000). |
| SET-06 | **Sessions & models**: **Defaults for new sessions** — Permissions (radio per level, a **Recommended** chip on Allow all, note "Scoped asks only on ACP") and the orchestrator's Model (Auto) / Effort / Context (Long); **Always-allowed commands (Scoped)** (PRM-09); disclosure **Engine and the rule text sent to the model** — Engine rule on/off, **Recover from network errors** (on), the rule texts **[Power]**, **Session engine: start new sessions with** Classic / ACP (Classic), **Warm ACP processes, at most** (8, 1–64; invalid input resets to 8), **Warm now** + **End all**, **Models** (discovered list, when, models on top, **Refresh now**); disclosure **Context window and compaction** — **Prompt cache** (Ask / Auto / Off; threshold 200k) and the **context window table** **[Power]** with *Reset to defaults*. |
| SET-07 | **Agents & automation**: **Sub-agent models** (SUB-05) + Terminal Chat default, *Reset*; **Questions** — *Allow agents to ask me questions during a turn* (on), *Wait for an answer* (30 min, 1–1440), *Number the choices* (1. / 1) / a. / a) / none), and a **Rule texts** disclosure **[Power]** with the three read-only ask-rule texts (bridge, read-only, unattended; RUL-01/03); **Permission requests nobody answers** — Unattended permission timeout (2 min, 1–60); **Automations** — counts + **Open Automations…**; **Relays** — when a relay ends: Inbox + prompt (default) / Inbox only / Off. |
| SET-08 | **Connectors** = the work-type editor (HOOK-GEN-02): the configured work types with **Add work type…**, **Edit**, **Duplicate**, **Test**, **Remove…** and drag to reorder; per work type its refresh interval, filter defaults, noise rules (email types), **Choose conversations…** (messaging types), **Notify me** (HOOK-GEN-15), **Keep for offline reading** and **Clear cache** (email and messaging types, HOOK-GEN-17 / -18); then the built-ins: Git repo roots (one per line, **Add folder**); My items rows shown (5, 10 default, 15, 20, 30, 50; shows the connector count); **Default filters** (WRK-09) with **Reset to built-in defaults**. Work-type changes apply at once. |
| SET-09 | **Skills**: one line, **Open the Skills hub…**. **Instructions**: the editor (INS-06). **Project folder**: PRJ-07. **Accounts**: §28. |
| SET-10 | **Advanced**: **Configuration** (open `config.json`; **Reveal** Simple Harness home); **Conversation history** (LRG-03); **Work caches**: total size and **Clear work caches** (HOOK-GEN-18); **Diagnostics** (open the Doctor). |
| SET-11 | Config not in `config.json` but pushed by the UI to the core at every start: the context-window table + red line, and the ACP cap. Other `config.json` keys (defaults): `copilotPath "copilot"`, `pythonExe ""` (empty = auto-resolve; used only when a work type or skill needs Python), `skillsDir`, `defaultCwd ~`, `maxConcurrent 4`, `connectorConcurrency 4` (connector processes at once, 1-8), `sessionListLimit 150`, `repoRoots`, `policies`, `defaultPolicy "allow-all"`, `models`, `modelDiscovery true`, `defaultWorkspaceRoot`, `updateUrl ""` (empty = updates off), `sessionHide*`, `permissionRules`, `permissionTimeoutMin 2`, `defaults`. Work-type definitions are not in `config.json`: they are stored in `~\.simple-harness\global.json` under `workTypes` (an array in Work-mode order, 04 §2.1), never with secrets or secret values. Missing keys are written back with their defaults on load (`permissionRules`, `permissionTimeoutMin` and `defaults` are not in the default set; they are written only when changed, and their defaults apply in code). Concrete defaults: `repoRoots` = [home]; `sessionHideClients` = `["harness-probe","probe"]`; `sessionHideNames` = `(?i)reply with (exactly\|just)`, `(?i)e2e test`, `(?i)\bprobe\b`; `sessionHideCwds` = `(?i)harness-scratch`, `(?i)harness-[a-z-]*probe`, `\.simple-harness\` folders; fallback `models` = "", auto (model discovery fills the real list). |

## 27. Doctor, About, Updates

| ID | Feature |
|---|---|
| DOC-01 | **Doctor** (Help ▸ Doctor, File ▸ Doctor…, Settings ▸ Advanced, error cards, `harness.exe --doctor --out F`): a centre view of grouped checks with status ✓ ! ✗ i, "core" tags, a "core OK" badge and **Re-check**. Groups: **Runtime** — WebView2 (core), Copilot CLI ≥ 1.0.80 (+ version; core), sign-in (core), **ACP handshake** (`copilot --acp` + `initialize` in a temp `COPILOT_HOME`, any session it created removed; reports agent version and seconds; a non-core warning-level row, always shown); **Tools** — git (optional, for Git repos), Python ≥ 3.11 (optional; checked only when a work type or an installed skill needs it, otherwise an *i* line), **Instruction files** (warns when two global instruction files that load into every session — `~\.copilot\copilot-instructions.md`, `~\.claude\CLAUDE.md`, `~\.copilot\instructions\*.instructions.md` — share rules, with the shared line count and the tokens sent twice per request); **Connectors** — one row per configured work type from its `health` verb (or a test read when it has none), plus each declared secret's presence (HOOK-GEN-08). |
| DOC-02 | **Fix** buttons: **Open Accounts** (Copilot sign-in row, a missing or rejected connector secret; opens Settings ▸ Accounts on that card), **Edit work type** (opens the Connectors editor on that type), **Sign in…** (Copilot CLI), **Release page** for an old Copilot CLI. Below: an **Updates** row and the checkbox *Open the Doctor at launch when a core check fails*. |
| DOC-03 | Secret rows read Windows Credential Manager with `CredReadW` only (presence and LastWritten, never the secret; no `cmdkey` parsing) and the last test result from the Accounts status cache `~\.simple-harness\accounts-status.json` (no secrets or fingerprints); a secret written after the last check is not judged by it and is re-tested at once. |
| DOC-04 | The Doctor opens at launch (with a warning toast) when a core check fails, unless switched off. |
| ABT-01 | **About** (Help ▸ About, File ▸ About Simple Harness): logo, version, backend "Tauri · Rust", component versions, Simple Harness home, **Copy diagnostics**. |
| UPD-01 | **Updates** (Help ▸ Updates — label "**Update <ver>**" and toggled on when newer —, the Doctor's Updates row, the "is available" toast; palette *Check for updates*), plus a quiet daily check that toasts when a newer version exists. Never automatic. |
| UPD-02 | **Check**: the GitHub-releases-compatible endpoint in `updateUrl` (`<updateUrl>?per_page=20`; empty `updateUrl` = updates off and the Help ▸ Updates button explains so; a token is sent only to `api.github.com`). Latest = highest version among non-draft releases, pre-releases included ("(pre-release)" appended); no channel setting; no other fallback. **Update now** is offered only when newer, a `SimpleHarness-v<ver>-win-x64.zip` asset exists and a 64-hex SHA-256 is published with the release; otherwise the dialog explains why and offers **Release page**. |
| UPD-03 | **Update now**: download the zip to `~\.simple-harness\updates`, verify **SHA-256** (mismatch → deleted, nothing installed), unzip (Rust), install into this installation's folder with the package's own `harness.exe --install --quiet --dest <dir> --no-path --no-shortcut --no-doctor --out <json>` (running files kept as `.old-<time>`; a failed install restores them); progress phases download / verify / unzip / install / done with a bar; Close blocked while busy. Then **Restart now** (through the running-turns dialog) or **Later** (toast: the new version starts next time). The first start of the new version says *Updated from x to y* and runs the Doctor. |

## 28. Sign-in and Accounts

| ID | Feature |
|---|---|
| ACC-01 | **Copilot CLI sign-in** from the status-bar account menu, the File menu and the palette: **Sign in…** runs `copilot login` (browser OAuth) in a console window; **Sign out…** runs `/logout` in an interactive `copilot` (the CLI has no non-interactive logout); **Refresh**; a warning when a token environment variable overrides the stored login. |
| ACC-02 | **Accounts** (Settings ▸ Accounts and the setup wizard's Sign in step; also the account menu's **Accounts…**, the credits gauge, the palette, Doctor **Open Accounts**, which highlight that card): the **Copilot CLI** card on top, then **Connector secrets**. Each card shows a status (✓ ! ○ i), a line (*Verified*, *Rejected at the last check*, *Stored*, *Not set up*) and, for secrets, only a **fingerprint** (`len=N sha256:xxxx`). **Re-check** reads every card again. |
| ACC-03 | **Copilot CLI** card (top; in Settings it also shows who is signed in and **Sign out…**): **Sign in with browser** / **Sign in another account** (`copilot login --web-flow`, no console window; "Waiting for the browser…" with **Cancel**) or **Use a device code** (`--device-code`: large code with **Copy** and **Open link**). |
| ACC-09 | **Connector secrets**: one card per secret name every work type declares (`secrets[]`), grouped by work type (icon + label): stored in Windows Credential Manager as `SimpleHarness:<typeId>:<name>`; **Paste** (masked; **Save**), **Replace**, **Remove** (asks first in the app's modal dialog) and **Test** (runs the type's `health` verb with the stored secret and records *Verified* / *Rejected at the last check*). When no work type declares a secret the list reads *No work type declares a secret.* |
| ACC-08 | **Secrets are never shown, logged or returned**: a pasted value goes straight to the Rust side, which writes it to Credential Manager (`CredWriteW`) and clears the field at once; it is handed to a hook only at call time: to a CLI hook as the environment variable `SH_SECRET_<NAME>` of that one process, to a web list by substitution into its request headers / body / URL in the Rust core (04 §8.2), never as a command-line argument; it never appears in logs, profiles, backups, error details or the UI (fingerprint only). One secret job at a time. In the wizard **Skip for now** changes nothing. |

## 29. Setup wizard, install, uninstall, packaging

| ID | Feature |
|---|---|
| SWZ-01 | **Setup wizard**: `harness.exe --setup [--step …]` from the unzipped package (`Setup Simple Harness.cmd` beside the `SimpleHarness` folder runs `SimpleHarness\harness.exe --setup` and says so if run from inside the zip). Its own window, same themes. **Per user, never elevated**: default folder `%LOCALAPPDATA%\Programs\SimpleHarness`, user PATH, `HKCU` only; a folder you cannot write to (e.g. Program Files) is refused with a plain message. Nothing is written before **Install**; **Back** and **Cancel** work until then. Exit 0 installed, 1 failed, 2 cancelled. |
| SWZ-02 | Steps: 1 **Welcome** (version, "Upgrade from X detected" (from the Apps & features entry, else the default folder, else a running `harness.exe`) or "this is a fresh install"); 2 **Location** (folder with **Browse…** and a live check: OK / "Simple Harness x is installed here: it will be upgraded" / why not; a non-empty folder of another app or one holding your profile or Copilot data is refused; **Start-menu shortcut** on, **Add to PATH** on, **Desktop shortcut** off); 3 **Check** (Copilot CLI ≥ 1.0.80, WebView2: *OK* / *Missing* / *Too old* with a link; git and Python: *Optional*; **Check again**; a missing or too-old Copilot CLI blocks Install with the install link); 4 **Install** (summary of every choice, then copy the app, shortcuts, PATH, Apps & features with a progress bar and **Show the log**; a failed copy is rolled back: "Your previous Simple Harness is unchanged"; the window cannot close during the copy; error card **Retry**, **Back**, **Copy details**, **Close Simple Harness and retry** naming the PID); 5 **Connectors** (**Import a profile…** (PRF-03, with its diff; imported command / web work types arrive *Needs review*, HOOK-GEN-11) and / or **Add work type…** (HOOK-GEN-03); lists what is configured, with **Paste…** for any declared secret still missing (ACC-09); **Skip for now**; an upgrade keeps existing work types); 6 **Sign in** (the Copilot CLI card of ACC-03; **Skip for now**); 7 **Finish** (Doctor summary, warn-state checks listed, **Default permissions for new sessions** — Allow all pre-selected *Recommended: most skills need it*, an existing install keeps its level —, **Layout** Simple / Power, a **Missing parts** note with **Fix <part>** and **Back**, **Launch Simple Harness** (ticked), **User guide** and **Release notes** links). |
| SWZ-03 | **Simple Harness is running** from the chosen folder: **Close Simple Harness and continue** (Simple Harness is asked to close and its running-turns dialog decides; if it stays open the install stops and says so) or **Install anyway, use it after restart** (files in use renamed and replaced). |
| SWZ-04 | **Uninstall**: Windows Settings ▸ Apps ▸ **Simple Harness** ▸ Uninstall (the `HKCU\…\Uninstall\SimpleHarness` entry: name, version, publisher, icon, folder, size) or `harness.exe --uninstall`. Closes the app first (running-turns dialog), removes exactly the files in the install manifest `INSTALLER.files`, the Start-menu and desktop shortcuts, the PATH entry, the Apps & features entry and the notification AUMID key; other files in the folder are kept; files in use are deleted right after the window closes (deferred clean-up marker). **Also delete my settings, history and connector secrets** (`~\.simple-harness` and the `SimpleHarness:*` Credential Manager entries; off). **`~\.copilot` is never touched** (skills, sessions stay). Error card: **Retry**, **Close Simple Harness and retry**, **Open folder**. |
| SWZ-05 | **Headless**: `harness.exe --install [--dest DIR] [--quiet] [--no-path] [--no-shortcut] [--desktop] [--no-doctor] [--close-running] [--out FILE]` installs from the package folder it runs in (prints a Doctor report unless `--no-doctor`; `--out` writes a JSON result; exit 0 / 1, 2 usage error). `harness.exe --uninstall --quiet [--dest DIR] [--delete-data] [--close-running] [--out FILE]`. |
| SWZ-06 | **`install.ps1`** (in the package): with no parameters opens the setup wizard (waits, returns its exit code); with `-Quiet`, `-Dest`, `-NoPath`, `-NoShortcut`, `-NoDoctor`, `-DryRun` (shows the command) or `-Yes` runs the silent `harness.exe --install`; an unknown argument exits 2. |
| PKG-01 | **One Rust install engine** behind the wizard, `--install`, `--uninstall`, `install.ps1` and Update now: copy with in-use renames (`*.old-<timestamp>`, also through another path form of the same folder) and rollback; replaces only files the package brings; leftover `*.old-*` removed by the next install; writes `INSTALLER.files`; a failed fresh install removes what it copied; user PATH kept as `REG_EXPAND_SZ` with `WM_SETTINGCHANGE` broadcast; Start-menu (and optional desktop) `.lnk` with the AUMID; Apps & features entry. |
| PKG-02 | **Package**: one zip `SimpleHarness-v<ver>-win-x64.zip` (no bundled Copilot CLI, Python or skills; needs Copilot CLI ≥ 1.0.80 on PATH) containing the `SimpleHarness` folder (`harness.exe`, `harness-ask.exe`, `WebView2Loader.dll` (and `libunwind.dll` for a gnullvm build), `docs\USER-GUIDE.md`, `docs\FEATURES.md`, `docs\guide-img\*.png`, `profiles\example.json`, `install.ps1`, `INSTALLER` marker, `INSTALL.txt`) and `Setup Simple Harness.cmd`. A release publishes the zip with its SHA-256 in the release notes (UPD-02). |
| PKG-03 | **Setup exe** `SimpleHarness-Setup-v<ver>.exe` (`harness-setup.exe`: verifies its embedded payload's SHA-256, checks for WebView2, unpacks to `%TEMP%\harness-setup-<ver>-<pid>` and starts the wizard; exit codes 3/4) is optional and distributed only when code-signed; the zip is always the primary download. |
| PKG-04 | **Copilot CLI resolution**: `copilotPath` (default `copilot` on PATH). A version below 1.0.80 is a core Doctor failure with the install link; the app never installs or bundles the CLI. |

## 30. Backup and restore

| ID | Feature |
|---|---|
| BAK-01 | **File ▸ Backup state…** / `harness.exe backup [file.zip]`: a `.zip` of `~\.simple-harness` (default `~\harness-backup-<stamp>.zip`) without caches (the email and messages work caches only when **Include work caches** is ticked in the backup dialog; they stay encrypted for this Windows user, HOOK-GEN-17) and WebView2 data (`ebwebview\`, `webview-py\`) and without `*.old*`, `*.bak*`, `*.migrated` leftovers (also skipped: `acp\`, `asks\`, `e2e-shots\`); the target must end in `.zip` and may not be inside `~\.simple-harness`; at most 65,535 entries; written as `<file>.zip.part` then renamed so a failed backup leaves no truncated zip. CLI prints a JSON result, exit 0 / 1. |
| BAK-02 | **File ▸ Restore state…** / `harness.exe restore <file.zip> [--out F]`: refused while another Simple Harness window is open; an encrypted zip, an unsafe entry path or more than 8 GB unpacked is refused; the replaced state is kept as `harness-pre-restore-<time>.zip`; extracted through a `.harness-restore-<stamp>` staging folder; saving is frozen during the restore; Simple Harness restarts afterwards. Backups never include `~\.copilot` (sessions, skills, credentials stay where they are). |

## 31. Keyboard shortcuts

| ID | Feature |
|---|---|
| KEY-01 | **Help ▸ Keyboard shortcuts** view (Ctrl+/, also from the prompt box; Help tab button; status-bar ⌨; palette): every shortcut in a tab, grouped **Help, Window, Layout, Prompt box, Questions, Menus, lists and dialogs, Tab strip, Terminal**, with a filter box. It is generated from the command registry plus a context-key list, and the user guide's table is test-checked against the same list. The rebuild must list **every** key below in that view (incl. Alt+F and Ctrl+Shift+A). |

### 31.1 Complete key table (KEY-02)

| Group | Keys | Action |
|---|---|---|
| Help | F1 | User guide in the right pane (Help tab) |
| Help | Ctrl+/ | Keyboard shortcuts view (works in the prompt box too) |
| Window | F5 | Refresh all sections, bypassing caches |
| Window | Ctrl+K | Open / close the palette (Go to…) |
| Window | Ctrl+Shift+P | Change the permissions of this session |
| Window | Ctrl+F | Find in the open conversation (Enter / Shift+Enter next / previous, Esc closes) |
| Window | Ctrl+N | New session |
| Window | Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab (also in a terminal) |
| Window | Ctrl+1 … Ctrl+8 / Ctrl+9 | Go to tab 1–8 / the last tab (number row or numpad) |
| Window | Ctrl+Q | Close the current tab (a running turn asks first; never quits the app) |
| Window | Ctrl+J / Ctrl+Shift+J | Attention Center, then next / previous item that needs you |
| Window | F6 / Shift+F6 | Next / previous pane (left, conversation, right, status bar, Attention Center) |
| Window | Ctrl+Shift+PgUp / PgDn | Move the active tab left / right (also in a terminal) |
| Window | Ctrl+Shift+T | Reopen the last closed tab |
| Window | Ctrl+, | Settings |
| Window | Ctrl+L | Caret to the prompt box (in a terminal: clear screen) |
| Window | Alt+F | Open the File menu (not in a terminal or with a modal open); Esc closes it |
| Window | Esc | Close the palette, Attention Center, Automations, Send to, Open project folder, Add work type, confirm dialogs, About, link offer / menu, drawers; in the close dialog = Cancel; in a filter/search box with text = clear it (caret stays) |
| Layout | Ctrl+B | Collapse / expand the left pane (a drawer when narrow) |
| Layout | Ctrl+Alt+B | Show / hide the right pane (a drawer when narrow) |
| Layout | Ctrl+Shift+M | Maximize / restore the conversation |
| Layout | Ctrl+F1 | Collapse / expand the ribbon |
| Layout | Alt+1 / 2 / 3 / 4 | Centre only / left+centre+right / left+centre / centre+right (same key within 5 s restores; also in a terminal) |
| Layout | Alt+` / Alt+Shift+` | Next / previous layout (also in a terminal) |
| Layout | Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / 100 % |
| Prompt box | Enter | Send (turn running: queue; question pending: answer) |
| Prompt box | Shift+Enter | New line |
| Prompt box | Ctrl+Enter | Turn running: steer; question pending: send a normal prompt |
| Prompt box | Ctrl (held) | Turn running: Queue ▶ becomes Steer ⤳ |
| Prompt box | Esc Esc | Stop the running turn (twice within 1 s, empty box, nothing else open; asks first when sub-agents run) |
| Prompt box | / (first char) or Ctrl+Space | Commands menu |
| Prompt box | ! (first char) | PowerShell mode; Enter runs |
| Prompt box | ↑ / ↓ | Prompt history (caret on first / last line); Esc returns to the draft |
| Prompt box | Shift while dropping | Plain-text reference instead of a chip; Explorer files insert `@path` |
| Questions | Alt+R | Take the ★ recommended choice (never a destructive choice) |
| Questions | Alt+S | Skip the question |
| Questions | 1, 2, … or a, b, … then Enter | Pick that choice |
| Questions | Alt+O / Alt+S / Alt+D | Permission card: allow once / allow this exact command for the session / deny (Alt+S skips a pending question first) |
| Menus, lists, dialogs | ↑ / ↓, Enter | Commands menu, palette, folder suggestions: select, pick |
| Menus, lists, dialogs | Ctrl+Enter | Commands menu `/skill`: open the skill's terminal; palette: open session / transcript in a new tab |
| Menus, lists, dialogs | Esc / Backspace | Commands menu: close; in the agent or skill list: back |
| Menus, lists, dialogs | Enter / Esc | Queue item being edited: save / cancel |
| Menus, lists, dialogs | Enter / Esc | Add to My items, Open project folder path, Settings fields: save or open / close; conversation picker and Add work type: Esc closes |
| Menus, lists, dialogs | Enter | Focused row, tab or section header: open / toggle |
| Menus, lists, dialogs | ←/→, ↑/↓, Home, End | Roving focus in tab bars, ribbon tabs and lists |
| Tab strip | Mouse wheel | Scroll the tabs |
| Tab strip | Drag, Esc | Move a tab; Esc cancels the drag |
| Terminal | Ctrl+C | Copy the selection (no selection: ^C); a `copilot` tab's own copy reaches the Windows clipboard |
| Terminal | Ctrl+V or right-click | Paste (PowerShell tabs: right-click opens the menu Copy / Paste / Ask about selection / Explain last command) |
| Terminal | Ctrl+Shift+F | Find in the terminal (Enter / Shift+Enter, Esc) |
| Terminal | Ctrl+Shift+A | Terminal Chat: ask about the selection (or the last lines) |
| Terminal Chat | Enter / Esc | Ask / collapse the strip |

### 31.2 Command registry (palette labels, icons)

`help.getting` Getting started (rocket) · `help.guide` User guide (document, F1) · `help.shortcuts` Keyboard shortcuts (keyboard, Ctrl+/) · `help.hints` Hints… (sparkle) · `help.start` Start here (checkmark; palette only) · `help.about` About Simple Harness (info) · `help.doctor` Doctor (shield) · `help.updates` Check for updates / Updates (arrow_down) · `help.whatsnew` What's new (gift) · `help.report` Report issue (ticket_diagonal; only with a profile URL) · `file.importProfile` / `file.exportProfile` (arrow_import / arrow_export) · `view.simple` / `view.power` · `view.theme.classic/.light/.dark/.hc` (color; current disabled) · `win.refresh` Refresh all (F5) · `win.palette` Go to… (Ctrl+K) · `win.find` Find in the conversation (Ctrl+F) · `win.new` New session (Ctrl+N) · `win.nextTab` · `win.tabN` · `win.closeTab` Close tab (Ctrl+Q) · `win.attention` Attention Center (Ctrl+J; icon **warning**) · `win.nextAttention` / `win.prevAttention` · `win.panes` (F6) · `win.moveTab` · `win.reopen` Reopen closed tab (Ctrl+Shift+T) · `win.settings` Settings (Ctrl+,) · `win.composer` Go to the prompt box (Ctrl+L) · `win.esc` · `win.stop` Stop the turn (Esc Esc; when running) · `lay.left` (Ctrl+B) · `lay.right` (Ctrl+Alt+B) · `lay.max` Maximize the conversation (Ctrl+Shift+M; icon **maximize**) · `lay.ribbon` Collapse the ribbon (Ctrl+F1) · `lay.layouts` (Alt+1..4) · `lay.cycle` (Alt+`) · `lay.zoom` / `lay.zoomOut` / `lay.zoom100` · `lay.reset` Reset layout · `file.openFolder` Open project folder… · `file.reveal` Go to the project folder · `file.backup` / `file.restore` · `file.skills` Skills · `file.agents` Custom agents · `file.exit` Exit · `sess.permissions` Change permissions for this session… (Ctrl+Shift+P) · `sess.rename` Rename session… · `sess.pin` Pin or unpin the session · `sess.copyId` Copy session ID · `sess.clearQueue` Clear queue · `auto.open` Automations · `auto.chain` Chain to another session… · `auto.pause` / `auto.resume` · `acct.accounts` Accounts · `acct.signin` Sign in to GitHub… · `acct.another` Sign in another account… · `acct.signout` Sign out…

## 32. Known limits

| ID | Limit |
|---|---|
| LIM-01 | Windows x64 only; per-user install only (no per-machine install, no start-at-sign-in); a gnullvm build needs `libunwind.dll` beside the exes. |
| LIM-02 | Unless a certificate is configured (`SH_SIGN_THUMBPRINT`), `harness.exe`, `harness-ask.exe` and the setup stub are unsigned, so SmartScreen may ask; unsigned setup exes are not distributed (the zip is the download). |
| LIM-05 | ACP cannot set the context tier (first and model-change turns run on Classic); permissions, standing instructions and question settings are fixed when an ACP process starts (a change restarts it); ACP turns cannot outlive Simple Harness; ~250 MB per warm process. |
| LIM-06 | **Enter** on an ACP session whose turn is idle but has running background sub-agents cancels them (CLI behaviour) — use Ctrl+Enter (steer) or the Sub-agents chip. A network error cannot be answered with an automatic "keep waiting" prompt (it would cancel sub-agents on ACP; a second Classic process cannot reach them). |
| LIM-07 | Exit with an ACP turn still running while a shell its agent started attached (`mode: "async"`) is alive: Exit asks *Turns are running*; **Exit anyway** ends Simple Harness, that shell and the ACP process (detached shells and `Start-Process` children survive). |
| LIM-08 | Classic `copilot -p` exits ~10 min after the main agent goes idle and cancels background sub-agents (auto-continue covers this at most twice); a Classic steer stops and resumes the turn. A failed sub-agent cannot be reconnected; Resume work… only prepares a hand-off. |
| LIM-09 | Classic cannot ask: under Scoped an unlisted command is refused on Classic turns; read-only turns cannot run `harness-ask` (the question comes back as the next prompt). Scoped decides by command text; it is not a sandbox. |
| LIM-10 | `~\.simple-harness\permissions\*.jsonl` has no size cap. |
| LIM-11 | Automations run only while their project folder's window is open; non-Scoped runs always use Classic; the new-session target was not live-tested with model turns. |
| LIM-12 | Large sessions: a newest event larger than the load window with no newline yet can be lost (Load earlier cannot recover it); very large sessions stay heavy; an expanded partial turn closes after a Load earlier adds steps to it. |
| LIM-13 | Voice input only where WebView2 provides speech recognition (en-US); otherwise Win+H. |
| LIM-14 | Terminal tabs come back after a restart as new shells only (no scroll-back; `copilot` tabs not reopened) and cannot be popped out to Windows Terminal (use Console ▾ ▸ Open in external window). |
| LIM-15 | Live step view shows live output and reasoning only for ACP turns. |
| LIM-16 | Settings stored in `config.json` (repo roots, update URL and the other keys of SET-11) apply on the next launch; work-type changes apply at once. |
| LIM-17 | Accessibility: under Windows contrast themes a few states are still colour-only (filter chips, artifact chips, context % level); not every view has a top-level heading; some small text is below 4.5:1. Real High Contrast, NVDA / Narrator and real display scaling not tested by hand. |
| LIM-18 | Updates are never automatic and are off while `updateUrl` is empty; Update now needs a published zip and its SHA-256. |
| LIM-19 | Web lists (HOOK-WEB): at most 500 rows per read; lazily rendered pages are scrolled to read; pages needing interactive sign-in open in the right pane first; `auth: "browser"` depends on the WebView2 sign-in state. |
| LIM-20 | Connector hooks are read-only: nothing is written back to a source (no mark-as-read, no reply, no post, no status change); triage, noise and seen state are local to this user and machine. |
| LIM-21 | Messaging unread counts are the app's own seen watermark, not the source's read state; at most the last N messages per conversation are read. |
| LIM-22 | A CLI hook runs with the user's full rights; its output must be one JSON document within the size caps of 04 §3.1.6; a hook that writes prompts or waits for input is ended at its budget. |
| LIM-23 | Connector secrets live in the per-user Windows Credential Manager only: they are not exported with profiles, not included in backups and do not roam; after a restore or on a new machine each must be pasted again. |
| LIM-24 | No vendor connector is shipped: every email, messaging or list source needs a user-written or imported work-type definition and, for CLI hooks, the user's own executable. |
| LIM-25 | The email and messages work cache is encrypted for the current Windows user on this machine (DPAPI): a backup restored for another user or on another machine cannot read it, and those items are read again from the source. Windows notifications for new work items follow Windows Focus Assist / Do Not Disturb and appear only while Simple Harness runs. |

---

## Appendix X1 — Excluded as superseded

Do NOT build these. Build only the current equivalent. Legacy-data migrations (old `state.json`, old theme ids,
`themeMigrated10`, `zoomMigrated23`, `workspacesRoot`, `wsFavs`, `LEGACY_241` instructions, `LEGACY_*` chips/URL/note, 2.3.x
`everyMin` schedules and the 2.3.x field names in `workspace.json`, `uiModeWizard`/`EARLIER_KEYS` upgrade detection,
`SETTINGS_LEGACY` page ids, guide `ANCHOR_ALIASES`, `retired.rs` prompt-mining cleanup, legacy `install.ps1` update path,
"Workspace folder (legacy)" instruction category) are not needed by a product with no legacy users.

| Old feature | Replaced by |
|---|---|
| Python/pywebview prototype backend (`api.ts` pywebview transport, "pywebview · Python" backend name) | Tauri 2 Rust core only |
| Left-pane "Frequent requests"; ⚡ Prompts picker; saved / pinned / mined prompts; Re-mine; prompt mining (`mine.rs`); "Send frequent prompts immediately"; palette ★ saved prompts; Home ▸ Frequent ▾ | Slim Commands menu (`/agent /agents /skill /skills`) |
| Home ▸ New in item folder… | ▶ on a work item |
| Ribbon New window… / "workspace" naming | Open project folder… (Home ▸ Open folder…) |
| Window-height "Auto" density / ribbon | Explicit Density + Ribbon layout (plus auto one-line ribbon under 600 px) |
| Conductor mode placeholder | Nothing |
| Workspaces section (★ / Recent) + rail button | ★ favourites + 5 recent suggestions in the new-session Folder field |
| Bare folder listing in the artifact pane | Folder manager |
| Terminal colours following the app skin; terminal pop-out to Windows Terminal | Shell's Windows default scheme (HC palette); Console ▾ ▸ Open in external window |
| Workspace name/path in the quick bar | Window caption + status bar |
| Kill-on-close job for ACP processes | Gentle end + startup orphan sweep |
| Live split into Terminal / app sub-lists; pills "Terminal" | One Live list with **In use elsewhere** / **Harness** pills; source tag **CLI** |
| Settings ▸ Skills as an install page; Doctor skill installs; Doctor "Setup" form | Skills hub; Setup wizard + Settings pages |
| `install.ps1` console installer with prompts; setup exes as the download | Rust install engine via wizard / `--install`; `install.ps1` shim; zip + `Setup Simple Harness.cmd` |
| Update notify-only | Update now (zip + SHA-256) |
| Help ▸ README; web-only user guide; guide/live steps as artifacts; "Current Artifacts" title; per-version notes inside the guide | Right-pane **Help** and **Steps** tabs; `CHANGELOG.md` |
| Help ▸ Shortcuts toast | Keyboard shortcuts view (Ctrl+/) |
| Status-bar "❓ N questions", "Automations N", "Running n/max", "Tauri · Rust · F5 Refresh" right end, single-row bar | Attention entry (tooltip keeps "Turns running N of at most M"); 3-zone status bar |
| ErrorNote (five places) | ErrorCard + known-error catalogue |
| Left pane two stacked groups "Agent Sessions" / "Work Connectors" / "Work Sessions"; "Historical"; "Other" / "Context items"; "Hosted"/"Workplace"; "Agent Sessions" collapsed-header badges | Needs attention + [Sessions \| Work]; "History", "My items", "Started here"; rail badges |
| QAT New · Find/Resume · Refresh all · Stop · Reopen tab · collapse | QAT New session · Go to… · Stop · Settings · Exit |
| View ▸ Skills / Agents / Settings; File menu Skills / Custom agents | Home ▸ Library; File ▸ Settings / Ctrl+, |
| Help ▸ Start here button | Palette *Start here* (Help has **Getting started**) |
| Scoped selectable on Classic; Scoped = refuse-everything-but-git/python | Scoped is ACP-only and **asks** (permission cards) |
| Automations v1 (fixed every-N-min, session-only, came back paused after restart); delete confirm | Automations (minutes/hours/daily/weekdays/cron, new-session target, history, catch-up, Edit/Duplicate, Undo) |
| Engine-rule waits 30 s / 600 s; network auto "keep waiting" retry timer | ≤ 90 s `read_agent` slices, ≤ 270 s waits; notice + Retry + auto-continue |
| 90 % default zoom; chrome zooming; 200 % max | 100 % default, 11 px floor, chrome at 100 %, 80–175 % |
| Hint cards forever | Stop after 20 sessions |
| Ctrl+K = Views; Ctrl+J = next needs-attention only; Ctrl+0 = a tab | Ctrl+K palette; Ctrl+J Attention Center; Ctrl+0 zoom 100 % |
| Older theme names; three themes | Light / Classic / Dark / High contrast |
| Ribbon tab "Automations"; "Schedules & chains"; Home "Chain…"; "Terminal ▾"; "Policy"; "hold"; Library "Agents"; Settings ▸ Engine / Workspace root / Account / Accounts & setup pages; File ▸ Favorite folders dialog; View ▸ Instructions | **Automate** tab; Automations dialog with **Repeat** / **Chain**; **Chain to another session…**; **Console ▾**; **Permissions**; **Keep this open**; **Custom agents**; Sessions & models / Agents & automation / Advanced, Project folder, Accounts; inline favourites in General; Settings ▸ Instructions |
| Separate Steer button; Send ▶ while running | One primary button Queue ▶ / Steer ⤳ |
| Doctor console fixes for Copilot login and credentials | Accounts cards |
| `harness-ask --mcp` (MCP tools), session archive/hide, keep-awake, I1b icon | Never built — do not build |

## Appendix X2 — Planned / not built

These are not features of Simple Harness. Do not build them unless the rebuild's own plan adds them.

| Item | Note |
|---|---|
| New-session presets | deferred |
| UX CI guardrails (overlap / horizontal-scroll / truncation detectors) | deferred |
| Headings and landmarks (one `h1` per view, named navigation landmarks, list parents) | deferred |
| Manual accessibility legs: real Windows High Contrast, NVDA / Narrator, real 125/150 % scaling | deferred |
| Size cap for `~\.simple-harness\permissions\*.jsonl` | deferred |
| Live e2e for automations' new-session target | deferred |
| Real sandbox for Scoped (it decides by command text) | deferred |
| Code signing; distributing the setup exe | waiting for a certificate |
| Remaining glyph icons converted to Fluent icons | ratchet in progress |
| Write-back verbs for connector hooks (mark read, reply, post, transition) | not built; hooks are read-only (LIM-20) |
| Local Whisper voice input | not built |
| Per-machine install; start-at-sign-in | not built |
| Terminal pop-out to Windows Terminal; scroll-back restore; reopening `copilot` tabs | not built |
| Live output / reasoning in the Steps tab for Classic turns | not built |
| Renaming the Doctor to "Setup check" | proposed only |

## Appendix X3 — Changes from the CCMC 2.5.1 reference behaviour

These are intentional differences from the CCMC 2.5.1 reference (its known defects, fixed). A tester comparing with that app
should expect the Simple Harness behaviour in the right-hand column.

| # | CCMC 2.5.1 reference behaviour | Simple Harness behaviour |
|---|---|---|
| 1 | Commands `win.attention` and `lay.max` referenced icons the icon set lacks, so they rendered without an icon. | They use `warning` and `maximize`; every command with an icon resolves (§31.2). |
| 2 | The Doctor computed an ACP handshake check but no group showed it. | The **ACP handshake** row is shown in the Runtime group as a non-core warning-level row (DOC-01). |
| 3 | My items had no automatic refresh yet a 30 min default interval existed. | My items and every `refreshMinutes: 0` work type have no timer and no stored interval (WRK-03). |
| 4 | Read budgets differed between the UI (90 s / 240 s) and the backend (85 s / 120 s) and the docs. | One source of truth: a work type's `budgetSeconds` (default 90, max 600), used by both UI and backend; built-ins 90 s (WRK-04). |
| 5 | **Alt+F** and **Ctrl+Shift+A** worked but were missing from the Keyboard shortcuts view. | Both are listed (KEY-01, KEY-02). |
| 6 | Browser `confirm()` / `prompt()` boxes were used for continue-or-new on ▶, rename, Esc Esc stop, closing a terminal tab, Instructions restore, directory rebuild, My items rename and a triage label prompt. | Every one is the app's own modal dialog with the same choices (A11Y-04, NEW-08, TAB-05, QUE-07, TAB-07, INS-06, HOOK-MS-02, MYI-05); no browser dialog exists. |
| 7 | Some texts used old names (hint cards, help headings, the rule header pointing to "Settings > Engine"). | Current names everywhere; the engine-rule header points to Settings ▸ Sessions & models. |
| 8 | Credential checks kept a `cmdkey /list:` fallback. | `CredReadW` only, no `cmdkey` parsing (DOC-03). |
| 9 | Dead code shipped (old ❓ button handler, "F5 Refresh" status text, unused CSS, tracked filters, a no-op denial note). | Not built. |
| 10 | One UI chip contained an em dash; some UI strings used "..." instead of "…". | No em dash in any UI string; every UI ellipsis is "…" (PRD-13). |
| 11 | Rows-shown options differed: Settings 5/10/15/20/30/50, ⚙ menu 5/10/20/50. | One list everywhere: 5, 10, 15, 20, 30, 50 (MYI-04, SET-08). |
| 12 | Only Esc Esc asked first when sub-agents were running; every Stop button stopped at once. | Every Stop (QAT, Home, header, Attention Center, Esc Esc) asks first while sub-agents run, otherwise stops at once (QUE-07). |

## Appendix X4 — Removed from the CCMC baseline

Retired IDs are never reused. "Replacement" names the Simple Harness feature that covers the need, if any.

| Retired ID / item | What it was | Replacement |
|---|---|---|
| EML-01..07 | Outlook Inbox connector (classic Outlook COM through a mail skill, DL logic, Processed derivation, noise classes, starting Outlook, `mail-<subject>` folders) | Hook kind `email` (HOOK-EM-01..06); generic triage (WRK-11), noise rules (HOOK-EM-04), item folders (PRJ-09) |
| TMS-01..06 | Teams chats and channels read through two chat skills and a cloud flow; Set up Teams; picker; seen watermark; "n new" binding | Hook kind `messages` (HOOK-MS-01..06) |
| JIR-01..03 | Ticket-tracker "My stories" connector with status chips and the locked issue page | A list work type (HOOK-WEB / HOOK-CLI) with filter chips (HOOK-WEB-04) and `lockPaneToItemUrl` (BRW-02) |
| TSK-01 | Active tasks from the memory skill | None |
| PLN-01 | Future plans from the memory skill | None |
| WRK-06 | "Missing Python package" card with a kit installer | Generic connector errors (HOOK-GEN-06); ERR-02 *Python package missing* |
| WRK-08 | ✓ Tracked badge from memory tasks | None (triage state, WRK-11) |
| WRK-10 | Python provider-script protocol and its environment variables | Connector hook contract (04 §3, §5; HOOK-GEN-01, HOOK-CLI-01) |
| MYI-03 | My items "skill list" kind | Custom list via CLI (HOOK-CLI-02..05) |
| INS-05 | Built-in work-item tracking instruction (record a memory task) | None |
| MEM-01 | Memory map view of the memory skill's files | None |
| ACC-04 | Windows password card (used to create tracker / wiki tokens) | None |
| ACC-05 | Tracker and wiki personal-access-token cards | Connector secrets (ACC-09, HOOK-GEN-04) |
| ACC-06 | GitHub PAT creation card | None (Copilot sign-in, ACC-01 / ACC-03) |
| ACC-07 | Teams set-up card and Outlook report-only card | Connector secrets (ACC-09) |
| LIM-03 | Teams limits | LIM-20, LIM-21 |
| LIM-04 | Outlook limits | LIM-20 |
| (no ID) | Wiki (Confluence) everywhere: My items wiki source, wiki nav strip, update fallback via a landing page, "Open on Confluence" in Help | `hideSiteChromeCss` (BRW-03); `updateUrl` only (UPD-02) |
| (no ID) | Starter kit: kit skill snapshot, core / optional kit skills, `deps.py`, `credentials.py`, package mirror, Install missing / Update from kit, kit status on cards, wizard Components step | Skills hub install from folder / zip (SKL-03, SKL-04); wizard Connectors step (SWZ-02) |
| (no ID) | Full package with bundled Copilot CLI and Python installer; Lite / Full choice | One zip, prerequisites on PATH (PKG-02, PKG-04) |
| (no ID) | Organisation team profile (`profiles\wse.json`), its triage labels and skill-builder note, ticket keys in profiles | Neutral example profile; `workTypes[]` and neutral triage labels (PRF-01, PRF-05) |
| (no ID) | Organisation hosts, repositories, internal domains, update repo and landing page id in config defaults | `updateUrl` empty by default (SET-11) |
| (no ID) | `mail:` citation links and EntryID-based lookup, `.msg` download | `item:<typeId>/<itemId>` links (LNK-05, WRK-12); `.json` item download (RPN-06) |
| (no ID) | Python-first paragraph in the hard-coded engine rule | Optional *Insert recommended rules* snippet (INS-06) |
| (no ID) | Organisation-specific skill names in examples, syntax highlighting for a configuration-management file type | Neutral examples |
| (no ID) | Python as a required prerequisite; Doctor Python packages, kit skills and credential-expiry rows | Python optional (PRD-05); per-work-type health rows (DOC-01) |
| (no ID) | gnullvm toolchain as a requirement | MSVC default, gnullvm optional (PRD-01) |
