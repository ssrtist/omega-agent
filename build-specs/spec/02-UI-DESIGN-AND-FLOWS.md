# 02 · Simple Harness UI design and flow specification

> **Lineage.** Simple Harness is derived from the CCMC 2.5.1 desktop app. This document describes Simple Harness as a product in its own right; the old product name appears only in this note and in Appendix X ("Removed or changed from the CCMC 2.5.1 UI"). Work types and connector hooks are specified in full in `04-CONNECTOR-HOOKS.md` (cited as "04 §n"); this document only shows how they appear in the UI and never repeats their schemas.

**App:** Simple Harness. A Windows desktop GUI around GitHub Copilot CLI. Tauri 2 (Rust core) with a Svelte 5 + TypeScript UI in WebView2, Fluent UI System Icons (SVG), xterm.js, marked + DOMPurify + highlight.js.

**Purpose of this document:** enough precision for an AI coding agent in a new environment to build the app's look, layout and interaction flows from scratch. Only the **current** UI is described. Retired UI (see §0.2 and Appendix X) must not be built.

**Ground truth:** when this document and a screenshot disagree, follow this document. Screenshots in `images\` come from the predecessor app: ignore any integration-specific content in them (vendor sections, brand mark, product name). Suggested source layout for the rebuild: `ui\src\app.css` (all tokens), `ui\src\App.svelte`, `ui\src\components\*.svelte`, `ui\src\lib\{layout,leftpane,rightpane,uimode,statusbar,commands,shortcuts,store.svelte,worktypes}.ts`.

---

## 0. Conventions

### 0.1 Notation
* Sizes are CSS px at 100 % zoom unless stated. "Classic/Light/Dark/HC" are the four themes.
* `Label` in bold or quotes = exact UI text; match it character for character (including `…` U+2026, `›`/`▸`, `·` U+00B7). Never type three dots for an ellipsis.
* Keys are written `Ctrl+Shift+X`. "Esc Esc" = Escape twice within 1000 ms.
* "Simple" / "Power" = the two UI layouts (§2.11).
* `<work type>` = a configured work type (04 §1); its label and icon come from its definition (04 §2). The UI never hard-codes a vendor or service name.

### 0.2 Do NOT build (superseded UI)
| Do not build | Build instead |
|---|---|
| QAT with Find/Resume, Refresh all, Reopen tab, collapse-ribbon buttons | QAT = brand · New session · Go to… · Stop · Settings · spacer · Exit |
| Two stacked left groups "Agent Sessions" + "Work Connectors" | Needs attention + `[Sessions \| Work]` switch + one search box |
| "Current Artifacts" pane title; Live steps / user guide as artifacts | Right-pane tabs **Artifacts · Steps · Help** |
| Status bar "Running N/M", "❓ N questions", "Automations N", "Tauri · Rust · F5 Refresh" | 3-zone status bar (§2.10) |
| Help ▸ Start here ribbon button | Start here via palette (Go to… ▸ Start here) and the empty Home |
| Help ▸ README, Help ▸ Shortcuts list | Help tab (F1) and Keyboard shortcuts view (Ctrl+/) |
| View ▸ Skills/Agents/Settings; File-menu Skills/Agents | Home ▸ Library (Skills, Custom agents); Settings in File (Ctrl+,) |
| Ribbon New window…, New root…, Frequent ▾, New in item folder… | File ▸ Open project folder…, ▶ on a work item |
| Prompts picker / saved / mined prompts | Slim Commands menu (`/agent /agents /skill /skills`) |
| ErrorNote | ErrorCard + error catalogue |
| Workspaces section / ★ Favorites rail button | ★ favourites inside the New-session Folder field |
| Hard-coded vendor sections in Work mode | Git repos, My items, then one section per configured work type (§2.7.5) |
| Browser `confirm()` / `prompt()` boxes | The app's modal dialogs (§3.27) |
| Always-on Help ▸ Report issue | Report issue only when a profile sets `reportIssueUrl` |
| Live list split by host app | Flat Live list with pills |
| Terminal ▾ | Console ▾ |
| Hint cards forever | Hints stop after 20 sessions started here |
| Bare folder listing | Folder manager |
| "pywebview · Python" backend text | About shows the Tauri backend string only |
| Conductor, session archive/delete/fork, keep-awake, terminal pop-out, harness-ask MCP | Nothing (never shipped) |

---

## 1. Design principles and visual language

1. **Office-style ribbon application.** A Microsoft-Office/Configuration-Manager-console idiom: Quick Access row, ribbon tabs with grouped big and small buttons and captions, a File menu (backstage-lite dropdown), a status bar. Users of Office-style consoles must feel at home.
2. **Chrome-like tabs in the centre.** Sessions, terminals and views are tabs with concave "feet", drag-reorder, pin, close, overflow menu, reopen closed tab.
3. **Three panes.** Left = navigation (sessions and work items). Centre = the conversation or view. Right = context (Artifacts, Steps, Help). Panes resize, collapse to a rail/edge and become drawers when narrow.
4. **Dense, desktop-first.** Base font 12-13 px, row height 20-25 px, 24 px status bar. Information-dense lists with right-aligned ages and small pills. Never below an 11 px text floor.
5. **Skins, not layouts.** Four themes change only tokens; the layout is identical. Every colour is a token (§4); components never use literal colours.
6. **Plain-language labels.** Sentence case ("New session", "Go to…", "Keep this open"). Verbs on buttons. Dialog-opening commands end with `…` (U+2026). Tooltips end with the shortcut in parentheses: `Go to… (Ctrl+K)`.
7. **No em dashes in UI text.** Use a colon, comma or `·` instead ("Steer delivered: the agent picked it up from its inbox"). The "Notify when done" tooltip reads "Notify me when this turn finishes: Windows toast and taskbar flash, only when Simple Harness is not in front".
8. **Glossary terms.** The first use of a defined term in a view (e.g. "Scoped", "Project folder", "Steer", "Work type") is rendered by a `Term` component: dotted/solid underline, `tabindex=0`, `aria-description` = the glossary definition; later uses render plain. Glossary in Appendix 9.6.
9. **Progressive disclosure.** Simple layout hides advanced controls (§2.11); everything stays reachable through Go to… (Ctrl+K). Advanced settings sit in `<details>` blocks.
10. **User actions open things; background events only mark them.** A new turn never steals focus or switches the right-pane tab; it sets a dot/unread/attention flag instead.
11. **Recoverability.** Destructive list removals use an Undo toast (10 s) instead of a confirm. Irreversible or turn-killing actions confirm, always in the app's own modal (§3.27), never a browser `confirm()`/`prompt()`.
12. **Errors are cards, not alerts.** One ErrorCard pattern everywhere: title, one sentence, action buttons (first = primary), collapsible Details, "What is this?" help link.
13. **Keyboard-complete.** Every command has a palette entry; roving focus in bars and lists; F6 pane cycling; all dialogs trap focus.
14. **Vendor-neutral.** Every integration is a work type configured by the user or a profile (04). Labels, icons, chips and triage words come from data, not code.

---

## 2. Main window anatomy

### 2.1 OS window
* Native Windows frame and caption (no custom title bar). Window: default **1600×960**, minimum **1000×600**, resizable, created hidden and shown when the UI is ready (a brief splash = About card in splash mode). HTML5 drag and drop is handled by the WebView (`dragDropEnabled:false`).
* Caption text at runtime: **`<project folder name> - Simple Harness`** (hyphen-minus).
* Page grid (`.app`): `grid-template-rows: auto 1fr auto` = ribbon, panes, status bar; with the setup banner `auto auto 1fr auto`. The body never scrolls (`overflow:hidden`).

### 2.2 Full-window wireframe (Power layout, Classic theme, wide ≥1440)

The example project has two configured work types, "Inbox" (kind `email`) and "Tickets" (kind `list`); names are illustrative only.

```
┌──────────────────────────────────────────────────────────────────────────────────────────────────────┐
│ [native caption] demo - Simple Harness                                               _   □   ×      │
├──────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ [SH] Simple Harness   [+] [⌕] [■] [⚙]  ..................................................... [⇥] │ QAT 30 px (accent bg)
│ [File] Home  Session  Automate  View  Help                                                           │ tabs ~25 px
├──────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ ┌───────┐┌─────────────────────┐┌──────┐┌────────────────────┐┌─────────────────────────────┐┌───────────────────┐┌───────────────────┐
│ │  ⟳    ││  +      ⧉ Open      ││  ⌕   ││  ■    🗑 Clear      ││  ➜     ⇢ Chain to another   ││ ▣        📂Explorer││  ✧       🤖       │ body 90 px
│ │Refresh││ New     folder…     ││Go to…││ Stop   queue (2)    ││Send to…  session…           ││Console ▾          ││Skills  Custom     │
│ │       ││session              ││      ││                     ││                             ││                   ││        agents     │
│ └Refresh┘└────────New──────────┘└Find──┘└───────Turn─────────┘└────────────Share────────────┘└──────Open─────────┘└──────Library──────┘ captions 11 px
├──────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ ⚙ Some core requirements are missing…                                   [Finish setup] [Not now]   │ optional setup banner 32 px
├────────────────────────────┬┬──────────────────────────────────────────────────┬┬────────────────────┤
│ ⚑ Needs attention 3  next Ctrl+J ││ ●Release notes 🔄× │ Licence audit × │ +  ......  ⌄  ⤢ ││ 📄Artifacts• ⇶Steps ?Help ▭│
│ (? Question) Patch window   2m ││──────────────────────────────────────────────────││ turn 4 · Release notes ☐Keep this open│
│ (⛨ Permission) Licence audit now││ Release notes review                    ⟳ [⑂ 2 sub-agents▾]││ [changes.csv][notes.md][Ticket 1038]│
│ (✕ Failed) Backup job      5m ││ c0ffee… · C:\work\demo   [Allow all][⚡15][■ Stop][🔔 Notify││ 📄 C:\work\demo\out\changes.csv   │
│ [💬 Sessions | ✉ Work]      ▭ ││   when done: on][▣ Console ▾]                     ││   [↓▾][📌][↶][↗]                  │
│ [⌕ Filter sessions… (Enter: search conversations) ×]││─────────────────────────────────────────────││ ┌Area─┬Change───┬Old┬New┐          │
│ (Inbox)(Tickets)(Repo)(General)││          ┌You · 13:02──────────────────┐   ││ │ …   │ …       │ … │ … │          │
│ ▾ 📌 Pinned 2                ││          │ Compare the release branch… │   ││ └─────┴─────────┴───┴───┘          │
│   ● Release notes    ⚡41% 40s ││          └─────────────────────────────┘   ││ 7 rows · 4 columns                 │
│ ▾ 👤 Live 1           ⟳ 8s  ││ ┌Copilot · 13:02 · claude-opus-5.5──────────┐ ││                                    │
│   ● Licence audit (Harness) now││ │ Reading CHANGELOG.md and …                │ ││                                    │
│ ▾ 🤖 Started here 4   ⟳ 30s ││ └───────────────────────────────────────────┘ ││                                    │
│   (◷ Classic)(⚡ ACP)          ││  ▸ ⟳ Working · 3 steps · reading changes.csv   ││                                    │
│   ○ Server build ⚡12%     2d ││ ┌▌? Copilot asks · waiting 2m ……… Skip (Alt+S)┐││                                    │
│ ▾ 🕘 History 14       ⟳ 1m  ││ │▌Which maintenance window?                    │││                                    │
│   ○ Old triage [vscode]   5d ││ │▌(1. Sat 06:00 ★Recommended) (2. Sun 02:00)   │││                                    │
│   [Load 100 more…]           ││ └──────────────────────────────────────────────┘││                                    │
│                              ││ [Queued prompts 2 · run in order (FIFO)…  Clear all]││                                 │
│                              ││ ═══════════════ grip ═══════════════            ││                                    │
│                              ││ [#1 file changes.csv ×] [#2 Tickets 1038 ×]     ││                                    │
│                              ││ ┌Answer…────────────────────────────────────────┐││                                    │
│                              ││ └───────────────────────────────────────────────┘││                                    │
│                              ││ Permissions[Allow all▾] Model[Claude Opus 5.5▾] Effort[high▾] Engine(⚡ACP) 🎤  Stop turn Esc Esc  Ctrl ⤳ [Queue ▶]│
│                              ││ (captions sit inline to the LEFT of each control, §2.8.5)                 ││                                    │
├────────────────────────────┴┴──────────────────────────────────────────────────┴┴────────────────────┤
│ 📁 demo                │ ● 2 running · 1 question · 1 permission · 1 failed  ⏳ waiting on 1 agent  ⚡ 1 source down  ◔ Context 41% │ 👤 your-id  Credits: 264k / 300k  ⌨  100% │ 24 px
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
  ╎left pane 300 (min 220)╎4px╎ centre minmax(0,1fr), keeps ≥480 ╎4px╎ right pane 480 (min 260)╎
```

Notes on the wireframe: the right pane **starts collapsed** at every launch (only the 22 px edge shows, §2.8.4); it is drawn open here to show its anatomy. The purple dashed boxes in the reference mock-ups are design call-outs, not UI.

### 2.3 Quick Access row (QAT, "title row")
* Height **30 px**. Background `--qat-bg` (Classic `#005a9e`, white text `--title-fg`). Part of the ribbon component; there is no separate app title bar.
* Left: 18×18 brand mark, then bold brand text **"Simple Harness"** (in Light the brand text uses the accent colour). The brand mark is a neutral **"SH" monogram tile**: rounded square (3 px radius), fill `--acc`, letters "SH" in `--on-accent`, 600 weight, about 9 px, centred; source drawn as SVG (or PNG at 64 px). Its colours are the accent tokens, so a rebuild may restyle it by changing tokens only. The monogram is a graphic: in text the product is "Simple Harness" (short form "Harness"), never "SH".
* Icon buttons (16 px icons, hover fill `--qat-hover`), each with tooltip incl. key:
  1. **New session** (`add`, Ctrl+N)
  2. **Go to…** (`search`, Ctrl+K)
  3. **Stop** (`stop`; disabled unless the active tab's turn runs; tooltip mentions Esc Esc; asks first when sub-agents run, §6.6)
  4. **Settings** (`settings`, Ctrl+,)
  5. flexible spacer
  6. **Exit** (`sign_out`; class danger: red fill `--danger-fill` with `--on-color` icon on hover)
* Not customisable.

### 2.4 Ribbon
**Tabs row** (`role=navigation` "Ribbon tabs", roving ←/→): **File** · **Home** · **Session** · **Automate** · **View** · **Help**.
* File is a menu button styled with accent text, weight 600 (Classic: accent fill + on-accent text; Light: plain text colour, weight 400). Tooltip "File: new, open, profiles, back up, Settings, account, exit (Alt+F)". **Alt+F** opens it (not in a terminal or when a modal is open); Esc closes. Alt+F is listed in the Keyboard shortcuts view (§3.25, §7.1).
* Active tab: weight 600 + 2 px accent underline. Classic: the tabs sit on the QAT blue (`--ribbon-tabs`) and the active tab takes the ribbon body background (a "lifted" tab).
* **Automate** is hidden in Simple.
* Collapsed ribbon (Ctrl+F1): only QAT + tabs row; clicking a tab re-expands.

**Body** `.rbody`: fixed **90 px**, horizontal scroll if needed. Groups separated by 1 px `--ribbon-line`, each with an **11 px dim caption** at the bottom.
* **Big button**: 64×62 px, 24 px icon above an 11.5 px label (max 2 lines). Compact density: 58×58.
* **Small button**: 16 px icon + 11.5 px label in a row; small buttons stack in columns of up to 3.
* **Toggled** (`.on`, `aria-pressed`): `--selection` fill (HC: yellow text/outline, no fill).
* Icon colours: Classic big = green `--rb-big-ico #2b7a0b`, small = blue `--rb-small-ico #0063b1`; Light = accent; Dark/HC = text colour.
* **Simplified (one-line) ribbon**: body 34 px, captions hidden, big buttons become 16 px icon + label in a row, theme swatches 70 px. Chosen in Settings ▸ Appearance ▸ Ribbon, and **forced automatically when the window is under 600 CSS px tall** (the saved choice returns when taller).

**Tab contents** (exact labels; tooltips come from the command registry and end with "(keys)"):

| Tab | Group caption | Controls (left to right) |
|---|---|---|
| Home | Refresh | big **Refresh** (`arrow_sync`, F5) |
| | New | big **New session** (`add`, Ctrl+N); small **Open folder…** (`window_new`) |
| | Find | big **Go to…** (`search`, Ctrl+K) |
| | Turn | big **Stop** (`stop`, disabled unless running; asks first when sub-agents run); small **Clear queue (n)** (`delete`, disabled at 0; Undo toast) |
| | Share | big **Send to…** (`arrow_forward`, sends the last reply to another tab); small **Chain to another session…** (`flow`, Power only) |
| | Open | big split button **Console** + ▾ (`window_console`; click = PowerShell tab in the project folder; ▾ tooltip "PowerShell or Copilot CLI", menu: **PowerShell** / **Copilot CLI (new)**); small **Explorer** (`folder_open`) |
| | Library | big **Skills** (`puzzle_piece`); big **Custom agents** (`bot`, Power or while open). Toggled on while that view is the active tab. |
| Session | Permissions (next turns) | one big toggle per configured policy: **Read only** (`eye`), **Scoped** (`shield`), **Allow all** (`checkmark`); plus a model `<select>` with a `bot` icon and an optgroup "More models" |
| | Session | big **Rename…**; small **Copy ID**, **Close tab**, **Reopen closed tab**; small **Pin** / **Unpin** |
| Automate (Power) | Automations | big **Automations** (`calendar_clock`) opens the Automations dialog |
| | Control | small **Pause all** (`pause`), **Resume all** (`play`) |
| View | Theme | gallery of 4 swatches (92 px wide, 34 px gradient bar `--sw-*`, 11 px label): **Classic**, **Light**, **Dark**, **High contrast**; selected = 2 px accent border |
| | Show | radios **All tabs** / **This tab** (disabled without a session) + **reset tab** link when the tab overrides; checkboxes **Tool calls**, **Skill loads**, **Sub-agents**, **Notifications**, **Session events**, **Compact tools** |
| | Panes | big **Left pane** (`panel_left`, on = expanded), big **Right pane** (`panel_right`); small **Reset layout** (`layout_column_three`) |
| | Zoom | mini `[−]` `[select 80 %…175 %]` `[+]` |
| | Speech | big toggle **Auto-read** (`speaker_2`) |
| | Layout | big **Simple** (`text_bullet_list_square`) and **Power** (`apps`), `aria-pressed` |
| Help | Help | big **Getting started** (`rocket`), **User guide** (`document`, F1), **Keyboard shortcuts** (`keyboard`, Ctrl+/), **Hints…** (`sparkle`), **What's new** (`gift`), **Doctor** (`shield`), **Report issue** (`ticket_diagonal`, only if the profile sets `reportIssueUrl`), **Updates** (reads **Update <ver>** and is toggled on when a newer version exists; hidden when `updateUrl` is empty) |
| | About | big **About** (`info`) + text block: **Simple Harness v<ver>** / backend name / dim app home path (`~\.simple-harness`) |

Toggle-state rules: Library buttons on while their view is the active tab; Keyboard shortcuts, Doctor and What's new on while open.

**File menu** (dropdown, not a backstage): top 56 px, left 6 px, **380 px** wide, `role=menu` "File", one column. Rows padded 6×14 px: icon + label, key as dim 11 px `<kbd>` at the right. Group headings 11 px uppercase dim, 0.5 px tracking. A transparent full-window catcher (z 50) closes it.
```
┌──────────────────────────────────────────────┐
│ +  New session                        Ctrl+N │
│ ⧉  Open project folder…                      │
│ RECENT PROJECT FOLDERS                        │
│ 📁 demo          C:\work\demo                 │ (up to 8, path dim)
│ 📁 Project001    C:\work\Project001           │
│ ──────────────────────────────────────────── │
│ 📂 Go to the project folder                   │
│ ⧉  Copy conversation as Markdown              │ (disabled without a session)
│ ⇩  Import profile…                            │
│ ⇧  Export profile…                            │
│ ↓  Backup state…                              │
│ ↑  Restore state…                             │
│ ──────────────────────────────────────────── │
│ ⚙  Settings…                          Ctrl+, │
│ 🔌 Add work type…                             │ (opens §3.29)
│ COPILOT CLI ACCOUNT: your-id                  │ ("not signed in" when signed out)
│ 👤 Sign in…  /  Sign in another account…      │
│ ⎋  Sign out…                                  │
│ 🔑 Connector secrets…                         │ (Settings ▸ Accounts, §3.9)
│ ⛨  Doctor…                                    │
│ ⓘ  About Simple Harness                       │
│ ──────────────────────────────────────────── │
│ ⎋  Exit                                       │
└──────────────────────────────────────────────┘
```

### 2.5 Setup banner (optional row)
32 px, `role=status`, shown when a core Doctor check fails and "Not now" was not chosen for this version. Content: ⚙ icon, a one-line problem summary, buttons **Finish setup** (runs `harness.exe --setup --step check`) and **Not now** (remembered per app version). A failing work-type health row does NOT raise the banner (it shows on the section header and in Doctor instead).

### 2.6 Panes, splitters, breakpoints
* `main.panes` grid columns: `{leftW}px {0|4}px minmax(0,1fr) {4|0}px {rightW}px`.
* **Splitters**: 4 px, `--line`, `--acc` on hover, `role=separator` `aria-orientation=vertical`, labels "Resize the left pane" / "Resize the right pane". During drag: `col-resize` cursor everywhere, no text selection, a transparent drag shield (z 90) over embedded web views. A hidden splitter keeps its track but is `visibility:hidden`.
* **Widths**: default **left 300, right 480** (Reset layout restores these and shows both panes). Minimum **left 220, right 260**; a splitter drag is capped at 60 % of the window width. Saved per window (`workspace.json`).
* **Responsive model** (CSS px, so zoom/scaling count):

| Window width | Left pane | Right pane |
|---|---|---|
| **≥ 1440** (wide) | in grid | in grid |
| **1100–1439** (medium) | in grid | overlay drawer |
| **< 1100** (narrow) | 40 px rail; opens as overlay drawer | overlay drawer |

  * Centre always keeps **≥ 480 px** (`CENTER_KEEP`). Left width is capped at min(saved, 40 % of window, window − 484) (never below 220). In wide mode the right pane also becomes a drawer when the room left (window − left − 488) is under its 260 px minimum.
  * **Drawers**: `position:absolute`, z 35, side shadow `8px 0 24px --shade-18` (right drawer `-8px`, plus a 1 px left border), width min(saved width, window − 48) (never below the pane minimum), scrim `--backdrop-palette` rgba(0,0,0,.18) at z 34. Click on scrim or **Esc** closes the drawer.
* **Left collapse to rail** (Ctrl+B / View ▸ Left pane): 40 px rail (§2.7.7).
* **Right collapse** (Ctrl+Alt+B / View ▸ Right pane): the collapsed edge (§2.8.4).
* **Maximize the conversation** (Ctrl+Shift+M, `⤢` at the tab strip's right end, icon `maximize`, which must resolve in the icon set; when maximized icon `square_multiple`): left → rail, right hidden; again restores both.
* **Layout hotkeys**: **Alt+1** = C (centre only) · **Alt+2** = LCR · **Alt+3** = LC · **Alt+4** = CR. Pressing the same Alt+n again **within 5 s** restores the previous layout. **Alt+`** cycles C→LCR→LC→CR, **Alt+Shift+`** backwards. Auto-repeat of a held key is ignored; numpad digits never count.
* **F6 / Shift+F6** cycles focus through `[data-pane]` regions in DOM order: left, centre, right, Attention Center (and status bar per the shortcut text). Hidden panes are skipped; each pane restores its last-focused element.
* **Zoom**: 80/90/100/110/125/150/175 %, default 100 %. Only content zooms: ribbon, status bar, tab strip, menus, toasts and setup banner are counter-zoomed (`zoom: var(--uz)`, `--uz = 1/zoom`) so chrome stays at 100 %. Dialogs zoom with content. Embedded web views are hidden briefly during a zoom change and re-laid out.

### 2.7 Left pane
Background `--bg2` (Light: `--panel`). Top to bottom:

#### 2.7.1 Needs attention (always visible, both modes)
```
┌ ⚑ Needs attention  3                     next Ctrl+J ┐
│ (? Question)   Patch window plan               2m   │
│ (⛨ Permission) Licence audit                  now   │
│ (✕ Failed)     Backup job                      5m   │
└──────────────────────────────────────────────────────┘
empty: header only, "⚑ Needs attention 0", dimmed (--bg2 fill, dim text, normal weight); no rows, no empty line, no Ctrl+J hint
```
* Chips are coloured outline chips: `? Question` accent, `⛨ Permission` warning, `✕ Failed` danger, `⏸ Stalled` warning, `✓ Finished` success. Title ellipsised; age right-aligned (`now`, `40s`, `2m`, `1h`, `1d`).
* Rows `role=button`; click/Enter focuses that tab. Order: reason (question > permission > failed > stalled > finished), then oldest first.

#### 2.7.2 Mode switch
`[💬 Sessions | ✉ Work]` segmented control (icons `chat` / `briefcase`, 14 px), `role=tablist` "Left pane mode", roving focus; tooltips "Sessions: Pinned, Live, Started here, History (remembered per window)" / "Work: Git repos, My items and your work types". At the right a mini collapse-to-rail button (`panel_left`, tooltip "Collapse to a rail (Ctrl+B)", aria-label "Collapse the left pane to a rail"). Mode remembered per window.

#### 2.7.3 Search box (one, shared)
* Placeholder Sessions: **"Filter sessions… (Enter: search conversations)"**; Work: **"Filter work items…"**. Clear × (shown only with text). Esc clears, caret stays. Query kept per mode.
* Sessions mode with text: every section keeps its header with count (0 allowed; Pinned shows a 0 header only while filtering). The last row reads **"⌕ Search conversations for '<q>'"** with an `Enter` kbd; Enter runs full-text search and shows results inline (compact).

#### 2.7.4 Sessions mode
* **Type chips** (include filters, 10 px radius): one chip per work type (its label, in definition order), then **Repo** · **My items** · **General**; a chip is shown only when that type has sessions (or the chip is on). A session's type is the work type of the item it was started from. They filter Started here and History only (tooltip ends "Live and Pinned are never filtered.").
* Sections (header icon): **Pinned** (`pin`) · **Live** (`person`) · **Started here** (`bot`; group id `hosted`) · **History** (`history`). Each session appears once: Pinned > Live > Started here > History.
* **Started here** header row adds filter chips **(◷ Classic) (⚡ ACP)** (Power only).
* History ends with **"Load 100 more…"** when more exist (first page 150).
* Empty Live: dim italic "no live sessions".

#### 2.7.5 Work mode
Sections in this order: **Git repos** (`branch`) · **My items** (`bookmark`) · then **one section per configured work type**, in the order of the work-type definitions (04 §2), each with the definition's `label` and Fluent `icon` (fallback icon by kind: `mail` for `email`, `chat` for `messages`, `list` for `list`). Opening one section collapses the previously open one (accordion). Full behaviour of work-type sections: 04 §7.

* **Simple** shows Git repos, My items (if it has items) and every work type whose definition sets `visibleInSimple: true`. **Power** shows all.
* A work type whose `health` last failed still shows, with the "⊘ Unavailable" header state (§2.7.6).
* **Empty state** (no work types configured, no repos, no My items): the Work pane body shows a centred dim block:
```
┌──────────────────────────────────────────────┐
│              🔌 (32 px, dim)                  │
│   No work types yet. Add one in Settings ▸    │
│   Connectors or import a profile.             │
│   [Add work type…]   [Import profile…]        │
└──────────────────────────────────────────────┘
```
  With repos or My items but no work types, the same line shows once, dim and without the icon, below the last section.

Per-section chips:
| Section | Chips (default) |
|---|---|
| Git repos | one chip per repo-root group with count (all on) |
| My items | ＋ **Add…**, ⚙ per-connector menu (**Rename…**, **Rows shown** 5/10/15/20/30/50, **Refresh**, **Open the source**, **Remove…**), **Show more** |
| work type, kind `email` | include chips **Triaged**, **CC'd**, **Read**, **Noise** (all off); day groups Today / Yesterday / Earlier; plus any `filters` chips from the definition (04 §7) |
| work type, kind `messages` | **All**, **Unread**, **Chats**, **Channels**, **Meetings** (chips for types that exist) (+ ⚙ "Choose the conversations to watch") |
| work type, kind `list` | chips from the definition's `filters` (one chip per distinct value of the named field, defaults as defined; 04 §7); none when the definition has no filters |

Every work-type section header's ⚙ menu: **Refresh**, **Rows shown** (5/10/15/20/30/50, `list` kinds only), **Open the source** (when the definition has a source URL), **Edit work type…** (opens §3.28 on this type), **Test connection** (runs `health`).

#### 2.7.6 Section header and rows
* **Header `.sh`**: 12 px chevron + icon + name + count (`.sh-c`) + right-aligned refresh-age button **`⟳ 8s`** (shows `…` while reading, "still reading…" when joined). Tooltip: error text or "Next refresh <time> (every X)"; sections with no timer (My items, Git repos without a timer, and any work type with `refreshMinutes: 0`): "Reads when you open it, and on ⟳, ⚙ Refresh or F5. No timer." No interval runs for such sections.
  * Right-click → interval menu: **Off, 10 s, 30 s, 1 min, 5 min, 15 min, 30 min, 60 min** (sub-minute only for session sections). For a work type the menu overrides its `refreshMinutes` for this window; **Off** = no timer.
  * Failed source: red-outlined **"⊘ Unavailable"** or **"⊘ Error"** + **Retry** link; body dims to 45 % grayscale. The tooltip carries the connector error title (§9.5). A missing secret shows **"⊘ Needs a secret"** + **Add secret…** link (opens §3.9 at that secret). A browser-auth web source that needs sign-in shows **"⊘ Sign-in needed"** + **Sign in…** link.
  * Active connector section: 4 % accent tint + 2 px inset accent bar.
  * Theme typography: Dark = 11 px uppercase, 0.4 px tracking, dim. Light/HC = 12 px normal case, text colour. Classic = gradient bar `--sh-bg` with light top line and bottom border, 12 px.
* **Session row** (height `--row`, padding `0 8px 0 18px`, 2 px left border slot), left to right:
  * 8 px status dot: grey idle; orange `--live` with glow `0 0 5px` for Live; green pulsing `workglow` while working; `?` ask dot when a question waits; activity icon for waiting/cancelled.
  * Title (ellipsis). Optional pills: `↖ parent` lineage pill; **In use elsewhere** / **Harness** live pill (8 px radius, currentColor border); `Terminal` cwd pill; queued count pill; **`n new`** pill on a session bound to a messaging conversation (§6.35); source tag (3 px radius, coloured; tooltip "Where this session came from"; on Live-terminal, History and Pinned rows not started here): `CLI`, `VS Code`, `Harness`, `SDK`; engine tag ⚡/◷ (Power); context **`⚡41%`** gauge text (Power; amber ≥60 %, red ≥85 %).
  * Right-aligned age. On hover: ▶ (open) and 📌 pin buttons; pinned rows keep the pin at full opacity. In "Started here" a hover × removes from list.
  * **Selected**: `color-mix(accent 22 %, bg)` fill (Dark 30 %), 3 px inset accent bar, weight 600 (Classic adds 1 px outline). HC: black, yellow text, yellow outline, no fill.
  * Pinned rows drag-reorder; drop target shows a 2 px accent top border.
  * Row right-click menu: **Rename…**, **Pin** / **Unpin**, **Open**, **Reopen with terminal** (Terminal Chat sessions).
* **Email row** (kind `email`, 3 lines): sender + time (`M/D h:mm`) right; subject (accent + 600 when unread); tags line (hidden in Compact): `CC`, triage label (e.g. `✓ Done`), 📎. Unread (the provider's `unread` flag, 04 §5) = 3 px left `--unread` bar + bold. Triaged rows 55 % opacity. The app never marks mail read.
* **Conversation row** (kind `messages`, 1 line): avatar (provider `photo` when available, else initials on hashed `--avatar-1..12`; channel = square tile; group = two stacked avatars), title, unread pill ("New since you last opened it here"), time (tabular numerals) or ⚠. "⚠ unreadable" + **Stop watching** after 3 failed reads.
* **List row** (kind `list`, and My items skill-list/web connectors): optional key in Consolas accent 11.5 px (the mapped `key` field), title (mapped `title`), optional status chip right (mapped `status`, neutral chip), age right. Mapping: 04 §2, §7.
* **Work row actions** (hover): **＋** attach to the active session as a chip; **▶** start a new session on it. Whole row click = open in the Artifacts tab ("Opened from Work ▸ <section>"). Rows are draggable into the composer. Row right-click adds **Triage ▸** (§6.34) and **Copy link** (`item:<typeId>/<itemId>`).

#### 2.7.7 Rail (collapsed left, 40 px)
```
┌──┐
│☰ │ expand
│⚑3│ needs-attention (red count badge --count-badge-bg)
│Sessions│ (tiny 11 px caption)
│📌│ │👤│ │🤖│ │🕘│
│Work│
│⑂│ │🔖│ │<icon of each work type, definition order>│
└──┘
```
The current mode's group gets selection fill + 3 px inset accent bar. Clicking an icon opens the pane (or drawer, when narrow) in that mode and section. A down source's icon tooltip ends ": unavailable". In Simple only the work types with `visibleInSimple` get a rail icon.

### 2.8 Centre

#### 2.8.1 Tab strip
* Background `--tabstrip`, 1 px inset bottom line, padding `4px 8px 0`, wheel scrolls horizontally, scrollbar hidden. Height ≈ 30 px.
* **Chrome-like tab**: width 128–230 px, padding `5px 6px 5px 11px`, 8 px top-corner radius, font `calc(--fs + 1px)` (Classic 13, Light 13.5, Dark 14). Inactive: no box, 1 px half-height divider on the right (hidden next to active/hovered). Hover: 50 % mix of bg and tabstrip. **Active**: content bg, `--fg`, weight 600, z 1, 2 px accent line on the top edge (`inset 0 2px 0`), 8 px concave feet at the bottom corners (radial-gradient pseudo-elements). HC: yellow inset ring.
* Tab content: activity icon (working spinner · waiting orbit + `⏳n` · cancelled red ⚠ · failed red ✕ · ❓ question pulse) · title (ellipsis) · context ring (CtxGauge ring, plus cache chip `⏱m:ss` / `❄cold` / `●` in Power) · pin (`TabPin`, hover or pinned) · close × (10 px). Badges: `term` black chip (terminal), `view`, `new`, `unread` dot, `ask` pulse; an "active" green chip marks a warm ACP session.
* Strip end: **`+`** (New session) · spacer · **`⌄`** All-tabs menu (340 px dropdown; label counts hidden tabs) · **`⤢`** maximize.
* Right-click tab: **Rename…**, **Close**, **Close others**, **Pin** / **Unpin**, **Reopen with terminal** (when applicable). Double-click title = rename.
* Drag: press becomes drag after **5 px**; dragged tab follows the pointer at z 2 with `0 2px 10px --shade-25`, grabbing cursor; others slide (`transform .15s ease`); auto-scroll within 36 px of either edge at ≤18 px/frame; Esc cancels; presses on the tab's own buttons never drag. Ctrl+Shift+PgUp/PgDn moves the active tab. Order saved per window.

#### 2.8.2 Session header (`.convhead`, not shown for drafts)
Padding `6px 12px`, bottom border, chips wrap when narrow.
```
┌──────────────────────────────────────────────────────────────────────────────────────────────┐
│ Release notes review  Waiting for your permission         LIVE · read-only  ⟳  [⑂ Sub-agents 2 running · 1 done ✉1 ▾] │
│ c0ffee12-… · C:\work\demo                [Scoped] [⚡15] [tab view] [3 new] [💬 Team chat] [■ Stop] [🔔 Notify when done: on] [▣ Console ▾] │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```
* Line 1: title 14 px 600 (Light 16 px) + **"Waiting for your permission"** status when a permission card is open. Line 2: dim small mono `<session id> · <cwd>`.
* Right side, in order (each only when relevant): **LIVE · read-only** badge (tooltip `pid …`); activity icon; **Sub-agents chip**; policy badge (**Allow all** amber / **Scoped** / **Read only**); **⚡N** premium requests ("premium requests used"); **tab view** button (filter icon; "This tab overrides the global Show settings (View tab). Click to reset."); **n new** chip + **<work-type icon> <conversation title>** button (sessions bound to a `messages` conversation, §6.35; the button reopens the transcript in the right pane); **<work-type icon> <work-type label>** item button (sessions started from any other work item; reopens the item); **■ Stop** (danger, only while running; "Stop the running turn"; asks first when sub-agents run, §6.6); bell toggle **"🔔 Notify when done: on"** / **"🔕 Notify when done"** (not for live sessions); **Console ▾** (header variant: main click = `copilot --resume` of this session in a terminal tab; menu **PowerShell here**, **Copilot CLI (new)**, **Copilot CLI: resume this session**, **Open in external window**); relay pills (Power, or exited/stalled in Simple); `?` help link. Engine pill **(⚡ ACP)** (green tint when warm) and cache chip are Power-only.

#### 2.8.3 Conversation (message list `.conv`)
* Padding `12px 16px 20px`; `content-visibility:auto` off-screen. Auto-stick to bottom within 80 px. First paint newest 50 items, then 50 per frame up to 300; above that "show N earlier items". Large sessions: dim line **"Large session: showing the most recent part only."** + **Load earlier** button.
* **User message**: `--user` fill, margin-left 10 %, radius 2×`--radius`, padding 8×12. Head "You · 13:02" (11.5 px 600 dim). Steer messages: "You (steer)" with a 3 px accent left border. 📎 "N artifacts" button when the turn produced artifacts.
* **Assistant message**: `--panel` fill, 1 px border, margin-right 4 %, head "Copilot · 13:02 · <model>" (sub-agent: "Sub-agent · <name>"). Dashed border while streaming. Hover reveals actions (opacity .3→1): **Copy**, **Read aloud** 🔊, **Send to…** (another session).
* **Markdown**: code blocks on `--code`, 6 px radius, hover toolbar (Copy, drag grip) top-right; inline code 3 px radius; tables 1 px borders, cells 3×7 px; blockquote 3 px left line; links classified (§6.17). Syntax colours from `--hl-*` only.
* **Steps** (`details.steps`, collapsed by default): bordered `--bg2` box, summary **"▸ Working · N steps · <preview>"** (finished: "N steps"), live one with ⟳ (click opens the Steps tab), errors: 3 px red left border + red "· N errors". Inside: tool calls (`.tool`: 2 px left line, red on fail, green while pending; ✓/✗/… + Consolas name; output `<pre>` max 320 px scroll), tool groups "N tool calls" (Compact tools), notes.
* **Notes**: `.note` dim 12 px; `.note.error` red text on 10 % red tint. Examples: "context compacted", "⚠ cancelled (the CLI ended the turn)", permission notes ("✓ Allowed once", "✕ Denied").
* **Typing indicator**: "Copilot is working…" green with pulsing dots.
* **Wait line** (amber): waiting on sub-agents with a countdown to the CLI cut-off (10 min), red bold when close. **Stall line**: "⚠ No activity for N min" after 5 min (suppressed during permission/tool/sub-agent).
* **Cancelled line**: cancelled note + red **Continue** button.
* **Shell blocks** (`!cmd`): terminal-like output, running state, **Stop** / **Remove**, "output cut at 64 KB".
* Footer: dim "turn N · M items".
* **Find bar** (Ctrl+F): top of conversation, input + "3 / 17" / "No matches", ↑↓ buttons, ×, label "loaded part only" when truncated.

#### 2.8.4 Cards and strips above the composer (top to bottom)
ErrorCard (failed turn) · AskCard(s) · PermissionCard · SteerStrip · QueueStrip · compact/switch banners. Specs in §3 and §5.

#### 2.8.5 Composer
* `.composer`: `--bg2`, top border, padding 8×12.
* **Resize grip** (`.cgrip`, `role=separator` horizontal) at the top: drag; double-click resets; min 3 lines, max 40 % of the centre pane.
* **New-session draft** adds rows above the textarea (§3.1).
* **Chips** (10 px radius, max 320 px): `#n` badge, kind in bold, label, ×. Referred to as #1, #2 in the prompt; renumber on removal.
* **Agent badge**: "🤖 <agent> ×" (tooltip "This session's next turns run as the custom agent <agent> (/agent changes it)").
* **Textarea**: 3 rows, `aria-label="Message to Copilot"`. Placeholders: **"Message Copilot…"** · **"First prompt for the new session…"** · **"Answer…"** (question pending; amber border + halo) · **"Answer the permission card first, or type to steer…"**. A leading `!` = PowerShell run (PowerShell badge, button **Run ▶**).
* **Control row** (never wraps): each select has a small caption **to its left** (inline `label`, 11 px dim; captions hide when the composer is under 640 px wide): **Permissions** (`Scoped (asks)` / `Allow all` (amber) / `Read only`; "Scoped (ACP engine)" disabled on Classic), **Model** ("Auto (default)" for new / "Unchanged" for existing + optgroup "More models"), **Effort** (Power or non-default: "Model default", none, minimal, low, medium, high, xhigh, max), **Context** (new only, Power: Long / Default), **Engine** (new only, Power: "Default engine" / "⚡ ACP" / "◷ Classic"; existing session = read-only chip), 🎤 dictation, then hints and the primary button.
* Right of row: **"Stop turn Esc Esc"** hint while running; **"Ctrl ⤳"** dim hint when steering is possible; **"Answering: <summary> (i of n)"** cycle button with multiple questions.
* **Primary button** (`--accent-strong` fill, white text; hover brightness .92, active .84): **Send ▶** · **Start ▶** / **Starting…** (disabled) · **Queue ▶** while running · **Steer ⤳** while Ctrl held and steering possible (Ctrl+click on Queue also steers) · **Answer ▶** when a question is pending. Disabled when empty.
* **Drop target**: 2 px dashed accent outline + floating accent label: "Drop to attach as a chip · hold Shift to insert as text (files: an @path)" or "Drop to insert as text (files: an @path at the caret)".
* **Read-only** (session in use elsewhere): the box is replaced by an orange `.ro` line "This session is in use elsewhere (a terminal, VS Code or another Simple Harness window)…" + link **Open another terminal on it**.
* **Red context line** (existing session at ≥85 %): "⚠ This session's context is nearly full. A prompt you send still goes through; consider [Compact] [Hand off]".
* **Compact-first banner**: "⏱ Cache expired, Nk context: compact first?" [**Compact and send**] [**Send as is**] [**Settings…**].
* **Model-switch banner**: "⚠ Switching to X rewrites ~Nk tokens (~N credits)." [**Switch**] [**Cancel**].
* **First-turn error banner** (draft): "The session didn't start: …" with dismiss ×.

#### 2.8.6 View tabs rendered in the centre
Start here / welcome (empty Home), Settings, Doctor, Keyboard shortcuts, Skills hub, Custom agents, Search conversations, and terminal tabs (xterm + Terminal Chat strip). View tabs are not restored after restart.

Empty Home when Start here is hidden:
```
                     Simple Harness
  Pick a session under Sessions on the left, or start a new one.
  Go to… (Ctrl+K) › Start here shows the first-run checklist again.
                      [＋ New session]
```

### 2.9 Right pane
* **Tab bar** (min 30 px, `role=tablist` "Right pane tabs", roving): **📄 Artifacts · ⇶ Steps · ? Help** (icons `document_multiple`, `steps`, `question_circle`), 12.5 px 600, 2 px accent underline when on; 7 px accent dot on Artifacts when unseen; collapse button `panel_right` at far right. Each tab keeps its own content.
* **Routing**: link / file / left-pane row / artifact chip → Artifacts. "Live steps" / steps summary → Steps. F1 / User guide / ErrorCard "What is this?" → Help. **User actions open a collapsed pane; a new turn never does** (it only sets the dot).
* **Artifacts tab**:
```
┌──────────────────────────────────────────────────────────────┐
│ turn 4 · Release notes review               ☐ Keep this open │ origin line 11-12 px dim
│ [📄 changes.csv][📄 notes.md][🗂 Tickets 1038][🌐 learn.micr…] │ chip strip (wrap, max 90 px tall)
│ 📄 C:\work\demo\out\changes.csv [↓ Download ▾][📌][↶][↗][Summary|Page] │ item header
├──────────────────────────────────────────────────────────────┤
│ body by kind (file / folder / item / email / transcript / url / …) │
└──────────────────────────────────────────────────────────────┘
empty: dim italic hint
```
  * Origin: "turn N · <session title>" or **"Opened from Work ▸ <section>"**. **Keep this open** stops new turns replacing the view.
  * Chip (`.arttab`, 11.5 px, max 220 px, kind icon); active = accent border + selection fill; right-click = choices.
  * Header mini buttons: **↓ Download ▾**, **📌 Pin under My items**, **↶** attach to / reply in the session, **↗ Open externally**,   Back/Forward/Reload for web, **Summary / Page** toggle (work-type items that have both a `get` detail and an item URL).
    * Bodies: file (text/code/Markdown/CSV table with "7 rows · 4 columns" footer/image/PDF/video/audio/sandboxed HTML; preview cut at 2 MB), folder (Folder manager), **item** (a `list` work-type item: Summary = key/value table of the mapped fields from `get`, or the row when there is no `get`; Page = the item URL in an embedded web view; with the definition's `lockPaneToItemUrl` a lock bar **"Locked to <item key or title>"** keeps navigation on that URL, and `hideSiteChromeCss` is injected; 04 §7), **email** (email viewer, §3.20), **transcript** (conversation transcript, §3.20), url (embedded web view on white `--frame-bg`), repo (status, recent commits, remotes, "▶ Start session in this repo"), row (key/value table), text.
* **Steps tab** (LiveSteps): running prompt, elapsed, intent, reasoning ("thought", ACP), sub-agents, each tool's args/output; last 10 shown + "Show all N steps"; ends with "Turn finished".
* **Help tab**: header toggles `[User guide] [Features]`; search box; numbered **Contents** (1 · Getting started … 5 · Troubleshooting and FAQ); rendered guide with images.
* **Collapsed edge** (`.rightpeek`): fixed to the window's right edge, vertically centred, **22 px** wide, panel background, 6 px radius on the left corners, shadow `0 3px 10px --shade-18`, `role=toolbar` "Right pane (collapsed)", three 16 px tab icons; Artifacts shows a 6 px accent dot when updated. Click opens the pane on that tab. Tooltips mention F1 and Ctrl+Alt+B.

### 2.10 Status bar
* **24 px** (`--sb-h`), **12.5 px** text (`--sb-fs`), top border, `--status-bg` / `--status-fg`, `<footer aria-label="Status bar">`.
* Grid `minmax(0,1fr) auto minmax(0,1fr)` so the centre zone stays centred. Items are borderless 20 px buttons with hover fill. **Zero counts never show.**

| Zone | Items |
|---|---|
| Left | **📁 <folder name>** (accent, 600; click = reveal in Explorer) · **■ Stop reading** (amber pill, only while reading aloud) |
| Centre | **Attention entry** (bordered 3 px-radius box): "● 2 running · **1 question** · **1 permission** · 1 failed" (the green ● dot shows only while turns run; question/permission parts bold; "Nothing running" / "N items"); toggles the Attention Center (`aria-expanded`); tooltip "Attention Center: everything running or waiting (Ctrl+J)\nTurns running: N of at most M at once". · **⏳ waiting on N agent(s)** (amber, Power; click opens the first waiting session) · **⚡ N source(s) down** (red, icon `plug_disconnected`; tooltip lists each source's error + "(click: details and Retry)"; click = a 12 s warning toast listing each source's error) · **◔ Context 41%** (Power, icon `gauge`; amber ≥60 %, red bold ≥85 %; click = info toast describing the window) |
| Right | **👤 <login>** account badge (signed out: bold red **"⚠ Signed out"**; click = 240 px popover above the bar: Signed in as / Sign in… or Sign in another account… / Sign out… / Refresh / Accounts…) · **Credits: 264k / 300k** (only while signed in; tabular; "Credits: unlimited"; "Credits: ?" on error; bold `--credits-low` under 10 % left; click refreshes and opens Settings ▸ Accounts) · **⌨** ("Keyboard shortcuts (Ctrl+/)") · **100%** zoom (tooltip "Zoom (click: reset to 100%) (Ctrl+= / Ctrl+- / Ctrl+0)"; click resets) |

### 2.11 Simple vs Power visibility matrix
New installs start **Simple**; upgrades stay **Power**. Switch any time (View ▸ Layout, Settings ▸ General ▸ Layout, setup wizard Layout step, palette "Simple layout"/"Power layout"); no restart. A feature hidden in Simple still shows when it is "in use", and everything stays reachable via Ctrl+K.

| Feature | Power | Simple | Shown in Simple when |
|---|---|---|---|
| Automate ribbon tab | ✓ | hidden | (running automation still appears in Attention Center) |
| Home ▸ Chain to another session… | ✓ | hidden | never |
| Home ▸ Library ▸ Custom agents | ✓ | hidden | that view is the open tab |
| Work ▸ <work type> section (any kind) | ✓ | hidden | its definition sets `visibleInSimple: true` |
| Work ▸ My items | ✓ | hidden | it has items |
| Work ▸ Git repos | ✓ | ✓ | always |
| Settings ▸ Connectors editor: advanced fields (field mapping JSON, rows path, headers, budget) | ✓ | collapsed `<details>` | opened, searched for or edited |
| Composer Effort | ✓ | hidden | value ≠ default |
| Composer Context, Engine (new session) | ✓ | hidden | value ≠ default |
| Relay pills (header) | ✓ | hidden | relay exited or stalled |
| Sub-agent chip details | ✓ | "N helpers" (+ "· K failed"), non-interactive | never |
| Prompt-cache chip | ✓ | hidden | never |
| Settings: context-window table, rule text | ✓ | hidden | searched for, jumped to or edited |
| Triage box in the right pane (email and list items) | ✓ | ✓ | always (it is the main triage control) |
| Triage include-chips in the section (Triaged, Noise) | ✓ | hidden | never |
| Classic/ACP filter chips, engine tags, context % on rows | ✓ | hidden | never |
| Status bar: waiting on agents, Context % | ✓ | hidden | never ("sources down" always shows) |
| Attention Center "Automations" filter | ✓ | hidden | an automation row exists or it is selected |
| Attention Center "Work" filter and NEW WORK ITEMS rows | ✓ | ✓ | a work type has unseen new items (04 §7.7) |

### 2.12 Persistence cues
* Per window (`workspace.json`): tab order, active tab, left mode, pane widths, terminals, drafts with typed text.
* Global (`global.json`): theme, zoom, density, animations, UI mode, pins, notifications, hints.
* Pin a session: tab 📌, Session ▸ Pin, row hover pin, palette. Pinned sessions are listed first, never filtered by type chips, drag-reorderable.

---

## 3. Key dialogs and views (wireframes)

Common shells:
* **Modal** (`Modal`): 760 px wide (`.narrow` 560), max 94 vw × 84 vh, 8 px radius, padding 12×16, `--bg`, backdrop `--backdrop-dialog` rgba(0,0,0,.35), z 70. **Movable by its title bar** (at least 40 px of the bar stays on screen; position never remembered; controls in the bar never start a drag). `role=dialog aria-modal`, focus trap, Esc closes, focus restored on close. Footer buttons right-aligned: secondary then primary.
* **Toasts** (§5.25), **hint card** (§3.17), **link offer** (§3.24).

```
┌ Title (drag handle) ──────────────────────────────── × ┐
│ body …                                                   │
│                                      [Cancel] [Primary]  │
└──────────────────────────────────────────────────────────┘
```

### 3.1 New-session form (a draft tab in the centre)
Opened by Ctrl+N, `+` on the tab strip, QAT/ribbon New session, the welcome button, or ▶ on a work item (pre-filled). The tab title is the suggested name.
```
┌ [tab: demo · 12/06 15:08 ×] ────────────────────────────────────────────────────────────────────┐
│ (empty conversation area)                                                                       │
├─────────────────────────────────────────────────────────────────────────────────────────────────┤
│ ⚠ The session didn't start: <last 3 stderr lines>                                         [×]   │ only after a failed first turn
│ Folder [C:\work\demo                              ▾] [📂 Browse] [★ Favorites… ▾] [☆] [⚙] [⌂]    │
│        ┌ Recent folders ─────────────┐  (listbox, up to 5, ↑↓ Enter Esc)                         │
│        │ C:\work\demo                 │                                                          │
│        │ C:\work\Project001           │                                                          │
│        └──────────────────────────────┘                                                          │
│ Name   [demo · 12/06 15:08            ] (italic dim while auto-suggested)                       │
│ Instructions · Global + Tickets · standing 3 lines · startup (auto-send)  ☐ Skip standing  ☐ Skip startup  Edit… │
│ [#1 Tickets 1038 ×]                                                                             │
│ ┌ First prompt for the new session… ────────────────────────────────────────────────────────┐   │
│ └────────────────────────────────────────────────────────────────────────────────────────────┘   │
│ Permissions [Allow all ▾] Model [Auto (default)▾] Effort [Model default▾] Context [Long ▾] Engine [Default engine ▾] 🎤 [Start ▶] │ (captions inline, left of each select)
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
```
* ☆ = add the current folder to favourites; ⚙ = manage favourites (Settings ▸ General); ⌂ = make this folder the default for new sessions (toast "New Blank sessions will start in …").
* Name suggestion: first non-generic chip label (≤60 chars) else `<folder leaf> · MM/DD HH:MM`; typing a name stops auto-suggest; clearing it resumes.
* Item sessions are named `"<key> <title>"` (≤60; `<title>` alone when the work type maps no key), email items `✉ <subject>`, conversations `💬 <title>`, hand-off `<title> (cont.)`, Terminal Chat `Terminal · <folder>`, automation runs `<automation> · MM/DD HH:MM`. The Instructions line names the category: Global + the work type's label (or Git repo / My items / Blank session).

### 3.2 Command palette ("Go to…", Ctrl+K)
640 px wide (max 90 vw), top 8 vh, 8 px radius, shadow `0 10px 40px --shade-40`, backdrop rgba(0,0,0,.18).
```
┌────────────────────────────────────────────────────────────┐
│ ⌕ perm                                               [Esc] │ input 15 px, padding 10×12, borderless (head row padding 8×10)
│ [> commands] [# settings] [@ sessions] [? transcripts]     │
│                                     4 groups · 9 results   │
│ COMMANDS                                                   │ 11 px uppercase dim headings
│ > Change **perm**issions for this session…   Ctrl+Shift+P  │ selected row = --sel
│ SETTINGS                                                   │
│ # Sessions & models › Default **perm**issions   Allow all  │
│ SESSIONS                                                   │
│ @ Licence audit (⛨ Waiting for permission)            now  │
│ TRANSCRIPTS                                                │
│ ? Backup job · "…the **perm**ission…"                   2d │
│ ? Search conversations: perm                               │
├────────────────────────────────────────────────────────────┤
│ ↑↓ move · Enter run / open · Ctrl+Enter open in a new tab   Signed in as your-id │
└────────────────────────────────────────────────────────────┘
```
* Prefixes `>` Commands · `#` Settings · `@` Sessions · `?` Transcripts (clickable buttons insert them).
* Matching: every query word must occur in label + keywords; the first matched word is **bold underlined**. Right column: shortcut kbd, current value, or age.
* Limits: Sessions 12 (60 with `@`); Transcripts from 3 characters, 4 hits (20 with `?`) + a "Search conversations:" row; Settings only once typing or with `#`.
* `role=listbox`/`option` (the input is a `role=combobox` with `aria-activedescendant`; placeholder and label "Search commands, settings, sessions and transcripts"; not movable); ↑↓ move, Enter runs, Ctrl+Enter opens a session/transcript in a new tab (else same as Enter), Esc closes. Disabled or invisible commands are not listed. No match: dim "Nothing matches “<q>”." Footer when signed out: "Not signed in · Sign in…".

### 3.3 Attention Center (Ctrl+J, status-bar entry)
Right drawer `width: min(520px, 100%)`, left border, shadow `-8px 0 24px`, `role=dialog`, focus-trapped, `data-pane="attention"`.
```
┌──────────────────────────────────────────────────────┐
│ Attention Center  10 items             [Ctrl+J]  ×   │
│ (All 10) (Needs you 4) (Running 3) (Automations 2) (Work 1) │ pills 12 px radius; on = 1.5 px accent border
│ NEEDS YOU                                            │
│ (? Question)   Patch window plan        2m [Answer]  │ first Needs-you button = primary
│                Which maintenance window…             │
│ (⛨ Permission) Licence audit           now [Review]  │
│                git push origin main (mono)           │
│ (✕ Failed)     Backup job               5m [Retry]   │
│                Network problem: Simple Harness could not… │
│ (✓ Finished)   Server build             1m [Open]    │
│ RUNNING                                              │
│ (◐ Turn)       Release notes review    40s [Stop]    │
│                Waiting on 2 sub-agents               │
│ (→ Relay)      nightly-export · running 2h13m [Open relay] │
│ AUTOMATIONS                                          │
│ (↻ Every 60 min) Changes re-check Next 14:00 [Run now]│
│ NEW WORK ITEMS                                       │
│ (● New)        ✉ Team mail              3m [Open]    │
│                3 new items                           │
├──────────────────────────────────────────────────────┤
│ Ctrl+J next · Ctrl+Shift+J previous · Enter action · Esc close │
└──────────────────────────────────────────────────────┘
empty: "Nothing is running or waiting for you."
```
Chips: `? Question` · `⛨ Permission` · `✕ Failed` · `⏸ Stalled` · `✓ Finished` · `⛨ Denied` (danger) · `◐ Turn` · `≡ Queued` ("· N queued") · `⑂ Sub-agents` · `→ Relay` · `↻ <recurrence label>` · `● New` (accent). Actions in §6.4.
* **Work** pill and **NEW WORK ITEMS** section (04 §7.7): shown only while some work type has unseen new items; one row per type: `● New` chip, the type's icon and label, detail "N new items" (one item: its title), age of the newest arrival, **Open** (Work mode on that section, the newest item in the right pane; the row goes away). Rows exist for types whose **Notify me** is not Off, whether or not Windows notifications are on. They count in "N items" and **All**, but never appear in the left pane's Needs attention list and Ctrl+J skips them.

### 3.4 Automations dialog (Automate ▸ Automations)
```
┌ Automations ─────────────────────────────────────────────────────────── × ┐
│ (intro: automations run only while Simple Harness is open)                │
│ ── Repeats ─────────────────────────────────────────────────────────────── │
│ ☑ (↻ Every 60 min) Changes re-check  to Release notes review               │
│      Next 14:00 · last run 13:00 · 4 runs · until /DONE/                   │
│      run 4 at 13:00                              [▶][✎][⧉][🕘][×]          │
│   └ History (last 20 runs)                                                │
│      13:00  ✓ finished  (Run now)  · Release notes review         [Open]   │
│      12:00  failed: exit code 1                                   [Open]   │ bad = danger colour
│      (empty: "No runs yet")                                               │
│ (none: "no automations")                                                   │
│ ── New automation ──── (editing: "Editing: <name> (its history is kept)") ─ │
│ Name    [optional, e.g. Changes re-check                  ]                │
│ Prompt  [                                                 ] (2 rows)       │
│ Repeat  [Every N minutes ▾] [30] min                                       │
│         options: Every N minutes · Every N hours · Daily at · Weekdays (Mon-Fri) at · Cron expression │
│         (time input for Daily/Weekdays, default 09:00; cron default "0 9 * * 1-5") │
│ Every 30 min. Next runs: 15:38, 16:08, 16:38        (aria-live; red error text instead when invalid) │
│ ┌ Send to ────────────────────────────────────────────────────────────┐    │
│ │ (•) an existing session [Release notes review ▾]                    │    │
│ │ ( ) a new session in    [C:\work\demo          ][Browse…]           │    │
│ └─────────────────────────────────────────────────────────────────────┘    │
│ Max runs [0] 0 = no limit    Stop when reply matches [regex, e.g. DONE]    │
│                                         [Add] [Add and run now]            │ edit: [Save] [Cancel]
│ ── Chains ──────────────────────────────────────────────────────────────── │
│ When [session A ▾] finishes a turn, prompt [session B ▾]   ☐ once          │
│ Template [Session "{{from}}" just replied:↵↵{{reply}}↵↵Continue from there.] │
│                                                        [Add chain]         │
│ ┌ Discard this automation? (role=alertdialog) ─────────────────────────┐   │
│ │ What you typed in the form has not been added or saved.              │   │
│ │                                     [Discard] [Keep editing]         │   │
│ └──────────────────────────────────────────────────────────────────────┘   │
└────────────────────────────────────────────────────────────────────────────┘
```
Row: enable checkbox · chip `<icon> <label>` (class bad when failed, off when off/paused) · bold name · "to <target>" · status line (§9.4) · note line · buttons Run now (play), Edit, Duplicate (form copy "<name> (copy)", nothing added until Add), History, red × remove (Undo toast, no confirm). Row icon: ✕ if the last run was bad, else ↻ when enabled, else ⏸. Chain-template tooltip: `{{reply}}` = A's last reply, `{{from}}` = A's name. Only sessions open as tabs are listed.

### 3.5 Send to (Home ▸ Send to…, reply hover action)
```
┌ Send to ─────────────────────────────────────────── × ┐
│ ( ) Licence audit                                      │ targets = other open non-view tabs
│ ( ) Patch window plan                                  │
│ ☑ add a "From session …" header                        │
│        [＋ Into a new session] [Edit first] [Send now] │ Send now only for non-draft, non-live targets
└────────────────────────────────────────────────────────┘
empty: "Open another session tab first."
```
Body: `From session "<active title>":\n\n<text>`. Edit first opens the target and inserts the text into its box. Toast "Sent to <title>".

### 3.6 Settings (centre tab, Office-Options style)
```
┌ Settings   [⌕ Search settings (for example: permissions, zoom, connectors) ×] ┐
├────────────────┬─────────────────────────────────────────────────────────────┤
│ General        │ 🛡 Sessions & models                                    ?   │ h2 16 px + icon + HelpLink
│ Appearance     │ <one-line page description>                                  │
│▌Sessions & mod.│ ┌ Defaults for new sessions ────────────────────────────┐ │ fieldset legends 600
│ Agents & autom.│ │ Permissions  (•) Allow all  Recommended                │ │ rows: 130 px label + control
│ Connectors     │ │              ( ) Scoped                                │ │
│ Skills         │ │              ( ) Read only                             │ │
│ Instructions   │ │ Model   [Auto ▾]  Effort [Model default ▾] Context [Long▾]│ │
│ Project folder │ └───────────────────────────────────────────────────────┘ │
│ Accounts       │ ▸ Engine and the rule text sent to the model                │ <details>
│ Advanced       │ ▸ Context window and compaction                             │
│ (190 px, --bg2)│ ┃ applies on next launch  [Restart now]                     │ .sp-restart bar
└────────────────┴─────────────────────────────────────────────────────────────┘
```
* Page list `.snav` 190 px on `--bg2`; page area max 860 px; a container query under 680 px stacks label above control. Pages in order: **General, Appearance, Sessions & models, Agents & automation, Connectors, Skills, Instructions, Project folder, Accounts, Advanced**.
* Every field saves on change. Hints 11.5 px dim. `config.json` fields show the badge "applies on next launch" and a **Restart now** bar.
* **Search**: results show every page's matching groups (one results section per page, with its header); Skills, Instructions, Connectors and Accounts appear as link rows; work types match by label and id. Fields hidden in Simple show while searched.
* Page contents: §6.24. Connectors page: §3.28.

### 3.7 Skills hub (Home ▸ Library ▸ Skills; centre view)
```
┌ Skills   C:\Users\me\.copilot\skills  [📂]   12 of 14   [⌕ filter ×] [⟳ Reload] ┐
│ [Installed] [Install] [Backups]                           (role=tablist)         │
│ ┌──────────────────────────────────┐ ┌──────────────────────────────┐           │
│ │ report-builder  [model] [impl]   │ │ notes-helper                 │  cards     │
│ │ v3.2.0 · healthy                 │ │ v1.0.0 · failing             │  draggable │
│ │ Modified 12/01 · <description>   │ │ Modified 11/20 · <description>│           │
│ │ [Use in session][SKILL.md][Folder][↗][▣] │ [Use in session][SKILL.md]… │           │
│ └──────────────────────────────────┘ └──────────────────────────────┘           │
│ Install tab:                                                                    │
│  [Install from folder / zip…]                                                   │
│  (drop zone: "Drop a skill folder or .zip here")                                │
│ Backups tab: backups by time · [Show] · [Restore] ("restoring backs that copy up first") │
└──────────────────────────────────────────────────────────────────────────────────┘
```
* Card tags: model pin, `impl`, "no frontmatter" (warning: "the CLI will not register it"). Health: healthy / failing / warning / info / 'not checked'. Card ⋯ menu: **Uninstall…**, **Open terminal here** (skill terminal), **Copy name**.
* Install from folder/zip: review table (name, description, version, files and size, scripts, requirements.txt, status: new / "installed (v): Replace backs it up first" / "refused: <error>"); warning "Scripts run with your rights when an agent uses the skill. Install only skills you trust."; primary label "Install" / "Install N" / "Replace" / "Replace N" / "Install A + Replace B".
* Uninstall: app confirm modal (§3.27) "Uninstall <name>?" with, when one or more work types use the skill in their `cli` source, the extra line "These work types stop working: <labels>."; moves the skill to a backup.
* The Custom agents view uses the same card layout (no hub tabs). There is no bundled skill set: a fresh install shows an empty Installed tab with "No skills yet. Install one from a folder or zip, or let an agent write one."

### 3.8 Doctor (Help ▸ Doctor; centre view)
Illustrative layout; group names, check ids and Fix kinds are exact, row wording comes from the backend checks.
```
┌ Doctor                                   ✓ core OK         [Re-check] ┐
│ RUNTIME                                                                 │
│ ✓ WebView2 runtime   core   148.0.…                                     │
│ ✓ Copilot CLI        core   1.0.82 (needs 1.0.80 or later)              │
│ ✓ Copilot sign-in    core   your-id                        [Accounts]   │
│ ✓ ACP handshake             ok · 1.2 s                     [Re-check]   │
│ ○ git                       not found (optional)           [How to]     │
│ ○ Python 3.11+              not needed                                  │ (checked only when a work type or skill needs it)
│ ✓ Instruction files         no duplicates                               │
│ WORK TYPES                                                              │
│ ✓ Inbox      (email · cli)      ok · 0.8 s                  [Test]      │
│ ! Tickets    (list · web)       Sign-in needed              [Sign in…]  │
│ ✕ Team chat  (messages · cli)   secret "token" missing      [Add secret…]│
│ (none: "No work types configured." [Add work type…])                     │
│ Updates row (latest / newer / error / "Updates are off": no update URL) │
│ ☑ Open the Doctor at launch when a core check fails                     │
└─────────────────────────────────────────────────────────────────────────┘
```
* **ACP handshake** row: starts `copilot --acp`, sends `initialize`, shows ok + time, or the error ("No reply in 15 s", "The CLI rejected the handshake: <msg>"). Fix: **Re-check**; on failure also **Use Classic engine** (sets the default engine).
* **One row per work type** (definition order): label, `(kind · source)`, the result of its `health` verb (04 §5) or, when the definition has no `health`, of a `list` call with a 1-row limit, plus the time taken. States map to the connector errors of §9.5. Fix kinds per row: **Test** (re-run), **Add secret…** (Accounts at that secret), **Sign in…** (browser-auth web source: opens the item pane sign-in), **Edit work type…** (§3.28).
* Fix kinds overall: link (including the Python download page when a work type or skill needs Python; the app never installs Python or packages, 03 §9.6), Accounts, action, skill (opens the Skills hub), work type (above). Loading "check…". Fix buttons disabled while one runs. Work-type checks never mark the Doctor "core failing".

### 3.9 Accounts (Settings ▸ Accounts, File ▸ Connector secrets…, and setup-wizard Sign in step)
```
┌ Copilot CLI ───────────────────────────────────────────────────────── ✓ ┐
│ Signed in as your-id                                     [Sign out…]     │
│ [Sign in with browser] [Use a device code] → large code ABCD-1234 [Copy] [Open link] [Cancel] │
│ Credits: 264k / 300k this month                          [Refresh]       │
└──────────────────────────────────────────────────────────────────────────┘
┌ Connector secrets ──────────────────────────────────────────────────────┐
│ Secrets your work types need. Stored in Windows Credential Manager;     │
│ only a fingerprint is ever shown.                                       │
│ Work type   Secret    Status                                  Actions   │
│ Inbox       token     ✓ len=40 sha256:3f2a9c1e   tested 12/06 [Replace…][Remove][Test] │
│ Tickets     apiKey    ○ missing                              [Paste…]  [Test] │
│ Team chat   token     ! rejected at the last test  len=36 sha256:91b0d2aa [Replace…][Remove][Test] │
│ (none: "No work type declares a secret.")                               │
│   Paste/Replace opens inline: [masked input •••••] [Save] [Cancel]       │
└──────────────────────────────────────────────────────────────────────────┘
```
* Copilot CLI card: all sign-in behaviour as before (browser, device code with large code + Copy + Open link + Cancel; Sign out opens a console where the user types `/logout` then `/exit`).
* **Connector secrets list**: one row per secret declared in any work type's `secrets[]` (04 §2), grouped by work type in definition order. Stored under the credential target `SimpleHarness:<typeId>:<name>` (04 §8). Status icons: ✓ ok (stored and the last Test passed) · ! warn (rejected at the last test) · ○ missing · i stored, not tested.
* Shown only as fingerprint **`len=N sha256:xxxxxxxx`** (first 8 hex chars). The value is never displayed, logged, copied or returned to the UI after Save; the masked field is cleared before saving.
* **Paste…** (missing) / **Replace…** (stored): inline masked input + **Save** + **Cancel**; Save stores, then runs Test automatically. **Remove**: app confirm modal "Remove the secret <label> of <work type>?" [Cancel] [Remove] (no Undo: a removed value is not kept anywhere). **Test**: runs the work type's `health` verb (04 §5) with the secret injected; result inline ("✓ OK · 0.8 s" or the connector error title).
* A secret no longer declared by any work type shows in a dim **Unused secrets** sub-list with **Remove** only.
* Wizard mode: only the Copilot CLI card plus a [Skip for now] button (secrets are added in the Connectors step).

### 3.10 Setup wizard (separate window 980×700, `harness.exe --setup`)
Steps: **Welcome → Location → Check → Install → Connectors → Sign in → Finish** (step list at the left, current highlighted, done ✓). Footer: [Cancel] (only while install is idle and not on Finish; exit code 2) · [Back] (Alt+B; disabled once install starts, except Finish → Sign in and Sign in → Connectors) · [Next] (disabled while a blocker exists) / [Install] / [Finish] (Enter on Finish unless focus is in a field/button/link).
```
┌ Simple Harness setup ───────────────────────────────────────────────────┐
│ ✓ Welcome   │ Location                                                   │
│ ▶ Location  │ Folder [C:\Users\me\AppData\Local\Programs\SimpleHarness] [Browse…] │
│   Check     │ OK: you can install here.                                  │
│   Install   │ ☑ Start-menu shortcut                                      │
│   Connectors│ ☑ Add to PATH (run harness from a terminal)                │
│   Sign in   │ ☐ Desktop shortcut                                         │
│   Finish    │                         [Cancel] [Back] [Next]             │
└─────────────┴────────────────────────────────────────────────────────────┘
```
Connectors step:
```
┌ Simple Harness setup ───────────────────────────────────────────────────┐
│ ✓ Welcome   │ Connectors (optional)                                      │
│ ✓ Location  │ Work types bring your email, messages and lists into the   │
│ ✓ Check     │ Work pane. You can add them now or later in Settings ▸     │
│ ✓ Install   │ Connectors.                                                │
│ ▶ Connectors│ [Import a profile…]   [Add work type…]                     │
│   Sign in   │ Configured: Inbox (email) · Tickets (list)                 │
│   Finish    │   (none: "No work types yet.")                             │
│             │                         [Back] [Skip] [Next]               │
└─────────────┴────────────────────────────────────────────────────────────┘
```
| Step | Content |
|---|---|
| 1 Welcome | version; "Upgrade from X detected in <folder>" (X = "an earlier version" when unknown; + "(it is running)") or "No earlier Simple Harness was found: this is a fresh install."; "Nothing is written until you press **Install** on step 4. You can cancel until then." |
| 2 Location | folder box (300 ms debounce), Browse…, three checkboxes in this order: **Start-menu shortcut** (on), **Add to PATH (run `harness` from a terminal)** (on), **Desktop shortcut** (off); status line "Checking the folder…" / refusal text / "Simple Harness x is installed here: it will be upgraded." / "OK: you can install here."; refusal example "You can't install to X without administrator rights. Choose a folder in your profile…" (blocks Next) |
| 3 Check | table of 4 rows (Copilot CLI 1.0.80 or later, WebView2 runtime, git, Python 3.11+) with states **OK / Missing / Optional / Too old**; a missing or too-old Copilot CLI blocks Next with "Install GitHub Copilot CLI 1.0.80 or later and put it on PATH, then Check again." and a **How to** link; [Check again]; status "Checking…" |
| 4 Install | summary table; if Simple Harness is running: radios "Close Simple Harness and continue" (default) / "Install anyway, use it after restart"; phases "Copy Simple Harness", "Shortcuts", "PATH", "Apps & features"; Show log; failure = ErrorCard [Retry] or [Close Simple Harness and retry], [Back], [Copy details] + rollback note; success "Simple Harness x is installed in …" (+ "Restart Simple Harness to use it") |
| 5 Connectors | intro text above; **Import a profile…** (the §3.12 diff dialog, inside the wizard; imported command or web types arrive **Needs review** and are approved with **Review…**); **Add work type…** (the §3.29 dialog, inside the wizard; secrets are entered in its Secrets step); list of configured work types with any declared secret still missing and a **Paste…** button; [Skip] = Next with nothing added |
| 6 Sign in | Accounts component in wizard mode (Copilot CLI card only); [Skip for now] |
| 7 Finish | heading "Simple Harness is ready" / "Setup finished"; "The Doctor is green for the core requirements" or "Some core requirements are still missing…" + missing parts with Fix buttons; warn checks listed (including failing work types); **Default permissions** radios Allow all (chip "Recommended: most skills need it"), Scoped, Read only; **Layout** radios Simple / Power (new install preselects Simple); ☑ Launch Simple Harness (only after a successful install); links User guide, Release notes |

### 3.11 Update dialog (Help ▸ Updates / "Update <ver>")
Shown only when `updateUrl` is set (a GitHub-releases-compatible feed); empty `updateUrl` = updates off, Help ▸ Updates hidden, Doctor row "Updates are off".
```
┌ ⇩ Update Simple Harness (h3, `arrow_down` icon; no backdrop) ─ × ┐
│ Simple Harness 1.0.0 → 1.0.1 (pre-release)            │
│ [████████████░░░░] verify · 84 %                       │ download 80 · verify 84 · unzip 88 · install 94 · done 100
│                         [Release page] [Update now]   │
└────────────────────────────────────────────────────────┘
```
States: "Checking…" · ErrorCard (Check again, Release page, Copy details) · up to date ("Simple Harness <current> is up to date.") · Manual (the reason + [Release page]) · Apply ([Update now]) · Busy (progress bar + phase text; Close blocked) · Done ([Restart now] [Later]; "Later" toasts that the new version starts on the next open). A small table shows the current version and "Latest <ver> (pre-release) <source>"; a [Check again] mini button ("Checking…" while busy). Pre-releases count; the dialog appends "(pre-release)". A release without a SHA-256 checksum is refused: "This release has no SHA-256 checksum, so it can't be verified." (Manual state).

### 3.12 Import profile (File ▸ Import profile…)
```
┌ Import profile: team.json ───────────────────────────────────── × ┐
│ C:\share\team.json · "Example team" · exported from Simple Harness 1.0.0 │
│ Importing changes 4 settings and adds 2 work types                 │ ("changes nothing": Apply disabled)
│ ┌ Setting ─────────────────┬ Now ─────────────┬ After import ────┐ │
│ │ Triage label: done       │ Done             │ Handled          │ │
│ │ Instructions: Tickets    │ (none)           │ 3 lines          │ │
│ │ Report issue link        │ (none)           │ https://…        │ │
│ │ Work type: Inbox         │ (none)           │ email · cli · add│ │
│ │ Work type: Tickets       │ list · web       │ changed: url, fields │ │
│ └──────────────────────────┴──────────────────┴──────────────────┘ │
│ Unchanged: <summary>                                               │
│ Needs secrets after import: Inbox · token, Tickets · apiKey [Open Accounts after Apply ☑] │
│ Notes: <ignored unknown keys>                                      │
│ 🔒 Sessions and secrets are never touched. Profiles never carry secrets. │
│                                           [Cancel] [Apply]         │
└────────────────────────────────────────────────────────────────────┘
```
(Example values are illustrative.) Work-type rows show **New**, **Changed** (`changed: <fields>`, execution fields highlighted) or **Same**, with the program path or URL origin in mono text; a row whose id already exists offers **Replace mine** / **Keep mine** / **Import as a copy** (04 §7.13). Every imported or replaced command or web type arrives disabled with the status **Needs review** until approved with **Review…** (04 §8.4). Esc = Cancel, no changes. A toast confirms the applied profile. Profile validation errors (including invalid work-type definitions, 04 §2) refuse the whole file with a message; nothing changes.

### 3.13 What's new (once after an upgrade; Help ▸ What's new)
```
┌ 🎁 What's new in Simple Harness <ver> ─────────────────────────── × ┐
│ You upgraded from <ver>. Your layout, prompts and settings are unchanged. │
│ <icon> <feature headline>                                 [Show me] │
│   <one or two plain sentences>                                      │
│ …                                                                   │
│                                       [Release notes] [Close]       │
└─────────────────────────────────────────────────────────────────────┘
```
Icons from the Fluent set. "Show me" opens the Help tab at that topic. Unknown "from" version: "You upgraded from an earlier version. …". The first release ships no What's new content; build the component for future releases (content comes from a bundled JSON list per version).

### 3.14 Start here (empty Home)
620 px card centred (padding 28×16 around it), card padding 14×18, 4 px radius; h2 18 px; 4 px progress bar in accent (`role=progressbar` "Start here progress"); items separated by 1 px lines, padding 9 px 0; 22 px circular number mark (done = ✓ in success colour 1.5 px ring, title dim).
```
┌ Start here                    2 of 7 done                        Hide ┐
│ ████████░░░░░░░░░░░░                                                  │
│ ✓  Sign in to GitHub                                                  │
│ ✓  Choose default permissions          Allow all          [Change]    │
│ 3  Open a project folder                     [Open project folder…]   │ first open item's button = primary
│ 4  Add a work type                                [Add work type…]    │
│ 5  Start your first session                          [New session]    │
│ 6  Try a skill                                      [Browse skills]   │
│ 7  Set up an automation                         [New automation…]     │
│ Each item ticks itself when you do it anywhere in Simple Harness. Reopen this list from Go to… (Ctrl+K) › Start here. │
└───────────────────────────────────────────────────────────────────────┘
```
Done conditions: signed in; default permissions set or Change pressed; window folder is not the default `~\SimpleHarness-home\Default`; ≥1 work type configured (or a profile imported); a session was started here; Skills or Agents view opened; ≥1 automation or chain. The Hide tooltip reads "Hide. Go to… (Ctrl+K) › Start here brings it back."

### 3.15 Question (ask) card
1 px amber border, 4 px amber left border, amber 9 % tint, 4 px radius; head line 12 px; question 13.5 px Markdown; the text area scrolls at `max-height: min(40vh, 320px)`.
```
┌▌? Copilot asks · waiting 2m · goes ahead on an assumption in 28m ………… Skip (Alt+S) ┐  ("Sub-agent · <name> asks")
│▌Which maintenance window?                                                         │ first line = sticky title
│▌Body Markdown; an inline run "(a) … (b) … (c) …" is shown as bullets              │
│▌ (1. Sat 06:00  ★ Recommended) (2. Sun 02:00) (3. Delete the window)              │ choice pills 12 px radius
└────────────────────────────────────────────────────────────────────────────────────┘
```
* Choices: pill buttons with accent border/text, accent fill + bg text on hover; prefix per numbering setting (`1.` default; `1)`, `a.`, `a)`, none). ★ recommended: 2 px border, 600, 2 px 25 % accent halo, "★ Recommended" badge, tooltip "Recommended (Alt+R)". Destructive choices (whole words delete, send, remove, force, overwrite) are guarded: Alt+R and typed numbers never pick them (toast explains; click works).
* With more than one card the target card gets an accent outline and the composer shows "Answering: <first 60 chars> (i of n)".
* **Fallback card** (turn ended with a ```` ```harness-question ```` block): same look; note "the turn ended with this question; your answer is sent as the next prompt"; Skip + choices; toast "Answer sent as the next prompt".

### 3.16 Permission card (Scoped sessions on ACP)
```
┌▌⛨ Copilot wants to run a command                                       now ┐  (or "Copilot asks to use a tool: <title>")
│▌ git push origin main                                   (pre, mono)          │ "(no command text)" fallback
│▌ in C:\work\demo · not in your always-allowed commands                       │
│▌ ☐ Always allow commands starting with `npm test`                            │ only when a safe prefix exists
│▌ [Allow once (Alt+O)] [Allow this exact command for this session (Alt+S)] [Deny (Alt+D)] │
└──────────────────────────────────────────────────────────────────────────────┘
```
Warning-coloured border/left bar. **Allow once** = primary. Deny tooltip "Refuse; Copilot ends this turn". Oldest request first; age refreshes every 15 s ("now", "2m", "1h"). A button whose option the CLI did not offer is hidden.

### 3.17 Hint card
Fixed bottom-right (right 14, bottom 30), 340 px (max 100vw − 28), z 70, 1 px border + **3 px accent left border**, 6 px radius, shadow `0 6px 24px --shade-22`, padding 8×10, gap 6.
```
┌▌💡 <hint title>                                   1/3  ✕ ┐  ✕ = "Close the hints"
│▌<hint text, line-height 1.4>                              │
│▌☐ Don't show hints at startup                     [Next]  │ last card: [Done]
└───────────────────────────────────────────────────────────┘
```

### 3.18 Error card
```
┌ ✕ Network problem                                              What is this? ┐  red ✕ (error) / amber ! (warning) / grey ? (unknown)
│ Simple Harness could not reach the Copilot service: the connection dropped or timed out. │
│ Retry the turn when the network is back.                                       │
│ [Retry the turn] [Copy details]  Details ▸                                     │ first action = primary
│ (Details open: redacted raw error in a pre)                                    │
└────────────────────────────────────────────────────────────────────────────────┘
```
`role=group` labelled by the title (**deliberately not** `role=alert`); F1 inside the card opens its guide entry; "What is this?" tooltip ends "(F1)"; `compact` variant in lists; optional polite live region (filled 120 ms after mount). Unknown errors: title "Something went wrong", right label "Not a known error". Catalogue in §9.5.

### 3.19 Terminal tab + Terminal Chat strip
Illustrative layout; action names are exact (Ask about selection, Explain last command, Explain failure, Watch, Insert, Run); consult `TermChat.svelte` for the remaining strings.
```
┌ [tab: ▣ term  PowerShell · demo ×] ───────────────────────────────────────────┐
│ PS C:\work\demo> npm test                                      (xterm; pwsh =  │
│ …                                                               Campbell, Windows│
│                                                                 PowerShell = blue)│
│ ┌ find [      ] 2/5 ↑↓ × ┐ (Ctrl+Shift+F)                                      │
├═══════════════════ resize grip ════════════════════════════════════════════════┤
│ Terminal Chat   [Ask about selection] [Explain last command] [Explain failure] [Watch] ▾ │
│ chips: [selection 12 lines ×] [folder] [last command, exit 1 ×]               │
│ Copilot: The test fails because …                                             │
│   powershell code block                                   [Insert] [Run]       │
│ ┌ (question box; empty state "Ask ab…") ─────────────────────────────┐ [send]  │
│ └────────────────────────────────────────────────────────────────────┘        │
└────────────────────────────────────────────────────────────────────────────────┘
```
Strip collapsible; draggable chip grip; Watch adds a pattern that Simple Harness (not the model) matches in output, then toasts for 20 s with **Ask**. Insert types without Enter; Run types + Enter; multi-line code only at a PowerShell prompt; nothing is typed without a click. ```` ```hl ```` blocks highlight matching terminal lines (`--termchat-hl`). Exit note when the shell ends. Right-click: copy (with selection) / paste.

### 3.20 Folder manager, email viewer and conversation transcript (right pane)
```
Folder manager                                        Email viewer (kind `email`)
┌ [←][→][↑] C:\work\demo\out  [Details|Icons] ☐ hidden ┐  ┌ Re: Maintenance window (16 px) ────────────────┐
│ Name ▲          Modified       Type     Size          │  │ From   Jane Doe <jane@…>                        │
│ 📁 logs         12/06 13:02    Folder                  │  │ To     me; team-list                            │
│ 📄 changes.csv  12/06 13:05    CSV      4 KB           │  │ Folder Inbox · 12/06 12:40   📎 plan.xlsx       │
│ 🖼 chart.png    12/06 13:06    PNG     88 KB           │  │ Work type: Inbox                                │
│ (empty-folder state; truncated note when capped)       │  │ ┌ Triage (dashed; solid green when triaged) ──┐│
└────────────────────────────────────────────────────────┘  │ │ [Done][Not mine][No action needed]           ││
row menu: Open · Open outside Simple Harness ·               │ │ [Ignore][Clear]                              ││
Show in Explorer · Open terminal here · Copy path ·          │ │ Noise: [Not noise][Mark as noise][Apply noise rules]││
Copy link · Add to prompt · Download / Download as .zip ·    │ └──────────────────────────────────────────────┘│
Save as…                                                     │ body: sanitised HTML in a shadow root on white  │
background menu: Open terminal here · Copy path              └────────────────────────────────────────────────┘
```
* Folder: folders first, header click sorts, again reverses (name tie-break); Up stops at the root; programs only select; scripts preview as text and never run; file icons drawn with `--ft-*` tokens.
* **Email viewer** (renderer for kind `email`, data from the `get` verb, 04 §4.1, §5): header rows From / To / Cc (when present) / Folder + received time / attachments; "Work type: <label>" dim line; triage box (§6.34; labels from the profile, defaults **Done · Not mine · No action needed · Ignore · Clear**); noise row (**Not noise**, **Mark as noise** (a per-message override in the local ledger), **Apply noise rules**; rules are per email work type, 04 §7); body = provider HTML sanitised (DOMPurify) in a shadow root on white, inline images resolved, remote images blocked until **Show images** is clicked; or plain text in a `pre`-wrap block. Items flagged as drafts show "Draft · not sent". Attachments: click = preview (lazy `attachment` fetch, 04 §4.1), right-click = **Save as…**. Triage box hidden only while a fetch runs. "Open externally" is offered only when the item has an `itemUrl`; the app never changes the mail's read state. A message in the work cache (04 §6.8.2) shows at once while `get` refreshes it; when the source is unavailable the header shows the dim label **"Cached <M/D h:mm>"** (tooltip: the error title).
* **Conversation transcript** (renderer for kind `messages`, data from the `messages` verb, 04 §4.2):
```
┌ 💬 Release crew (group · 5 members)            [▶ Start session][⟳] ┐
│ Showing the last 50 messages · Load 50 more                          │
│ ── Yesterday ──────────────────────────────────────────────────────  │
│ (JD) Jane Doe   16:02                                                │
│      Can we move the window to Saturday?                             │
│ (AK) Alex Kim   16:05                                                │
│      Fine by me. 📎 plan.xlsx                                         │
│ ── Today ─────────────────────────── new since you last looked ──── │
│ (JD) Jane Doe   09:12                                                │
│      Any update?                                                     │
│ ⚠ Some messages could not be read (timed out). [Retry]               │ partial result
└──────────────────────────────────────────────────────────────────────┘
```
  Read-only (no reply box). Avatars from `photo` (cached) else initials on `--avatar-*`. Day separators; a "new since you last looked" separator at the seen watermark; opening the transcript moves the watermark to the newest message. Message bodies are sanitised like email. Header **▶ Start session** = §6.33; ⟳ re-reads. Messages come from the work cache at once (04 §6.8.2); while the source is unavailable the header shows "Cached <M/D h:mm>".

### 3.21 Open project folder (File ▸ Open project folder…)
```
┌ Open project folder ──────────────────────────────────────── × ┐
│ [new or existing project folder              ] [Browse…] [Open] │
│ Recent                                                          │
│  demo        C:\work\demo                     this window       │
│  Project001  C:\work\Project001                      [Open]     │
│ (help) Each project folder opens in its own window with its own │
│ tabs and automations; … CLI: harness.exe . or harness.exe <folder> │
└─────────────────────────────────────────────────────────────────┘
```
Only a full path (`X:\…` or `\\srv\share`) is accepted; otherwise toast "Type a full path (for example C:\work\Project001 …) or use Browse…". Toast "Opening X… (an already-open project folder is brought forward)".

### 3.22 Add to My items
Modal with three tabs **Path, URL or note** · **Paste text / table** · **Command list**. Input placeholder `https://… (web page) · C:\folder · C:\list.md · a note`; [File…] [Folder…] [Detect]; each found list is a radio "label · kind · N items : sample"; mode radios **Add as connector** / **Add as single item**; info line "Will be added as a single <kind> item." A web page added as a connector becomes a *Custom list via web URL* instance (04 §4.3, `html-table` or links). **Command list** tab (a *Custom list via CLI* instance, 04 §4.4): pick a skill verb or type any command, Preview, choose columns, **Find it for me** (one read-only Copilot turn proposes command, args and columns, then previews; 04 §7), Save. To make a full work type instead (own section, secrets, triage, refresh timer), the dialog footer has the link **Make it a work type…** (opens §3.29 pre-filled).

### 3.23 Close with running turns (window close, Exit, Restart)
```
┌ 2 turns are running ───────────────────────────────────────────────────────┐
│ ◷ 1 Classic: Release notes review. They can finish in the background       │
│   (any question they ask gets NO ANSWER at once, since nobody can answer   │
│   it), and their output is here when you reopen Simple Harness. Or stop    │
│   them now.                                                                │
│ ⚡ 1 ACP: it runs on Simple Harness's warm processes, so it stops either    │
│   way. What it did so far stays in the conversation.                       │
│        [Cancel] [Stop them and close] [Let them finish and close]          │ primary + autofocus = Let them finish
└────────────────────────────────────────────────────────────────────────────┘
Restart: "(a question they ask waits for you after the restart)", "when you are back", verb "restart".
only ACP turns: [Cancel] [Close anyway] / [Restart anyway]     Esc = Cancel     dialog aria-label "Turns are running", focus-trapped
```

### 3.24 Link offer and link menu
Link offer dialog (z 1000, shadow `0 8px 28px --shade-30`, `role=dialog aria-modal`, aria-label "Open link outside Simple Harness", focus-trapped; click outside the box cancels): bold title **"Open this link outside Simple Harness?"**, dim line "Links don't open inside the Simple Harness window.", the URL in a monospace box; [Copy link] (toast "Link copied") [Show in the artifact pane] (http only) [Cancel] [Open in browser / its app] (primary). Right-click link menu (210–360 px, z 401; first line = the dim target): Open in artifact pane (disabled for non-http URLs) · Open outside Simple Harness (disabled for `item:` links without an item URL) · then by kind: file = Copy path + Open terminal here; work item (`item:<typeId>/<itemId>`) = Copy link (`item:` form) + Copy item URL (when it has one) + Copy id; other = Copy link. Executables and scripts always ask before opening outside and never run inside the app.

### 3.25 Keyboard shortcuts view (Help ▸ Keyboard shortcuts, Ctrl+/)
Centre view: filter box (empty result "No key matches…"), grouped tables: Help · Window · Layout · Prompt box · Questions · Menus, lists, dialogs · Tab strip · Terminal (content = §7.1, generated from the same shortcut table, so every key in §7.1 appears, including **Alt+F** (File menu) and **Ctrl+Shift+A** (Ask Copilot about the selection)).

### 3.26 About
Modal (movable by its logo row): SH monogram tile (48 px), "Simple Harness", version, backend (Tauri string), app home (`~\.simple-harness`), rows table, **Copy diagnostics** (never includes secrets; work types listed by id, kind and source only). Splash mode at launch (same card, no buttons).

### 3.27 Confirm and prompt modal (replaces every browser `confirm()` / `prompt()`)
One `Modal.narrow` (560 px) component with two variants; nothing in the app calls `window.confirm`, `window.prompt` or `window.alert`.
```
Confirm                                              Prompt
┌ Uninstall report-builder? ──────────── × ┐        ┌ Rename session ─────────────────────── × ┐
│ It moves to a backup; you can restore it  │        │ Name                                      │
│ from Skills ▸ Backups.                    │        │ [Release notes review              ]      │
│ (optional extra line, warning colour)     │        │ (inline error, red: "Type a name.")       │
│ ☐ Don't ask again (only where allowed)    │        │                                           │
│                    [Cancel] [Uninstall]   │        │                       [Cancel] [Rename]   │
└───────────────────────────────────────────┘        └───────────────────────────────────────────┘
```
* Title = the question (ends with "?" for confirms). Body = one or two plain sentences. Primary button = the verb ("Stop", "Uninstall", "Remove", "Discard", "Rename", "Clear"); destructive verbs use `--danger-fill`. Esc / × = Cancel.
* Focus: confirm opens with focus on **Cancel** for destructive verbs, on the primary otherwise; prompt focuses the input with its text selected; Enter submits when the value is valid.
* `role=alertdialog` for confirms, `role=dialog` for prompts; focus-trapped; movable by the title bar like every Modal.
* Returns a promise (`confirmModal({...}) → boolean`, `promptModal({...}) → string | null`); every former `confirm()`/`prompt()` call site uses these (rename tab/session, delete automation discard, uninstall skill, remove work type, remove a connector secret, clear a work type's cache, clear all work caches, Stop with sub-agents, restore state, sign out).

### 3.28 Settings ▸ Connectors (work-type list and editor)
Full field semantics: 04 §2 (schema) and 04 §7 (UI integration). This section fixes the layout only.
```
┌ Settings ▸ Connectors ─────────────────────────────────────────────────────────────────┐
│ 🔌 Connectors                                                                       ?   │
│ Work types bring items into the Work pane. Each one is a hook you configure here.       │
│ [＋ Add work type…] [Import profile…]                                                    │
│ ┌──┬─────────────┬──────────┬────────┬──────────┬────────┬────────────┬──────────────┐ │
│ │⋮⋮│ Work type    │ Kind     │ Source │ Refresh  │ Simple │ Health     │              │ │
│ ├──┼─────────────┼──────────┼────────┼──────────┼────────┼────────────┼──────────────┤ │
│ │⋮⋮│ ✉ Inbox      │ email    │ cli    │ 5 min    │ ☑      │ ✓ 0.8 s    │ [Edit][Test][⋯]│ │
│ │⋮⋮│ 🗂 Tickets    │ list     │ web    │ 15 min   │ ☑      │ ! Sign-in  │ [Edit][Test][⋯]│ │
│ │⋮⋮│ 💬 Team chat  │ messages │ cli    │ 2 min    │ ☐      │ ✕ secret   │ [Edit][Test][⋯]│ │
│ └──┴─────────────┴──────────┴────────┴──────────┴────────┴────────────┴──────────────┘ │
│ (none: "No work types yet. Add one or import a profile.")                               │
│ ⋯ menu: Duplicate · Export definition… · Disable / Enable · Clear cache · Remove…       │
│ Drag ⋮⋮ to reorder: the Work pane shows sections in this order.                          │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```
Editor (opens in place of the list; Back link "‹ All work types"):
```
┌ ‹ All work types   Edit work type: Tickets                         [Test] [Save] ┐
│ BASICS     Id [tickets] (read-only after first save)  Label [Tickets      ]     │
│            Icon [🗂 ▾ Fluent icon picker]  Kind: list (read-only)  ☑ Show in Simple │
│ SOURCE     (web) URL [https://example.invalid/api/items?since={since}&page={page}] │
│            Method [GET ▾]  Sign-in ( ) None (•) Secret in a header ( ) My browser sign-in │
│            Headers  [Authorization] [Bearer {secret:apiKey}]  [＋]                  │
│            Response [json ▾]  Rows path [$.items]  Pagination [next link ▾] [$.next] │
│            (cli)  Command [C:\tools\list-items.exe] Args [--since {since}]          │
│ FIELDS     id [$.id]  title [$.summary]  key [$.key]  status [$.state]  url [$.link] │
│            ＋ Add field mapping (name → path)                                        │
│ ITEM       Item URL [https://example.invalid/items/{field.key}]                      │
│            ☐ Lock the pane to the item's page  ☐ Hide site navigation (CSS) [edit…] │
│ FILTERS    Chip field [status ▾]  Default on [Open, In progress]                     │
│ TIMING     Refresh every [15] min (0 = no timer)   Budget [90] s (max 600)           │
│ NOTIFY     Notify me [New unread items ▾]  Only when [field ▾][matches ▾][      ] (Power) │
│ OFFLINE    Keep for offline reading [30] days (0 = off)  Cache size limit [200] MB  │
│ SESSIONS   Item folder [{type}-{slug}]  Startup prompt [Look at {kind} {item}: …]    │
│            Standing instructions [ … ]  (category: Tickets, see Instructions page)   │
│ SECRETS    apiKey  ✓ len=40 sha256:3f2a9c1e  [Manage in Accounts…]  [＋ Declare secret] │
│ ▸ Advanced: definition JSON (read/write, validated against 04 §2)                    │
│ Test result: ✓ 23 rows · 0.9 s   [Preview ▾ first 5 rows as they will appear]        │
└─────────────────────────────────────────────────────────────────────────────────────┘
```
* Sections shown depend on kind and source (04 §3, §4): every kind shows the source choice **A program on this computer** / **A web address**. `email` and `messages` kinds show, for a program, **SOURCE (cli)** with their verb commands; for a web address, **SOURCE (web)** with Base address, Sign-in, common headers and the **REQUESTS** editor (one request per verb with its own mapping and **Test**, §3.29 step 2, 04 §3.2.8); no FIELDS/FILTERS grid (their payloads are fixed, 04 §5), plus NOISE RULES (email) or **Choose conversations…** (messages). **NOTIFY** shows for every kind (list default Off); **OFFLINE** only for email and messages.
* **Save** validates the definition (04 §2); invalid fields get inline red text and Save stays disabled. **Test** runs `health` (or `list` with a 1-row limit) within the budget and fills "Test result" + Preview. Unsaved changes + Back = confirm modal "Discard your changes to <label>?".
* **Clear cache** (⋯; email and messages types; disabled when empty, tooltip shows the size): confirm modal "Clear the cached items of <label>?" body "They are read again from the source when you open them." [Cancel] [Clear]; toast "Cleared the cache of <label>."
* **Remove…**: confirm modal "Remove <label>?" body "Its section, watch list, saved filters and cached items go away. Its secrets are deleted from Windows Credential Manager. Item folders and sessions stay." [Cancel] [Remove]; then the 10 s Undo toast "Removed <label>." (the removal, including the secrets, takes effect when the Undo window ends; 04 §6.11).
* An imported, hand-edited or changed-command type shows the health **Needs review** and a single **[Review…]** button: the Review summary of §3.29 step 6 with **Approve and enable** / **Keep disabled** / **Remove** (04 §8.4). Saving a change to the program, arguments, address, base address, any request's address / method / headers / body, sign-in, `lockAllow`, CSS or secret names asks for the same approval (and clears the type's work cache).
* Values containing `{secret:<name>}` are shown as typed; secret values are never typed here.

### 3.29 Add work type dialog (Settings ▸ Connectors ▸ Add work type…, File ▸ Add work type…, palette, empty Work pane, wizard Connectors step)
A `Modal` (≤ 860 × 640 px, resizable) with a step rail at the left: **Kind → Source → Secrets → Test → Show → Review** (04 §7.16 has the field-level content). [Back] [Next] [Cancel]; Next disabled while the step is invalid; Esc asks "Discard this work type?" (app confirm modal) when anything was typed.
```
┌ Add work type ─────────────────────────────────────────────────────────────── × ┐
│ ● Kind      │ What should this work type bring in?                               │
│ ○ Source    │ (•) ✉ Custom email        mail from a program or a web service     │
│ ○ Secrets   │ ( ) 💬 Custom text messaging  chats from a program or a web service │
│ ○ Test      │ ( ) 🌐 Custom list via web URL   rows from a web API, CSV or a table│
│ ○ Show      │ ( ) ▣ Custom list via CLI  rows from any command that prints JSON  │
│ ○ Review    │ Label [                    ]  Id [auto from label] (mono)          │
│             │                                            [Cancel] [Next]         │
└─────────────┴────────────────────────────────────────────────────────────────────┘
```
| Step | Content |
|---|---|
| 1 Kind | the four radios above (04 §4), Label, Id (auto from the label, editable until the first save, 04 §2.2) |
| 2 Source | radios **A program on this computer** / **A web address**, for every kind (the two list kinds map to their own card). Program (email / messaging / CLI list): **Program** (path + Browse…, or a name on PATH; the resolved path shown under it), **Arguments** (one per line), **Working folder**; CLI lists add the tabs **From a skill…** / **Any command…** and **Find it for me** (04 §7.15); messaging adds **Read all chats in one call**; email adds **Days** and **Folders**. Web email / web messaging: **Base address**, **Sign-in** (same radios as below), **Common headers** (**Use a secret**), then the **Requests** editor: verbs on the left (email: **List mail**, **Open a message**, **Download an attachment**, **Check connection**; messaging: **Conversations**, **Messages**, **Directory**, **Photo**, **Check connection**; required ones marked, optional ones with **Add**) and for the selected verb: **Address** (that verb's token buttons, e.g. `{since}` `{cursor}` / `{id}` / `{attId}` / `{convId}` `{last}` `{since}` / `{userId}`), **Method**, **Extra headers**, **Body**, **Response** (JSON / File / JSON with a base64 file), **Rows path** or **Object path**, **Pages**, **Time format**, a **Field mapping** table (payload keys, required first, with path pickers) and **Test** (runs that one request with sample inputs from the previous test, shows status, time, a redacted raw sample and the mapped result, proposes the mapping: **Use these**); email adds **Days** and **Folders** (04 §3.2.8, §7.16). Web list: **Address** (with token buttons `{since}` `{page}` …), **Method**, **Headers** (a **Use a secret** button inserts `{secret:NAME}` and declares it), **Sign-in** radios **None** / **Secret in a header** / **My browser sign-in**, **Format** (JSON / CSV / HTML table / Links on the page), **Pages**. Advanced disclosure **[Power]**: environment variables, verb argument templates, budget, cache, rows cap |
| 3 Secrets | skipped when none are declared; one row per declared secret: label, help, **Paste** (masked; never echoed), fingerprint after paste `len=N sha256:xxxxxxxx`, **Remove**; stored on Next directly in Credential Manager (04 §8.2). Secrets reach a program only as environment variables, never as arguments |
| 4 Test | **Run test** calls `health` then a one-page read within the budget (web email / messaging: the required requests in order, each with its mapping checked); shows "✓ 23 rows · 0.9 s" and a **Preview** of the first 10 rows as they will look in the Work pane (lists add the Rows / Title / Id / columns / Time / Unread / URL pickers); errors render as a compact ErrorCard (§9.5) with **Back to Source**. Next is enabled only after a successful test, or via ⋯ **Save without testing** (saves the type disabled) |
| 5 Show | icon picker, refresh (Off / 1 / 5 / 15 / 30 / 60 min), budget seconds, filters, item folder template (live example), instruction category, startup prompt (token buttons), **Show in the Simple layout**, **Open items in** (Automatic / Details / Web page), **Lock the pane to the item's page**, **Hide site navigation (CSS)** [Power], **Notify me** (Off / New unread items / All new items; default by kind) with **Only when** [Power], **Keep for offline reading** (days; email and messages, default 30) with **Cache size limit** [Power] (MB, 200) |
| 6 Review | read-only summary: kind, source, the exact program + arguments or URL + method + header names (web email / messaging: base address and each request's method + address template + extra header names; secrets as `{secret:NAME}`), working folder, environment variable names, secret names, budget, refresh, notify, offline cache; checkbox **"I trust this program to run on my computer."** (web with sign-in: "I trust this address to be read with my sign-in."), required; [Save] stores the definition with its approval, opens Work mode on the new section, reads it once; toast "Added <label>." |

### 3.30 Conversations picker (kind `messages`, section ⚙ "Choose the conversations to watch")
```
┌ Choose the conversations to watch: Team chat ────────────────────────── × ┐
│ [⌕ Find people, chats or channels…                                    ×] │
│ (All) (Chats) (Groups) (Meetings) (Channels)   ☐ Watched only              │
│ ★ ☑ (JD) Jane Doe                one-on-one      today 09:12               │
│ ☆ ☑ (≡≡) Release crew            group · 5       yesterday                 │
│ ☆ ☐ (▦) Platform / General       channel         12/02                     │
│ ☆ ☐ (📅) Weekly sync              meeting         12/01                     │
│ (directory results, when the type has `directory`: people to start watching a one-on-one) │
│ Watching 2 · up to 50                                     [Cancel] [Save]   │
└────────────────────────────────────────────────────────────────────────────┘
```
The cap is 50 watched conversations by default (`maxWatched`, 1-200; refused with "You can watch up to N conversations."). Rows from `conversations` (04 §5), filtered client-side; search also calls `directory` when available (debounced 300 ms). ☑ = watched (shown in the section), ★ = favourite (sorted first). A conversation that failed 3 reads in a row shows "⚠ unreadable" and the row action **Stop watching**.

---

## 4. Design tokens

Rule: every colour is a token defined once per theme on `<html data-theme="classic|light|dark|hc">` (Classic is also `:root`). Components use `var(--token)` only; a test should fail on any literal colour outside the theme blocks. Inside selected rows and status chips, small coloured text uses the `*-on-tint` tokens to keep ≥ 4.5:1.

### 4.1 Themed colour tokens
`=` means "same as Classic".

| Token | Classic (default) | Light | Dark | High contrast |
|---|---|---|---|---|
| `--surface` | `#f7f8fa` | `#ffffff` | `#16181d` | `#000000` |
| `--surface-2` | `#eceef1` | `#f3f3f3` | `#1d2027` | `#0b0b0b` |
| `--surface-3` | `#e1e4e8` | `#e9e9e9` | `#252932` | `#1a1a1a` |
| `--surface-panel` | `#f3f4f6` | `#fafafa` | `#1b1e24` | `#000000` |
| `--text` | `#1b1b1b` | `#242424` | `#d9dde5` | `#ffffff` |
| `--text-dim` | `#5c5f66` | `#616161` | `#8a91a0` | `#d6d6d6` |
| `--border` | `#cfd3d9` | `#e0e0e0` | `#2f3440` | `#c8c8c8` |
| `--accent` | `#0067c0` | `#0f6cbd` | `#6aa7ff` | `#8ee3ff` |
| `--accent-strong` | `#005a9e` | `#0f6cbd` | `#2f6fd6` | `#8ee3ff` |
| `--on-accent` | `#ffffff` | `#ffffff` | `#16181d` | `#000000` |
| `--selection` | `#cfe3f7` | `#cce4f7` | `#263752` | `#000000` |
| `--selection-border` | `#7fb4e6` | `#0f6cbd` | `#6aa7ff` | `#ffff00` |
| `--hover` | `#e3edf7` | `#ebf3fc` | `#232833` | `#1f1f1f` |
| `--success` | `#107c10` | `#107c10` | `#4ec98a` | `#5cf25c` |
| `--warning` | `#8a6100` | `#9d5d00` | `#e3b341` | `#ffb347` |
| `--danger` | `#d13438` | `#c50f1f` | `#f2706a` | `#ff8a8a` |
| `--live` | `#d83b01` | `#ca5010` | `#f0883e` | `#ffa066` |
| `--surface-user` | `#e3eef9` | `#ebf3fc` | `#22324a` | `#0a1c2e` |
| `--surface-code` | `#eef0f3` | `#f5f5f5` | `#12141a` | `#0f0f0f` |
| `--unread` | `#0067c0` | `#0f6cbd` | `#6aa7ff` | `#8ee3ff` |
| `--ribbon-bg` | `#eceef1` | `#ffffff` | `#1d2027` | `#000000` |
| `--ribbon-tabs` | `#005a9e` | `#ffffff` | `#16181d` | `#000000` |
| `--ribbon-line` | `#cfd3d9` | `#e1dfdd` | `#2f3440` | `#ffffff` |
| `--qat-bg` | `#005a9e` | `#f3f3f3` | `#16181d` | `#000000` |
| `--title-fg` | `#ffffff` | `#242424` | `#d9dde5` | `#ffffff` |
| `--grp-bg` | `#f3f4f6` | `#f3f3f3` | `#1d2027` | `#000000` |
| `--status-bg` | `#e6e8eb` | `#f3f3f3` | `#1d2027` | `#000000` |
| `--status-fg` | `#1b1b1b` | `#424242` | `#8a91a0` | `#ffffff` |
| `--credits-low` | `#b0282c` | `var(--danger)` | `var(--danger)` | `#ff8a8a` |
| `--tabstrip` | `#dde1e6` | `#e6e6e6` | `#262a33` | `#000000` |
| `--tab-fg` | `var(--text-dim)` | `var(--text-dim)` | `#a3aab8` | `#d6d6d6` |
| `--panetitle-bg` | `linear-gradient(#f3f4f6, #e2e7ee)` | = | = | = |
| `--panetitle-fg` | `#1e395b` | = | = | = |
| `--sh-bg` | `linear-gradient(#f1f2f4, #e2e4e8)` | = | = | = |
| `--sh-top-line` | `#f9fafb` | = | = | = |
| `--rb-big-ico` | `#2b7a0b` | = | = | = |
| `--rb-small-ico` | `#0063b1` | = | = | = |
| `--danger-text` | `#a4262c` | `var(--danger)` | `var(--danger)` | `var(--danger)` |
| `--term-danger` | `#c42b1c` | = | `var(--danger)` | `var(--danger)` |
| `--term-warning` | `var(--warning)` | = | = | = |
| `--live-text` | `#b83200` | `#b04400` | `var(--live)` | `var(--live)` |
| `--conv-text` | `#5b5fc7` | = | `#9a9cf0` | `#b4b6ff` |
| `--engine-warm-fg` | `#1f6b30` | = | `var(--success)` | `var(--success)` |


Theme-wide metrics that are tokens too:

| Token | Classic | Light | Dark | HC |
|---|---|---|---|---|
| `--font` | `'Segoe UI', Tahoma, sans-serif` | `'Segoe UI', 'Segoe UI Variable', system-ui, sans-serif` | `'Segoe UI', system-ui, sans-serif` | `'Segoe UI', system-ui, sans-serif` |
| `--fs` | 12px | 12.5px | 13px | 12.5px |
| `--row` | 21px | 24px | 25px | 23px |
| `--radius` | 0px | 4px | 5px | 0px |

### 4.2 Theme-independent tokens and aliases (`:root`)
Short alias names used by components: `--bg`=`--surface`, `--bg2`=`--surface-2`, `--bg3`=`--surface-3`, `--panel`=`--surface-panel`, `--fg`=`--text`, `--dim`=`--text-dim`, `--line`=`--border`, `--acc`=`--accent`, `--acc2`=`--accent-strong`, `--acc-fg`=`--on-accent`, `--sel`=`--selection`, `--sel-line`=`--selection-border`, `--ok`=`--success`, `--warn`=`--warning`, `--err`=`--danger`, `--user`=`--surface-user`, `--code`=`--surface-code`, `--unread-bar`=`--unread`, `--link`=`--accent`.

| Token | Value | Dark override | HC override |
|---|---|---|---|
| `--accent-on-tint` | `color-mix(in srgb, var(--accent) 60%, var(--text))` | | `var(--accent)` |
| `--success-on-tint` | mix success 60 % text | | `var(--success)` |
| `--warning-on-tint` | mix warning 60 % text | | `var(--warning)` |
| `--danger-on-tint` | mix `--danger-text` 60 % text | | `var(--danger)` |
| `--live-on-tint` | mix `--live-text` 60 % text | | `var(--live)` |
| `--text-dim-on-tint` | mix text-dim 60 % text | | `var(--text-dim)` |
| `--text-dim-on-user` | `var(--text-dim)` | mix text-dim 60 % text | `var(--text-dim)` |
| `--on-accent-strong` | `#ffffff` | | `#000000` |
| `--focus` / `--focus-ring` | `var(--accent)` | | `#ffff00` |
| `--selection-text` | `var(--text)` | | `#ffff00` |
| `--sel-w` | 2px | | 3px |
| `--disabled-opacity` | .45 | | .7 |
| `--backdrop-palette` | `rgba(0,0,0,.18)` | | |
| `--backdrop-dialog` | `rgba(0,0,0,.35)` | | |
| `--shade-18/20/22/25/30/35/40` | `rgba(0,0,0,.18/.2/.22/.25/.3/.35/.4)` | | |
| `--on-color` | `#ffffff` | | `#000000` |
| `--on-warning` | `#000000` | | `#000000` |
| `--danger-fill` | `#c42b1c` | | `#ff8a8a` |
| `--qat-hover` | `rgba(127,127,127,.18)` | | `#1f1f1f` |
| `--warning-strong` | `color-mix(in srgb, var(--warning) 75%, #000)` | | `var(--warning)` |
| `--count-badge-bg` / `-fg` | `#b0282c` / `#ffffff` | | `#ff8a8a` / `#000000` |
| `--term-chip-bg/fg/line` | `#000000` / `#ffffff` / `#111111` | | `#000` / `#fff` / `#fff` |
| `--shell-chip-bg/fg/line` | `#012456` / `#eeedf0` / `#012456` | | `#000` / `#fff` / `#fff` |
| `--frame-bg`, `--mail-bg` / `--mail-fg` | `#ffffff`, `#ffffff` / `#000000` | | |
| `--find-bg` / `--find-fg` | `#ffe27a` / `#000000` | | `#ffff00` / `#000000` |
| `--find-cur-bg` / `--find-cur-fg` | `#ff9632` / `#000000` | | `#8ee3ff` / `#000000` |
| `--conv-accent` | `#5b5fc7` | | `#b4b6ff` |
| `--engine-warm` | `#2e8540` | | `#5cf25c` |
| `--tag-warn-bg` / `-fg` | `#fde7e9` / `#a4262c` | | `#000000` / `#ff8a8a` |
| `--warnbox-bg` / `-fg` / `-line` | `#fff4ce` / `#7a5b00` / `#f2d36b` | | `#000` / warning / warning |
| `--fm-sel-outline` | `rgba(80,140,230,.45)` | | `#ffff00` |
| `--sw-classic` | `linear-gradient(180deg, #005a9e 0 30%, #eceef1 30% 70%, #cfe3f7 70%)`, line `#cfd3d9` | | |
| `--sw-light` | `linear-gradient(180deg, #ffffff 0 30%, #0f6cbd 30% 40%, #f3f3f3 40%)`, line `#dddddd` | | |
| `--sw-dark` | `linear-gradient(180deg, #16181d 0 30%, #6aa7ff 30% 40%, #252932 40%)` | | |
| `--sw-hc` | `linear-gradient(180deg, #000000 0 30%, #ffff00 30% 40%, #000000 40%)`, line `#ffffff` | | |
| `--avatar-fg` | `#ffffff` | | |
| `--avatar-1..12` | `#4f6bed #c239b3 #e3008c #ca5010 #986f0b #498205 #038387 #0078d4 #8764b8 #d13438 #00838f #5c2e91` | | `#3a4ead #912b86 #a80068 #933a0c #705208 #376104 #026164 #00599d #644a88 #a3292c #00616a #5c2e91` |
| `--ft-folder` / `-line` | `#e8b84a` / `#b8902e` | | |
| `--ft-page` / `-line` | `#ffffff` / `#8a8f98` | | |
| `--ft-image` / `-sun` | `#3a9a5b` / `#e0a030` | | |
| `--ft-pdf` / `-fg` | `#d23c3c` / `#ffffff` | | |
| `--ft-text`, `--ft-archive` | `#5b7fc7`, `#8a6d3b` | | |
| `--ft-exe` / `-line` | `#4a5a78` / `#9fb3d8` | | |


### 4.3 Windows forced colours (`@media (forced-colors: active)`)
Overrides every theme:

| Token(s) | System colour |
|---|---|
| `--surface`, `--surface-2`, `--surface-3`, `--surface-panel`, `--surface-user`, `--surface-code`, `--hover`, `--selection`, `--ribbon-bg`, `--ribbon-tabs`, `--qat-bg`, `--status-bg`, `--tabstrip`, `--grp-bg`, `--danger-fill` | `Canvas` |
| `--text`, `--text-dim`, `--border`, `--unread`, `--selection-text`, `--success`, `--warning`, `--danger`, `--live`, `--credits-low`, `--ribbon-line`, `--title-fg`, `--status-fg`, `--tab-fg`, `--on-color` | `CanvasText` |
| `--accent`, `--link` | `LinkText` |
| `--accent-strong` | `ButtonText` |
| `--on-accent` | `ButtonFace` |
| `--selection-border`, `--focus`, `--count-badge-bg` | `Highlight` |
| `--count-badge-fg` | `HighlightText` |
| `--disabled-opacity` | `1` |

Every colour-only state also gets an outline, underline or glyph under forced colours; a focused selected control gets a 4 px double outline.

### 4.4 Theme structural overrides (not tokens)
* **Classic**: pane titles use `--panetitle-bg` gradient; section headers are a gradient bar; File tab filled with accent; selected row gets an extra 1 px outline.
* **Light**: brand text in accent; File tab plain; conversation title 16 px; left pane uses `--panel`.
* **Dark**: pane titles in accent; selected-row tint 30 %; section headers 11 px uppercase.
* **High contrast**: selected/active/toggled = yellow text + yellow border + 3 px outline on black, no fill; active tab yellow inset ring; links underlined; 3 px focus outlines; pulses off; nothing dimmed by opacity; every text pair ≥ 7:1.
* **Density** `[data-density=compact]`: `--fs 12px`, `--row 20px`, tighter message/composer/header padding, mail line 3 hidden, big ribbon buttons 58×58. Density (Comfortable/Compact) is independent of theme.

### 4.5 Typography
| Item | Value |
|---|---|
| Body | `font: var(--fs)/1.45 var(--font)` |
| Mono | `'Cascadia Mono', Consolas, monospace` 12 px for `pre`, `code`, `kbd`, `.mono`; Consolas for keys, tool names, work-item keys, terminal chips |
| Floor | **no visible text under 11 px** at 100 % |
| 11 px | ribbon captions, badges, chips, kbd, menu group headings (uppercase, 0.5 px tracking), Dark section headers |
| 11.5 px | ribbon labels, small buttons, hints, user/assistant message heads, artifact chips, work-item keys |
| 12 px | notes, mono, Light/HC/Classic section headers, ask-card head |
| 12.5 px | status bar (`--sb-fs`), right-pane tabs |
| 13 px | pane titles, conversation transcript body |
| 13.5 px | ask-card question |
| 14 px | conversation title (Classic/Dark/HC) |
| 15 px | palette input |
| 16 px | conversation title (Light), Settings h2, email subject |
| 18 px | Start here h2 |
| Tab title | `calc(var(--fs) + 1px)`: Classic 13, Light 13.5, Dark 14, HC 13.5 |
| Weights | 400 body · 600 titles, active tabs, selected rows, legends, primary labels · 700 low credits, strong counts |
| Numerals | `font-variant-numeric: tabular-nums` for credits, times, countdowns, ages |
| Placeholder | `--text-dim` at opacity 1 (WebView2 default grey fails contrast) |

### 4.6 Spacing, sizing, radii
* No spacing scale; literal px. Recurring gaps 2/3/4/5/6/8/10/12/16. Left rows `0 8px 0 18px`; pane headers `5px 10px`; message list `12px 16px 20px`; composer `8px 12px`; modal `12px 16px`.
* Key dimensions: QAT 30 · ribbon tabs ≈25 · ribbon body 90 (simplified 34) · setup banner 32 · tab strip ≈30 · right tab bar 30 · status bar 24 · rail 40 · collapsed right edge 22 · splitters 4 · rows `--row` (21/24/25/23; compact 20) · status-bar buttons 20.

| Radius | Used by |
|---|---|
| `--radius` (0/4/5/0) | inputs, buttons, message bubbles (×2) |
| 8 px | palette, modal, composer picker, session-tab tops |
| 10–12 px | chips, filter pills, engine pills, ask choices, attention filters |
| 9 px | `.pill` |
| 6 px | steps box, code blocks, hint card, collapsed-edge left corners |
| 5 px | toasts, tool `pre` |
| 3–4 px | badges, tags, status chips, menus, ask card, attention entry |
| 50 % | dots, avatars, Start here marks |

### 4.7 Elevation and z-order
| Surface | Shadow | z |
|---|---|---|
| Ribbon | none (bottom line) | 20 |
| Collapsed right edge, folder suggestions | `0 3px 10px --shade-18` | 30 |
| Drawer scrim / drawers | none / `±8px 0 24px --shade-18` | 34 / 35 |
| Menu catcher | none | 50 |
| Composer picker (Commands menu) | `0 10px 30px --shade-25` | 55 |
| Dropdowns, File menu, interval menu, tab menu | `0 8px 24px --shade-18` / `0 6px 18px --shade-20` | 60 |
| Dialogs, palette, hint card | palette `0 10px 40px --shade-40`; hint `0 6px 24px --shade-22` | 70 |
| Toasts | `0 4px 14px --shade-25` | 80 |
| Drag shield | none | 90 |
| Auth menu (status bar) | `0 4px 16px --shade-20` | 120 |
| Link menu | `0 4px 16px --shade-22` | 400/401 |
| Link offer | `0 8px 28px --shade-30` | 1000 |
| Dragged tab | `0 2px 10px --shade-25` | 2 (in strip) |
| Live dot glow | `0 0 5px var(--live)` | |

### 4.8 Focus and selection
* One ring: `:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px }`. HC: 3 px yellow. Forced colours: `Highlight`.
* Selection: `--selection` fill + `--selection-border` (2 px left bar on rows, `--sel-w`).
* Disabled: `opacity: var(--disabled-opacity)`.

### 4.9 Motion
| Animation | Spec | Used on |
|---|---|---|
| `spin` | 1 s linear infinite, rotate 360° | progress spinners (never stopped: they show progress) |
| `pulse` | 1 s, opacity → .35 at 50 % | running dot, typing dots |
| `workglow` | 1.6 s ease-in-out infinite, glow 3 px ↔ 9 px | green working dot |
| `askpulse` | 1.6 s ease-in-out infinite, opacity 1 ↔ .45 | ask badge / ask dot |
| tab slide | `transform .15s ease` | other tabs while dragging |
| hover reveal | opacity step (not animated) | message actions, row play/pin, code tools |

Settings ▸ Appearance ▸ Animations: **Follow Windows** / **On** (default) / **Off**, set as `<html data-motion>`. Follow Windows honours `prefers-reduced-motion`; Off stops the decorative animations (spinners keep turning). On is the default because the target VDI has Windows animations off. HC always disables typing dots and the ask pulse.

### 4.10 Icons
* **Fluent UI System Icons** (MIT), package `@fluentui/svg-icons`, only `*_20_regular.svg`, imported raw one by one. Rendered as `<span class="icon" style="width/height:{size}px">` with inline SVG `fill: currentColor`. Decorative (`aria-hidden`) unless given a label (`role=img` + `aria-label`).
* **Sizes**: 16 default (ribbon small, QAT, collapsed edge) · 24 ribbon big · 12 and 14 (most inline) · 10 tab close · 13 status bar · 11, 18, 20, 22, 8 occasional.
* **Name list (108; `brain_circuit` and `mail_unread` may be dropped, nothing uses them)**: add, search, stop, send, arrow_sync, window_new, folder_open, settings, arrow_forward, link, window_console, folder, shield, bot, rename, copy, dismiss, arrow_undo, timer, flow, pause, play, color, eye, panel_left, panel_right, maximize, chat, square_multiple, speaker_2, question_circle, keyboard, mail, pin, person, branch, task_list_ltr, star, chevron_down, chevron_right, arrow_left, arrow_right, open, document, globe, ticket_diagonal, brain_circuit, mail_unread, checkmark, sign_out, history, arrow_download, arrow_upload, filter, arrow_clockwise, navigation, eye_off, arrow_up, arrow_down, delete, edit, box_multiple, arrow_reply, sparkle, calendar_clock, list, mail_inbox, pin_off, info, layout_column_three, puzzle_piece, person_circle, key, plug_connected, wrench, apps, arrow_export, arrow_import, book_open, bookmark, briefcase, checkmark_circle, circle_filled, clock, dismiss_circle, document_multiple, document_table, flag, flash, gauge, gift, hourglass_half, layout_row_two, lightbulb, lock_closed, mic, pause_circle, people_team, person_feedback, plug_disconnected, rocket, steps, subtract, table, text_bullet_list_square, warning, zoom_in, zoom_out.
* The Attention Center command uses `warning` and Maximize uses `maximize`; every icon name referenced anywhere (registry, work-type definitions) must exist in the set, and an unknown work-type `icon` falls back to its kind icon (`mail` / `chat` / `list`). A build-time test fails on any unresolved icon name.
* Text glyphs used as status marks: ⚑ ⏳ ❓ ★ ⤳ ▶ ⛨ ✕ ⏸ ◐ ⑂ ↻ ✓ 📌 ⚡ ◷ ❄ ⏱ ● ⟳ ⊘ ✉ 💬 🔔 🔕 🤖 🎤. Brand mark: the "SH" monogram tile (§2.3) at 18 px (48 px in About). File-type icons in the folder manager are drawn with `--ft-*`.

### 4.11 Terminal palettes
| Token | pwsh / default (Campbell) | HC |
|---|---|---|
| background / foreground (pwsh) | `#0C0C0C` / `#CCCCCC` | `#000000` / `#FFFFFF` |
| background / foreground (Windows PowerShell) | `#012456` / `#EEEDF0` | `#000000` / `#FFFFFF` |
| cursor / selection | `#FFFFFF` / `#FFFFFF40` | `#FFFF00` / `#FFFF0040` |
| black, red, green, yellow | `#0C0C0C #C50F1F #13A10E #C19C00` | `#000000 #FF8A8A #5CF25C #FFFF00` |
| blue, magenta, cyan, white | `#0037DA #881798 #3A96DD #CCCCCC` | `#8EB4FF #FF9CFF #8EE3FF #FFFFFF` |
| bright black, red, green, yellow | `#767676 #E74856 #16C60C #F9F1A5` | `#C8C8C8 #FFB3B3 #A6FFA6 #FFFF99` |
| bright blue, magenta, cyan, white | `#3B78FF #B4009E #61D6D6 #F2F2F2` | `#B3CCFF #FFC4FF #B8F0FF #FFFFFF` |
| Terminal Chat highlight `--termchat-hl` | `#B58900` | `#FFFF00` |

Terminals follow the shell's Windows default scheme, not the app theme (HC gets the HC palette).

### 4.12 Syntax highlight palette (`--hl-*`; no stock highlight.js theme)
| Token | Classic/Light | Dark | HC |
|---|---|---|---|
| keyword | `#0000ff` | `#569cd6` | `#8ee3ff` |
| string | `#a31515` | `#ce9178` | `#ffb347` |
| number | `#087a50` | `#b5cea8` | `#5cf25c` |
| comment | `#007a00` | `#6a9955` | `#d6d6d6` |
| type | `#21718a` | `#4ec9b0` | `#8ee3ff` |
| function | `#795e26` | `#dcdcaa` | `#ffff00` |
| variable | `#001080` | `#9cdcfe` | `#ffffff` |
| attr | `#0451a5` | `#9cdcfe` | `#8ee3ff` |
| xattr | `#d00000` | `#9cdcfe` | `#8ee3ff` |
| tag | `#800000` | `#569cd6` | `#8ee3ff` |
| regexp | `#811f3f` | `#d16969` | `#ff8a8a` |
| template | `#af00db` | `#c586c0` | `#ffa066` |
| addition | `#087a50` | `#b5cea8` | `#5cf25c` |
| deletion | `#a31515` | `#ce9178` | `#ff8a8a` |
| punct | `#5c5f66` | `#8c8c8c` | `#d6d6d6` |

(VS Code Light+ / Dark+ inspired.)

---

## 5. Component catalogue

Format per component: **Purpose** · **Anatomy** · **States** · **Interactions** · **A11y**. Sizes and colours already given in §2-§4 are not repeated.

### 5.1 App shell
* Purpose: root. Shows a fatal screen or the grid (Ribbon, setup banner, panes + splitters, status bar); mounts dialogs after the status bar.
* States: **fatal** "Simple Harness could not reach its backend" (h2) + ErrorCard (engine-did-not-start: Try again, Copy diagnostics, Open log folder); normal; with banner.
* Interactions: global keydown (§7) that ignores keys typed in `input, select, textarea, [contenteditable]` unless the binding says otherwise.
* A11y: two `.sr-only` live regions (polite, assertive) for the announcer (§8 item 8).

### 5.2 Ribbon (QAT, tabs, body, File menu)
* States: full / simplified (≤600 px tall or chosen) / collapsed (Ctrl+F1); per-button disabled (`--disabled-opacity`), toggled (`.on`, `aria-pressed`); Updates highlighted when newer.
* Interactions: tab click switches body; clicking a tab while collapsed expands; Alt+F opens File; Esc closes File; outside click closes via catcher.
* A11y: tabs row `role=navigation` "Ribbon tabs" with roving focus ←/→ Home End; File `role=menu`/`menuitem`; icon-only QAT buttons have `aria-label`; every tooltip includes the shortcut.

### 5.3 LeftNav (left pane)
* Anatomy: rail | full pane (Needs attention, mode switch, search, scroll body with sections). §2.7.
* States: Sessions / Work mode; rail; drawer; per section collapsed/expanded, loading ("reading <work type label>…", ⟳ "…"), error (Unavailable/Error tag + Retry, 45 % grayscale stale body), empty (dim italic hints: "no live sessions", "pick a status", "no conversations watched: choose…", "No items." (list), "No mail in the last N days." (email), My items "single items: Add…, or 📌 in the right pane"), filtered (headers with 0 counts).
* Interactions: click row = open; hover ▶/📌 (sessions) or ＋/▶ (work); right-click row menu; right-click header = interval menu; drag rows into the composer; drag-reorder pinned; Enter on header toggles; Esc in search clears.
* A11y: mode switch `role=tablist`; `.scroll` uses roving focus over rows; rows are focusable buttons; section headers toggle with Enter; `data-pane="left"`.

### 5.4 Section header
* Anatomy: chevron 12 · icon · name · count · (unread pill) · ⟳ age button · (⊘ tag) · (HelpLink ?).
* States: open/closed, reading, joined ("still reading…"), stale, unavailable, error, current (accent tint + inset bar).
* A11y: refresh button `aria-label` "Refresh <section>, read <ago>" style; tooltip shows next refresh.

### 5.5 Session row / work row
* States: idle, live (orange glow dot), working (green pulse), waiting (orbit), question (ask dot pulse), failed (✕), selected, pinned, unread (email, conversations), triaged (55 %), bound "n new", read-only live.
* Interactions: §2.7.6. Hover reveals actions (opacity, not animated).
* A11y: whole row focusable; pills have `title`; status conveyed by glyph as well as colour (forced-colours rule).

### 5.6 Rail
* 40 px column: expand, ⚑ with count badge, Sessions group icons, Work group icons; current group highlighted; down source icon tooltip ": unavailable". `data-testid="rail-<sec>"`.

### 5.7 Tab strip (Conversation host)
* Anatomy: tabs, `+`, spacer, `⌄` All-tabs menu (340 px, `role=menu`), `⤢`.
* States per tab: active, hover, working/waiting/cancelled/failed/question icons, unread dot, `new`, `term`, `view`, pinned, dragging.
* Interactions: click, middle-click? (not specified; do not add), double-click rename, right-click menu, drag (5 px threshold), wheel scroll, Ctrl+Tab / Ctrl+1..9 / Ctrl+Shift+PgUp/PgDn / Ctrl+Q / Ctrl+Shift+T.
* A11y: `role=tablist` roving focus; close buttons labelled "Close <title>"; the last 5 visited chat views stay mounted (keep-alive) for instant switching.

### 5.8 Session header (`.convhead`)
* §2.8.2. States: running (Stop shown), live (LIVE · read-only), pending permission (status text), bound to a work item or a conversation ("n new"), tab-view override.

### 5.9 Conversation body (ConvBody)
* Item kinds: user, user (steer), assistant (streaming / final / narration), steps group, tool, tool group, note, error note, ask record, shell block, permission note, head note "⋯ Earlier part of this turn not loaded".
* States: loading first chunk, large session (Load earlier), streaming, working (typing indicator), waiting on sub-agents (countdown), stalled (warning line), cancelled (Continue), failed (ErrorCard + retry line), empty.
* Interactions: link click (§6.17), message hover actions (Copy, Read aloud, Send to…), code block Copy and drag grip, drag text/items out to the composer, steps click opens the Steps tab, Find (Ctrl+F).
* A11y: transcript is **never** a live region; outcomes are announced by the announcer instead; details/summary elements keyboard-toggle.

### 5.10 Composer
* §2.8.5. States: new draft, starting, idle send, running (Queue/Steer), answering, permission pending placeholder, read-only, bang (`!` PowerShell; badge + **Run ▶**), dropping, red-context, compact-ask, switch-ask, first-turn error, listening (🎤 toggled).
* Interactions: Enter / Shift+Enter / Ctrl+Enter / Ctrl held / ↑↓ history / Esc / Esc Esc / Ctrl+Space or `/` / Tab between question targets / paste image / drop files / Shift+drop.
* A11y: textarea `aria-label="Message to Copilot"`; selects have visible caption labels; grip `role=separator` horizontal with label.

### 5.11 Commands menu (slash picker)
* Opens above the composer (`.picker`, 8 px radius, `0 10px 30px` shadow, z 55) on `/` in an empty box or Ctrl+Space.
* Rows: `/agent` "Run this session's next turns as a custom agent" · `/agents` "Open the Custom agents view" · `/skill` "Insert "Use the `<skill>` skill: "" (Ctrl+Enter opens the skill's terminal) · `/skills` "Open the Skills view". `/agent` and `/skill` open a second list (Esc goes back).
* A11y: `role=dialog`, rows `role=button`, ↑↓ Enter Esc.

### 5.12 AskCard — §3.15. States: waiting (live "waiting <dur>"), with timeout countdown, multiple (target outline), fallback (read-only), answered/skipped (removed; transcript ask record "No answer"). Keys Alt+R, Alt+S, 1/2/a/b + Enter, Tab.
### 5.13 PermissionCard — §3.16. States: busy (buttons disabled while answering), several requests (oldest shown first). Keys Alt+O / Alt+S / Alt+D, active tab only, Alt only (no other modifier); Alt+S goes to a pending question first.
### 5.14 ErrorCard — §3.18. Kinds error/warning/unknown; compact; details open/closed; busy (buttons disabled while an action runs).

### 5.15 QueueStrip
* Anatomy: optional held banner "⏸ Queued prompts are paused: this session's context is at the red line." + [Compact] [Hand off] [Send anyway]; head "≡ Queued prompts (n) · run in order (FIFO) after the current turn" (or "· paused") + **Clear all** ("Remove every queued prompt (Undo in the toast)"); numbered rows `1`, `2` with text (ellipsis, full text tooltip), Edit ✎, Move up ↑ (disabled first), Move down ↓, Remove ×. `--panel` box, top border, max 180 px tall, scroll.
* States: hidden when empty; held; editing a row (textarea; Enter saves, Esc cancels, Shift+Enter newline).
* A11y: buttons labelled "Edit queued prompt N", "Move queued prompt N up", etc.

### 5.16 SteerStrip
* Anatomy: head "→ **Steer waiting**" + status ("for N running sub-agents (names) · in the agent's inbox: it checks about every 90 s…", "· sending…", "for the current step (<tool> · <dur>)", "· goes out now", "· not sent (<why>): Interrupt now retries"); buttons **Interrupt now** and **Cancel** ("Drop this steer"); editable textarea (`aria-label="Steer message"`, 2 rows).
* Confirm state: warning text ("N background agents will be lost; their finished reports will be recovered." on Classic / "This cancels N running sub-agents." on ACP) + **Interrupt anyway** (danger) + **Keep waiting**.

### 5.17 SubAgentsChip
* Chip: "⑂ Sub-agents N running · M done · K stopped · J failed" (zero parts omitted) + "✉ n" inbox badge; Simple: plain "N helpers" (+ "· K failed").
* Popover (`role=dialog` "Sub-agents"): rows with ⟳ running / ✓ done / ✗ failed / ⚠ cancelled / ⊘ stopped, "handle · name", elapsed, latest step, expandable recent steps ("No steps recorded yet"); running rows offer **Ask for status** and **Ask to stop** (cooperative); "Waiting in the inbox: …" line. Open sub-agents first, then the last 8 finished.

### 5.18 RelayPill
* States/labels: running "name · running 2h13m · last event 1 min ago" (or "no event yet"); stalled (amber) "name · Stalled · no event for X"; finished (green) "name · Finished"; exited (red) "name · Exited: <error|unknown error>" + Resume. Lineage pill "↖ <parent>" ("Launched by"). Tooltip: relay session id, status file last line, click behaviour (open read-only while running).

### 5.19 CtxGauge and cache chip
* Ring (tabs): small circular progress, colour `--ok` < 60 %, `--warn` ≥ 60 %, `--err` ≥ 85 %. Percent (lists): "⚡41%". Tooltip: tokens / window, "estimate" note when the window size is not measured, top 5 tool results. Cache chip (Power): `⏱m:ss` warm countdown, `❄cold`, `●` active; tooltip includes cold-rewrite cost ("Cold rewrites in this session: X of Y requests, N tokens, P% of its cost (N credits)").
* CtxActions: [Compact] [Hand off] (+ [Send anyway] when prompts are held).

### 5.20 ActivityIcon
* idle: hidden · working: spinner · waiting: orbit dot + `⏳n` · cancelled: red ⚠. Sizes 12–16.

### 5.21 ArtifactPane (right pane), LiveSteps, HelpPane, FolderView, EmailBody, Transcript, ItemSummary
* §2.9, §3.20. Artifact states: empty, loading, error, preview cut at 2 MB, embedded web (hidden during overlays/zoom), locked to the item URL, "The user guide is the Help tab" / "Live steps are the Steps tab" for stale kinds.
* Download menu by kind: url → Page as PDF; item → Page as PDF (when it has an item URL) and/or Item summary `.md`; file → the file or folder as `.zip`; email → **Save as text** (`.txt`: headers and text body; no `.eml`, the contract has no MIME source, 04 §7.3) and each attachment; transcript → **Save transcript** (`.txt`); list row → `.json` (the normalised item).
* A11y: tab bar `role=tablist`, panels `role=tabpanel`; folder rows Enter opens; `.fmmenu` `role=menu`.

### 5.22 Palette — §3.2. A11y `role=listbox`/`option`, `aria-activedescendant` style selection, Esc closes.
### 5.23 AttentionCenter — §3.3. Filter group `role=group` "Show"; Ctrl+J / Ctrl+Shift+J step through items; Enter runs the focused item's action; focus-trapped.

### 5.24 Status bar items — §2.10. Each item is a button; account menu `role=menu` (240 px popover above the bar, z 120).

### 5.25 Toasts
* Bottom-right stack (right 14, bottom 30), max 440 px (560 multi-line), 5 px radius, shadow, 4 px left border by kind: info = accent, ok = success, warn = warning, error = danger.
* Anatomy: bold title line · dim second line · optional action links (underlined: **Open**, **Undo**, **Retry**, **Resume**, **Resume work…**, **Ask**, **Update now…**) · × close.
* Durations used: 3–5 s info/ok, 6–9 s warn/error, 10 s undo, 12 s question, 15 s relay exited, 20 s failed sub-agent / watch match, 60 s retry offer.
* A11y: toasts are announced through the announcer (not by being live regions themselves).

### 5.26 Modal, ConfirmModal / PromptModal, Hint card, Start here, What's new, Profile dialog, Update dialog, Send to, Automations, Settings, Connectors editor, Add work type, Conversations picker, Skills hub, Doctor, Accounts, Setup wizard, Uninstall — §3.
* **Uninstall view** (`harness.exe --uninstall`, 640×520): destination, ☐ "Also delete my Simple Harness settings and history (~\.simple-harness)" (off), ☐ "Also remove my connector secrets from Windows Credential Manager" (off), three bullet lines, note that Simple Harness is closed first; [Cancel] [Uninstall]; running log; done "Simple Harness was uninstalled…"; failed ErrorCard with Retry / "Close Simple Harness and retry" and "Open folder"; afterwards only [Close].

### 5.27 Term (glossary term)
* First use in a view: underlined text, `tabindex=0`, `aria-description` = definition, tooltip on hover/focus; later uses plain.

### 5.28 HelpLink
* Small "?" link next to section headers, settings pages and connectors; `aria-label` "Help: <topic>"; opens the Help tab at the anchor.

### 5.29 ClearX
* × inside a search box, shown only with text, `onmousedown` preventDefault (keeps focus), Esc clears (capture).

### 5.30 TabPin
* 📌 toggle on session tabs; visible on hover or when pinned.

### 5.31 TerminalButton ("Console ▾")
* Split button (main part + ▾ arrow "More console choices"). Big variant (ribbon): click = PowerShell in the project folder; menu **PowerShell** · **Copilot CLI (new)**. Header variant: click = resume this session in a terminal (`copilot --resume <id>`; disabled without a session); menu **PowerShell here** · **Copilot CLI (new)** · **Copilot CLI: resume this session** · **Open in external window** (tooltip "copilot --resume in a separate console window, outside Simple Harness"). `role=menu`.

### 5.32 Terminal + TermChat — §3.19. Terminal states: running, exited (note), fallback warning, find open. TermChat: collapsed/expanded, empty, working, watch panel.

---

## 6. Interaction and flow specs

### 6.0 Master state machine of a session tab
```
         newSession()                 Start ▶ / Enter / auto-send
 (none) ───────────► DRAFT (tab key new-…) ───────────────────► STARTING ("Starting…", ACP ≈8 s)
                         ▲                                         │ 'start'
                         │ first turn failed, no reply:            ▼
                         └─ draft restored + error banner ◄──── RUNNING ◄──────────────┐
                                                                 │ │ │                 │ queued item / Classic steer restart
           ┌─────────── Enter while running → QUEUED(n) ◄────────┘ │ └─ ask / permission → AWAITING ANSWER
           │                                                      │ 'end'
           ▼                                                      ▼
   next queued item ◄── IDLE (exit 0: finished, unread if not looked at)
                        FAILED (exit≠0, not by user: ErrorCard, Retry offer if transient)
                        STOPPED (by user: no failure, queue kept)
                        CANCELLED (sub-agents cut at the CLI 10-min idle cut-off → auto-continue ≤2 → RUNNING, else red Continue)
   context ≥85 % at turn end → queue HELD (Compact / Hand off / Send anyway)
   session locked by another process → READ-ONLY composer
```

### 6.1 Turn lifecycle indicators (one table to implement consistently)
| State | Tab | Left row | Header / conversation | Status bar | Attention |
|---|---|---|---|---|---|
| idle | no icon | grey dot | nothing | not counted | none |
| starting (draft) | draft title | – | button "Starting…" disabled | – | – |
| working | spinner | green pulsing dot (`workglow`) | ■ Stop; "Copilot is working…"; steps "⟳ Working · N steps" | "● N running" (green dot) | Running ▸ `◐ Turn` "Working" [Stop] |
| waiting on sub-agents | orbit + `⏳n` | orbit icon | amber wait line + countdown to cut-off; sub-agents chip "N running" | "⏳ waiting on N agent(s)" (Power) | `◐ Turn` "Waiting on N sub-agent(s)"; `⑂ Sub-agents` [Open] |
| question | ❓ pulse | `?` ask dot (`askpulse`) | AskCard; composer "Answer…" amber | "**1 question**" | Needs you ▸ `? Question` [Answer]; left Needs attention row; OS toast if unfocused; 12 s warn toast |
| permission | (working) | – | PermissionCard; title status "Waiting for your permission"; placeholder "Answer the permission card first, or type to steer…" | "**1 permission**" | `⛨ Permission` [Review]; OS toast if unfocused |
| stalled (running, no event ≥10 min) | spinner | – | "⚠ No activity for N min" (shown from 5 min) | counted as running | `⏸ Stalled` "No output for <ago>" [Stop] |
| failed | red ✕ | ✕ | ErrorCard + retry line | "1 failed" | `✕ Failed` [Retry] or [Open]; toast "✕ <title>: the turn failed" if not the active tab |
| cancelled (cut-off) | red ⚠ | ⚠ | "⚠ cancelled (the CLI ended the turn)" + red **Continue** | – | `⏸ Stalled` |
| stopped by user | none | grey | note; toast "Turn stopped (queued prompts kept)" | – | none (no failure, no notification) |
| finished unread | unread dot | bold/unread | – | – | `✓ Finished` [Open] (until looked at); toast "✓ <title> finished" (5 s) if not active; OS toast if unfocused and bell on |
| read-only (live elsewhere) | – | "In use elsewhere" pill | LIVE · read-only badge; orange `.ro` composer line | – | – |

Clearing: looking at a tab clears its failed/finished flags and unread. A question stays until answered/skipped; a permission until resolved.

### 6.2 App boot and first run
1. `harness.exe` starts; backend decides the root view: **setup** (wizard), **uninstall**, or **main**. Switches: `--setup [--step welcome|check|connectors|signin]`, `--uninstall`, `--install`, `--doctor`, `harness.exe <folder>` / `harness.exe .`.
2. Main: window hidden → splash (About card) → load config, global, workspace, work-type definitions (invalid ones are skipped with a warning toast "Work type <id> was skipped: its definition is not valid." and an Error row in Settings ▸ Connectors) → subscribe to backend events → restore tabs (session tabs only; drafts only if the user typed beyond the pre-filled startup text; right pane collapsed) → zoom → show window.
3. In the background: sign-in status, models, presets, one first read of each open work-type section (sections with no timer read only when opened); **after an in-place update**: toast "Updated from x to y. Running the Doctor." and open the Doctor; otherwise run the Doctor quietly: a failing core check → setup banner (unless "Not now" for this version) and, if "Open the Doctor at launch…" is on, the Doctor view + warning toast. Daily: accounts cache refresh; update check if `updateUrl` is set and the last one is >24 h old ("Update now…" toast when newer).
4. At window ready: **What's new** if this is the first start after an upgrade (and not yet seen), **else** up to **3 hint cards** (unseen first) unless hints are off or 20 sessions have been started here.
5. Centre with no tab: **Start here** checklist (until hidden) or the welcome text. Work mode with no work types shows the empty state of §2.7.5.
6. Fresh install defaults: Simple layout, Classic theme, 100 % zoom, Comfortable density, Full ribbon, Animations On, default permissions Allow all, Classic engine, questions on (30 min), notifications on.

```mermaid
flowchart LR
  A[harness.exe] --> B{mode}
  B -->|setup| W[Setup wizard: Welcome, Location, Check, Install, Connectors, Sign in, Finish] --> L[Launch Simple Harness]
  B -->|main| S[Splash] --> R[Restore window] --> D{Doctor core OK?}
  D -->|no| BN[Setup banner + Doctor view]
  D -->|yes| H{upgraded and not seen?}
  BN --> H
  H -->|yes| WN[What's new]
  H -->|no| HC[3 hint cards]
  R --> SH[Empty Home: Start here]
```

### 6.3 Open a project folder (window = folder)
1. File ▸ Open project folder… (or Home ▸ Open folder…, Start here, palette).
2. Type a full path or Browse… (starts at the parent of the current root; picking opens at once) or pick a Recent entry.
3. Open → toast "Opening X… (an already-open project folder is brought forward)". A missing folder is created; each project folder has exactly one window with its own tabs, layout and automations.
4. Caption becomes `<folder> - Simple Harness`; status bar shows `📁 <folder>`.
* Default project folder (used when started with no folder and no recent): Settings ▸ Project folder ▸ Change… / Default (`~\SimpleHarness-home\Default`).

### 6.4 Start a new session
1. Ctrl+N (or `+`, New session, ▶ on a row/card). A draft tab opens and becomes active; folder = default new-session folder (if it exists) else the window's project folder; permissions = default; model = default (Auto); engine Default; startup text pre-filled from Instructions.
2. If the category has **auto-send** and there is startup text: toast "Auto-sending the <cat> startup prompt (Simple Harness instructions)" and send at once.
3. User edits folder/name/chips/prompt/selectors. Picking **Scoped** with a non-ACP engine switches the draft to ACP with toast "Scoped runs on the ACP engine only, so this session starts on ACP".
4. **Start ▶** (Enter): button → "Starting…" (disabled, double-start guard). On success the draft tab is replaced in place by the session tab (same position), active.
5. Closing the draft tab during the ≈8 s ACP start: the first turn still runs; the warm process ends after it.
6. **First-turn failure** (exit≠0, not steered, no reply): the draft returns with the last 3 stderr lines in the banner "The session didn't start: …", toast "The new session didn't start: … Your settings are back in the form." (9 s).
7. Work item start (▶ on any work-type row, a conversation, or a My items row): see §6.33. Git repo ▶ starts in the repo folder itself.

### 6.5 Open / resume a session
1. Click a left row, a tab, a palette `@` result, a search hit, a notification, an Attention row, or Ctrl+Shift+T (last of 10 closed tabs).
2. Tab opens/activates; history loads from the tail (6 MB default; 25 MB / whole in Settings ▸ Advanced); newest 50 items paint first.
3. There is no explicit resume: the next prompt resumes the session. **Console ▾ ▸ Copilot CLI: resume this session** (or the header Console button itself) opens `copilot --resume <id>` in a terminal tab.
4. Large sessions: "Large session: showing the most recent part only." + **Load earlier** (keeps scroll anchor).
5. Session in use elsewhere → read-only composer + link "Open another terminal on it".
6. Close: × / Ctrl+Q / tab menu. Running → confirm modal (§3.27) "The turn keeps running and its output is here when you open the session again." Closing an ACP tab ends its warm process after the running turn.

### 6.6 Send, queue, steer, stop
**Send** (idle): Enter → prompt + attached chips ("Context items attached by the user" block with #1…) → `send_prompt`; box and chips clear. Error → toast (8 s), text kept.

**Queue** (running): Enter → item queued (FIFO). QueueStrip appears. Edit/move/remove/Clear all; removals and Clear all show **Undo** (10 s). Turn end starts the next item. At red context after a turn the queue is **held** (banner + CtxActions; toast "context N%. Queued prompts paused (Compact, Hand off or Send anyway)").

**Steer** (running, no question pending): hold Ctrl → button reads **Steer ⤳**; Ctrl+Enter or Ctrl+click → SteerStrip "Steer waiting".
```
HELD ──(sub-agents running)──► POSTED to the agent's inbox ("checks about every 90 s")
HELD ──(tool boundary, no sub-agents)──► SENDING ──► DELIVERED
      Classic: toast "Steer sent: the turn restarts with your correction after step N"
      ACP: toast "Steer sent" (turn carries on)
SENDING ──error──► FAILED ("not sent (…): Interrupt now retries")
turn ends first ──► sent as the next prompt (toast "The turn ended before the steer went out: it was sent as the next prompt")
agent picked it from the inbox ──► toast "Steer delivered: the agent picked it up from its inbox"
Cancel ──► dropped (withdrawn from the inbox)
Interrupt now ──(sub-agents)──► confirm ("N background agents will be lost; their finished reports will be recovered." | "This cancels N running sub-agents.") [Interrupt anyway] [Keep waiting]
```
A second steer is appended to the held one; edits re-post after 600 ms idle.

**Stop**: entry points = header **■ Stop**, QAT Stop, Home ▸ Turn ▸ Stop, Attention Center [Stop], palette "Stop the turn", and **Esc Esc** in an empty prompt box with nothing open. **Every entry point behaves the same:** with no sub-agents running it stops at once; with sub-agents running it first shows the confirm modal (§3.27) "Stop the turn?" body "N sub-agent(s) still running (names) will be cancelled too." [Cancel] [Stop] (Cancel focused). Toast "Turn stopped (queued prompts kept)" or "Nothing running". A stopped turn is not a failure. On Classic, lost sub-agent reports are added to the next prompt (toast "N sub-agent report(s) from the stopped process added to the prompt").

**Bang**: `!cmd` runs PowerShell in the session folder without the model; output shows as a shell block (Stop/Remove, 64 KB cap). `\!` or a leading space sends a prompt starting with `!`.

### 6.7 Question card flow
```
agent runs harness-ask → card appears (+ assertive announcement, 12 s warn toast, OS toast if unfocused, Auto-read)
  ├ click a choice / Enter on it / type "2" or "b" + Enter / Alt+R (★, not destructive) → answer sent; card removed
  ├ type free text + Enter → answer; Ctrl+Enter instead sends a normal prompt
  ├ Skip / Alt+S → agent gets "NO ANSWER: …" and proceeds on a stated assumption
  ├ timeout (default 30 min, card shows "goes ahead on an assumption in …") → NO ANSWER
  ├ agent re-polls (STILL WAITING / --wait): same card stays, never a duplicate
  └ Simple Harness closed with "Let them finish" → NO ANSWER "Simple Harness was closed…" (Restart keeps questions)
```
Multiple cards: oldest is the target; Tab/Shift+Tab or the "Answering: … (i of n)" button changes target. Steering is disabled while any question is pending.

### 6.8 Permission card flow (Scoped on ACP only)
1. Agent wants a command not in the always-allowed set (Get- cmdlets, Test-Path, Select-String, cd, ls, cat, git status/log/diff/show, `python -m <skill> --help`; `git push` always asks).
2. Card appears; assertive announcement "Permission needed in …"; OS toast if unfocused; header "Waiting for your permission"; Attention `⛨ Permission`.
3. **Allow once** (Alt+O) · **Allow this exact command for this session** (Alt+S) · **Deny** (Alt+D, ends the turn). Optional ☐ "Always allow commands starting with `<prefix>`" (toast "Commands starting with X now run without asking"; managed in Settings ▸ Sessions & models ▸ Always-allowed commands).
4. Transcript note: "✓ Allowed once" / "✓ Allowed for this session" / "✕ Denied" / "✕ Denied after N min, nobody answered" / "✕ Not answered, the Copilot process ended" / "✕ Not answered, the turn was stopped".
5. Only **unattended** cards time out (default 2 min, 1–60); a card in an open tab waits for you.

### 6.9 Sub-agents chip and inbox
* Chip counts update live; popover rows per agent. **Ask for status** / **Ask to stop** post `@<name> what is your status?` / `@<name> stop now and report what you have` to the main agent's inbox (toast "Queued in the agent's inbox: it relays it at its next check"); nothing is killed. Unpicked messages are withdrawn at turn end with toast "The turn ended before the agent relayed …: withdrawn".
* Failed sub-agent: toast (20 s) "<name> failed (…)… not recovered by the CLI; files it changed may remain" with **Resume work…** (puts a hand-off prompt in the box; never auto-sent).
* Cut-off: when the CLI ends an idle turn (~10 min) with sub-agents open, the app auto-continues up to 2 times, then toast "Auto-continue stopped; use Continue" and a red **Continue** in the conversation.

### 6.10 Relays (detached sessions)
Agent registers a relay → relay pill in the header (running) → states running / stalled (10 min no event, amber) / finished (green, ok toast 6 s) / exited (red, error toast 15 s with **Resume**). Attention Center `→ Relay` [Open relay] (opens read-only while running). Notify setting (Settings ▸ Agents & automation ▸ Relays): "Inbox + prompt" (default: inbox if the launching turn is busy or open elsewhere, else a follow-up prompt) / "Inbox" / "Off".

### 6.11 Context gauge → compact / hand-off
```
pct < 60 % green ─► ≥ 60 % amber ─► ≥ 85 % red
red: composer line "⚠ This session's context is nearly full…" [Compact] [Hand off]
     queued, automation and chain prompts pause (held); typed prompts still go through
Compact → /compact runs (no new turn); refused while running or live elsewhere
Hand off → toast "writing a hand-off summary…" → summary turn → new draft "<title> (cont.)" right after the old tab
          with a chip "Hand-off summary from <title>" → auto-started → queue, automations and chains move over
          → toast 'Handed off to "…" with N queued prompt(s)'; failure toast "…failed, nothing was moved"
leaving red → paused automations resume (note "resumed: …")
```
**Cache chip and compact-first** (Power): after a turn the chip counts down (Claude 5 min, GPT 30 min) then shows `❄cold`. Sending to a cold session above the threshold (default 200k tokens; Settings: Ask / Auto / Off) shows "⏱ Cache expired, Nk context: compact first?" [Compact and send] [Send as is] [Settings…] (Auto: toast and compact first). Switching model/effort on a warm session asks "⚠ Switching to X rewrites ~Nk tokens (~N credits)." [Switch] [Cancel].

### 6.12 Work item → session (item folders)
Row click → Artifacts tab shows the item ("Opened from Work ▸ <section>"; §6.32). **＋** → chip in the active session ("Already attached" if duplicate; refused with a toast if no session is active or the active one is read-only). **▶** → §6.33 with the work type's startup prompt (from its definition; default "Look at {kind} {item}: {title} and tell me what it needs from me."). Drag a row into the composer = chip (Shift = text reference). Item folders: `<project>\<typeId>-<slug>` for every work type (Git repo uses the repo folder).

### 6.13 Automations
* **Create**: Automate ▸ Automations → fill Name (optional), Prompt, Repeat, Send to, Max runs, Stop when reply matches → live preview "<label>. Next runs: a, b, c" or red error → **Add** (toast "Automation added: <name>") or **Add and run now**. First run is one full interval away. Validation messages: §9.4.
* **Run**: every 15 s the app checks due automations. Existing-session target: skipped silently while that session runs (tries next tick); at red context → run recorded "skipped: context at X% (Compact or Hand off resumes it)", automation paused (note "paused: …"). New-session target: a new session `<name> · MM/DD HH:MM` is started in the folder (not opened as a tab). Runs are unattended (Classic engine except Scoped; questions get NO ANSWER at once).
* **Run now** (▶ or Attention [Run now]): busy target → toast "<name>: <title> is busy; the run starts when its turn ends".
* **History** (last 20, newest first): "✓ finished", "failed: …", "skipped: …", "result unknown: …", "(catch-up for N missed)", "(Run now)", "· <session title>", [Open] jumps to the run in its session.
* **Stop conditions**: max runs reached (note ", max runs reached"), no next run, reply matches regex (toast "Repeat stopped: …").
* **Catch-up**: on start, an enabled automation that was due while Simple Harness was closed runs **once** now (note "N run(s) missed while Simple Harness was closed: runs once now"); a run that was in flight becomes "result unknown: Simple Harness closed before the run finished".
* **Pause all / Resume all** (Automate ▸ Control): toasts "Paused N repeat(s), M chain(s)" / "Automations resumed".
* **Delete**: × → removed + Undo toast (10 s). Edit keeps history ("Automation saved: <name>").

### 6.14 Chains and Send to
* **Chain**: "When A finishes a turn (exit 0), prompt B" with template `Session "{{from}}" just replied:\n\n{{reply}}\n\nContinue from there.`; optional "once". Toast "Chain: A → B". Needs two different open sessions ("Pick two different sessions"). Home ▸ Chain to another session… opens the Automations dialog on the Chain part. Chains move to the new session on hand-off.
* **Send to**: §3.5.

### 6.15 Artifacts and links
1. A turn's links/files/work-item citations (`item:<typeId>/<itemId>`) are linkified and collected as the turn's artifacts (📎 "N artifacts" on the prompt).
2. When a turn finishes, the newest artifact replaces the view unless **Keep this open** is ticked; if the Artifacts tab is not visible a dot appears (tab and collapsed edge). The pane never opens itself.
3. Clicking any classified link (http, file, `item:` citation) opens it in the Artifacts tab (http in the embedded browser; `item:` resolves through the work type's `get` verb, 04 §7, and shows "This item is no longer available." when `get` fails or the type is gone). Unclassified links → link offer dialog. Right-click → link menu.
4. Relative paths become links only after the file is confirmed to exist in the session folder (re-checked after 30 s).

### 6.16 Terminal and Terminal Chat
1. Ribbon Console (click) / Console ▾ ▸ PowerShell / Copilot CLI (new) (project folder), header Console ▾ ▸ PowerShell here / Copilot CLI: resume this session / Open in external window, folder menu "Open terminal here", `/skill` Ctrl+Enter (skill terminal). A terminal tab opens (`term` chip), 120×30 start, PowerShell.
2. Terminal keys: Ctrl+C copy (no selection: ^C), Ctrl+V / right-click paste, Ctrl+Shift+F find, Ctrl+L clear, Ctrl+Tab / Ctrl+Shift+PgUp/PgDn / Alt+1..4 still work.
3. Terminal Chat: Ctrl+Shift+A (or button) asks about the selection, else the last 200 lines (setting 10–5000), plus folder/shell and last command chips. The first question creates a session `Terminal · <folder>` (default newest Sonnet, medium effort). Replies' PowerShell blocks get **Insert** / **Run**.
4. Shell and skill terminals (with their chat link and strip height) are restored at the next start (max 20; no scrollback); copilot/resume terminals are not. Row menu "Reopen with terminal" reopens a Terminal Chat session with its shell.

### 6.17 Find and search
* **Ctrl+F**: find bar in the conversation, searches inside collapsed steps/tool output, highlights all (find colours), "3 / 17", Enter / Shift+Enter, Esc closes; "loaded part only" when truncated.
* **Search conversations**: Enter in the Sessions filter, palette `?`, or the Search conversations view. Results grouped per session (best first, 5 hits each, "+N more"); filters date (any time, 24 h, 7, 30, 90 days), folder, who (you/agent); click opens the session at that turn and highlights terms.

### 6.18 Settings search
Type in "Search settings (for example: permissions, zoom, connectors)": the page list stays, the page area shows every page's matching groups as result sections; work types match by label and id; Esc clears. Palette `#` jumps straight to a field (opens Settings on that page, scrolls and focuses it; hidden-in-Simple fields reveal).

### 6.19 Palette
Ctrl+K toggles. Type to filter; prefixes narrow. Enter runs the command / opens the session / jumps to the setting / opens the transcript hit; Ctrl+Enter opens sessions/transcripts in a new tab. Esc closes.

### 6.20 Profiles import / export
* Export: File ▸ Export profile… → Save As (default `simple-harness-profile.json`) → toast. Contains instructions (global + per category), triage labels, Report issue link (optional), default filters and the **work-type definitions without secrets** (secret *names* only). Never sessions, secrets, folders or tokens.
* Import: File ▸ Import profile… (or the wizard's Connectors step) → pick `.json` → validation (refusals toast and change nothing: invalid JSON, wrong format, newer version, text >20000 chars, empty/long triage labels (>60), bad URL, invalid work-type definition (04 §2)) → diff dialog (§3.12) → Apply → toast "Profile applied: <name>." → if imported work types declare secrets that are missing and the box was ticked, Settings ▸ Accounts opens at the first missing secret.
* The app ships one neutral example profile with no work types.

### 6.21 Update
Only when `updateUrl` is set. Toast or Help ▸ "Update <ver>" → dialog → **Update now** → download / verify SHA-256 (required) / unzip / install (progress) → **Restart now** or **Later**. A mismatch or a missing checksum deletes the download ("Update did not verify"). After restart: "Updated from x to y. Running the Doctor."

### 6.22 Doctor / Fix
Help ▸ Doctor (or banner Finish setup → wizard at Check). Rows with ✓/!/✕/○/i; Fix buttons per row (Get Python (link) when a work type or skill needs it, Open Accounts, Re-check ACP handshake, Use Classic engine, per work type Test / Add secret… / Sign in… / Edit work type…, links); after each fix the check re-runs; **Re-check**. Setup banner disappears when core is green; work-type rows never raise it.

### 6.23 Accounts
Settings ▸ Accounts (or status-bar account menu ▸ Accounts…, credits click, File ▸ Sign in…, File ▸ Connector secrets…). Copilot CLI: browser or device-code sign-in (code shown large with Copy/Open link; Cancel). A turn failing with "Sign-in expired" offers **Sign in again**, which opens Accounts and starts the device code. Connector secrets: Paste… / Replace… → masked input → Save (stores, clears the field, runs Test) → fingerprint row; Remove → Undo toast; Test → the type's `health` verb (04 §5) with the secret injected (04 §6). A section showing "⊘ Needs a secret" links here with that row focused.

### 6.24 Settings pages (fields to build)
| Page | Groups and fields |
|---|---|
| General | **Layout** (Simple / Power radios with one-line descriptions) · **New sessions**: Default folder (+ Browse, **Use the project folder**; placeholder "(this window's project folder: …)"), Favorite folders list (empty "No favorites yet.") · **Start-up**: ☑ Open the Doctor at launch when a core check fails · **Notifications**: ☑ Question, ☑ Failed, ☑ Finished (OS toast + taskbar flash when Simple Harness is not in front), ☑ New work items (one OS toast per work type per refresh, per each type's **Notify me**; 04 §7.7), ☐ Flash the taskbar for new work items · **Hints**: ☑ Show hints at startup, [Reset seen hints], [Show hints now] |
| Appearance | **Theme** swatches · **Size**: Zoom (80–175 %), Density (Comfortable / Compact) · **Animations**: Follow Windows / On / Off · **Ribbon**: radios "Full (large buttons, group captions)" / "Simplified (one line)" + ☐ "Collapse the ribbon to its tabs (Ctrl+F1)" · **Terminal Chat**: lines sent when nothing is selected (200) |
| Sessions & models | **Defaults for new sessions**: Permissions radios (Allow all "Recommended" / Scoped / Read only), model, effort, context · Always-allowed commands (read-only built-in list, saved prefixes with ×, deny rules) · ▸ **Engine and the rule text sent to the model**: ☑ Engine rule, ☑ Recover from network errors, rule text (read-only), Session engine (Classic / ACP), Warm ACP processes at most (8; 1–64), Warm now N [End all] · **Models** list [Refresh now] · ▸ **Context window and compaction**: cache compaction (Ask / Auto / Off, threshold k tokens 200), context-window table per model (Default / Long; editable; Reset; Power) |
| Agents & automation | Sub-agent model defaults table · **Questions**: ☑ Allow agents to ask me questions, Wait for an answer (30 min, 1–1440), Number the choices (1. / 1) / a. / a) / none), ▸ Rule texts · **Permission requests nobody answers** (2 min, 1–60) · **Automations** counts [Open Automations…] · **Relays**: when a relay ends (Inbox + prompt / Inbox / Off) |
| Connectors | **Work types** list and editor (§3.28) · [Add work type…] [Import profile…] · **Git repo roots** (one per line, [Add folder]) · **My items**: Rows shown (5/10/15/20/30/50) · **Triage labels**: five text boxes (defaults Done · Not mine · No action needed · Ignore · Clear) · Default filters [Reset to built-in defaults] |
| Skills | [Open the Skills hub…] |
| Instructions | editor: tabs Global + one per category: **Blank session**, **Git repo**, **My items**, then **one per configured work type** (label, definition order) (dot when filled, "auto" tag); Standing and Startup boxes; token buttons `{item} {title} {url} {kind} {type} {folder} {workspace} {date} {time} {login}` plus `{field.<name>}` for each field the work type maps; ☐ Replace global entirely (standing and startup); ☐ Auto-send the startup prompt (hands-off start; it runs with the composer's permissions); [Restore this tab] [Restore all] (a work-type tab restores to its definition's `startupPrompt` / `standingInstructions`); Global tab: **Insert recommended rules** (inserts the optional Python-first scripting rule text into the empty global standing box); live preview (category select on Global, real left-pane items); "How this works" panel |
| Project folder | Default project folder [Change…] [Default] · This window: name, path, [Go to the project folder] [Open project folder…] |
| Accounts | Accounts component (§3.9): Copilot CLI card + Connector secrets list |
| Advanced | **Configuration**: row "config.json" (mono dim path + [Open]), row "App home" (mono dim path `~\.simple-harness` + [Reveal]), hint "config.json is read at start-up; hand edits apply on the next launch." · **Updates**: Update URL (empty = off; hint "A GitHub-releases-compatible URL. Releases must carry a SHA-256 checksum.") · **Conversation history**: "History loaded when opening a session" select (6 MB (the most recent part) / 25 MB / Whole session) · **Work caches**: "Cached mail and chat messages: <size> in <n> work types" [Clear work caches] (app confirm modal "Clear the cached items of every work type?" body "They are read again from the source when you open them." [Cancel] [Clear]; toast "Cleared all work caches.") · **Diagnostics**: Doctor [Open the Doctor…] "Copilot CLI, sign-in, ACP, work types" · **Connector logs**: [Open the connector log folder] (logs are redacted, 04 §6) |

### 6.25 Close with running turns
Window × / File ▸ Exit / QAT Exit / Restart (after update) → if no turns run, close at once; else dialog §3.23. **Let them finish**: Classic turns continue headless, pending questions get NO ANSWER ("Simple Harness was closed, so nobody can answer; the turn keeps running"); queued prompts do not start. **Stop them**: Classic turns cancelled. ACP turns always end. **Cancel** / Esc keeps the window. Running connector reads are cancelled on close.

### 6.26 Error card recovery
Failed turn → ErrorCard classified by the catalogue (§9.5) with actions (Sign in again, Retry the turn, Compact the conversation, Permissions settings, Open the Doctor, Open the Skills hub, Copy details…). Transient errors (429/5xx/network) also get a 60 s error toast with **Retry** (Settings "Recover from network errors" on). Connector errors appear inline in the section (compact card, §9.5 connector rows) with Read again / Edit work type… / Add secret… / Sign in… as the error requires. Unknown errors: grey "Something went wrong · Not a known error" with Retry (turn) + Copy details.

### 6.27 Undo toasts
10 s **Undo** for: Clear queue, remove one queued prompt, delete automation, delete chain, remove a work type, remove a connector secret, clear a triage mark. Nothing else uses Undo (tabs use Reopen closed tab, Ctrl+Shift+T, last 10).

### 6.28 Notifications
* In-app toasts (§5.25) for outcomes in non-active tabs and background events.
* OS (Windows) toast + taskbar flash **only when Simple Harness is not in front**, for: questions ("Question: <title>" / question text), permissions ("Permission: <title>" / command), turn end ("<title> finished" / first reply line or "Open it to read the reply"; "<title>: the turn failed" / error line or "Open it to see why"), new work items (one toast per work type per refresh: one item = its title / its sender or subtitle; several = "N new items in <type label>" / "Latest: <title>"; button **Open**; never body, preview or message text; 04 §7.7). Gated by Settings ▸ General ▸ Notifications (new work items also by each type's **Notify me**); the per-tab bell overrides "Finished" only. Never for user stops. Clicking a session's OS toast focuses that tab; clicking a work-item toast (or its **Open**) brings Simple Harness to the front, switches to Work mode, opens that section and shows the item (the newest, when several) in the right pane.
* New work items: the first read after start-up (or after the type is added or changed) is a baseline and never notifies; triaged and noise items and your own messages never notify; at most one toast per type per 5 minutes (later items are combined into one "N new items in <type label>" toast when the window ends, if still unseen); Windows Focus Assist / Do Not Disturb applies as for any app; taskbar flash only with ☑ Flash the taskbar for new work items. Work types that can notify keep reading while the window is minimised. The Attention Center lists unseen new items under **Work** whether or not toasts are on (§3.3).
* Per-tab bell toggle toasts "<title>: a Windows notification when this turn finishes (when Simple Harness is not in front)" / "…no notification when this turn finishes".

### 6.29 Left-pane refresh
Each section refreshes on its interval (Live 10 s; Started here and History 30 s; Git repos 30 min; each work type its definition's `refreshMinutes`, overridable per window by the header's interval menu; My items and any work type with `refreshMinutes: 0` have **no timer**: no interval is ever scheduled for them), on ⟳, on F5 (all, bypassing caches), and when first opened. Read budget: 10 s for session sections; for a work type its definition's `budgetSeconds` (default 90, max 600), the same number the UI shows in the "timed out after N s" text and the backend enforces (one source of truth, 04 §6.1); the UI's own guard waits that budget + 5 s; My items lists are definitions too and use their own `budgetSeconds`. Single-flight per section (a second ⟳ joins the running read: "still reading…"). Failures back off 1, 2, 5, 15 min; outage/recovery announced once per source.

### 6.30 Configure a work type
```
Settings ▸ Connectors (or File ▸ Add work type…, palette "Add work type…", wizard Connectors step, empty Work pane button)
  └ [Add work type…] → §3.29 Kind → Source → Secrets → Test (health + 1 page, preview) → Show → Review (trust)
        Save → definition stored with its approval (04 §2, §8.4), secrets already stored (04 §8.2) → Work mode opens on the new section → first read
        toast "Added <label>."
  └ [Edit] → §3.28 editor → change → [Test] → [Save] (invalid: inline errors, Save disabled)
        changes to refresh/budget apply at once; a changed source re-reads the section
  └ ⋯ Clear cache → confirm modal → the type's cached messages deleted → toast "Cleared the cache of <label>."
  └ ⋯ Remove… → confirm modal → section, timer and cached items removed (triage ledger entries kept 30 days) → Undo toast (10 s)
  └ drag ⋮⋮ → order saved → Work pane and rail re-order at once
```
Import profile adds or replaces work types the same way (diff first, §3.12). Disabling a work type hides its section and stops its timer without deleting triage marks.

### 6.31 Read and refresh work items
1. Trigger: section opened (first time this window), its timer, ⟳, ⚙ Refresh, F5, or a successful Test.
2. Header shows `…`; rows stay (stale) while reading. The backend calls `list` (04 §5) with `--since` from the email window or the last read, inside the budget (04 §6).
3. Success: rows replace the old ones (same order rules: email by time, messages by last activity, lists in provider order unless the definition sets a sort field), count updates, `⟳ now`. Unread markers come from the provider (`unread`) for email and from the seen watermark for conversations. Items not in the previous read feed the new-item rules (§6.28, 04 §6.14); email and messaging results are written to the work cache (04 §6.8.2).
4. Partial result (`messages`: some conversations timed out): rows that read are shown, failing ones keep their last rows with ⚠; after 3 failed reads in a row a conversation shows "⚠ unreadable" + **Stop watching**.
5. Failure: header tag + compact ErrorCard (§9.5 connector rows); body dims to 45 % grayscale; backoff 1, 2, 5, 15 min; the status bar "⚡ N source(s) down" counts the type. After a restart an email or messaging section with a failing source shows its cached rows (dimmed; header tooltip "Cached <M/D h:mm>").
6. Never: marking anything read at the source, writing to the source, or running a verb that is not declared.

### 6.32 Open an item
* Click a row (or Enter) → right pane Artifacts tab opens (a user action opens a collapsed pane) with origin "Opened from Work ▸ <section>".
* Renderer by kind: `email` → email viewer (§3.20; shown at once from the work cache when present, `get` fetched lazily and kept in memory for 120 s and on disk in the work cache, 04 §6.8); `messages` → conversation transcript (§3.20; `messages --last 50`), the seen watermark moves to the newest message; `list` → item body (§2.9): Summary (key/value of mapped fields, plus `get` detail when the type has `get`) and, with an item URL, Page (embedded web view; `lockPaneToItemUrl` and `hideSiteChromeCss` apply).
* Clicking an `item:<typeId>/<itemId>` link in a conversation does the same through `get`.
* `get` failure: with a cached copy, the copy stays and the header shows "Cached <M/D h:mm>"; without one, the pane shows a compact ErrorCard (§9.5) with **Read again**; the row stays.

### 6.33 Start a session from an item
1. ▶ on a row, **▶ Start session** in the item pane, or drag the row onto `+`.
2. If a session started here for the same item exists → confirm modal "A session for <key or title> already exists." [Start a new one] [Continue it] (Continue it = primary; opens that tab).
3. Else: create the item folder `<project>\<typeId>-<slug>` (template from the definition's `itemFolder`, 04 §2), write the item snapshot `item.json` into it when the definition's `writeItemSnapshot` is on (default; 04 §7.6: fields, email headers and text body, a conversation's transcript text, attachment names only; overwritten at each ▶), open a draft (§3.1): folder = the item folder, name = §3.1 naming rule, chip `#1 <type label> <key or title>`, Instructions line = Global + the work type's category, startup text = the work type's startup prompt with tokens filled (`{item} {title} {url} {kind} {type} {folder} {workspace} {date} {time} {login}`, `{field.<name>}`, `{link}`; 04 §7.8).
4. Auto-send if the category has auto-send; else the user presses **Start ▶**.
5. The session is tagged with the work type (Sessions type chip) and, for `messages`, bound to the conversation (§6.35).

### 6.34 Triage a work item
```
Email viewer / item Summary → Triage box (dashed outline; solid success outline once triaged)
  [Done] [Not mine] [No action needed] [Ignore]   [Clear]      (labels from the profile)
  click a label → local ledger entry {typeId, itemId, label, time} → row dims to 55 %, tag "✓ <label>"
                → toast "Marked: <label>" (Undo 10 s)
  Clear → entry removed → toast "Mark cleared"
  row right-click ▸ Triage ▸ <label> / Clear does the same without opening the item
Section chip "Triaged" (off by default) hides triaged rows; on = shows them dimmed
Noise (email only): Mark as noise / Not noise → per-message override in the local ledger (rules stay in the definition) → noise rows hidden unless the "Noise" chip is on; Apply noise rules clears the override
```
Triage never writes to the source. Ledger `~\.simple-harness\triage-ledger.json` (04 §7.5): entries for items not seen in any read for 90 days are pruned at start; entries of a removed work type are kept 30 days.

### 6.35 Bound messaging session ("n new")
* A session started from a conversation (§6.33) is **bound** to it. Each refresh of that work type compares the conversation's newest message with the session's watermark.
* New messages → header chip **"n new"** (accent outline pill) beside the conversation button; left row pill `n new`. The chip itself raises neither an Attention Center row nor an OS notification; new messages in watched conversations are announced separately by the work type's **Notify me** (§6.28, 04 §7.7), unchanged by binding.
* Click **n new** → inserts a chip `#k <conversation> (n new messages)` into the composer with those messages as context (not sent); the watermark moves to the newest message; the chip disappears. Click the conversation button → transcript in the right pane (also moves the watermark).
* Unbinding: the conversation is no longer watched or the work type is removed → the chip disappears and the button shows the conversation title struck through with tooltip "No longer watched".

### 6.36 First run (with Connectors)
```
Setup wizard: Welcome → Location → Check (Copilot CLI ≥ 1.0.80 required) → Install
   → Connectors: [Import a profile…] / [Add work type…] / [Skip]
   → Sign in (Copilot CLI): browser or device code / [Skip for now]
   → Finish: default permissions, layout (Simple preselected), ☑ Launch
First window: Simple layout, Sessions mode, Start here checklist (7 items incl. "Add a work type")
   Work mode: Git repos (if roots set), My items, configured work types;
              no work types → empty state "No work types yet. Add one in Settings ▸ Connectors or import a profile."
Doctor runs quietly; failing work types show on their headers and Doctor rows, never the setup banner
```

### 6.37 Backup state (File ▸ Backup state…)
A small modal comes before the save dialog: "Back up Simple Harness settings and state" with ☐ **Include work caches** (off; hint "Cached mail and chat messages. They stay encrypted and can be read only by you on this computer.") and [Cancel] [Back up…]; **Back up…** opens the save dialog (default `~\harness-backup-<stamp>.zip`). Without the tick, `cache\work\` is left out (01 BAK-01, 03 §9.9).

---

## 7. Keyboard map and command registry

### 7.1 Complete keyboard map
Build the Help ▸ Keyboard shortcuts view from this one source table; every row appears in the view, including **Alt+F** (File menu) and **Ctrl+Shift+A** (Terminal Chat).

| Group | Keys | Action |
|---|---|---|
| Help | F1 | the user guide in the right pane (Help tab); inside an ErrorCard: that error's guide entry |
| Help | Ctrl+/ | Keyboard shortcuts view (works in the prompt box too) |
| Window | Alt+F | File menu (not in a terminal or modal); Esc closes |
| Window | F5 | refresh all sections (sessions, Git repos, My items and every work type), bypassing caches |
| Window | Ctrl+K | open / close the palette (Go to…) |
| Window | Ctrl+F | find in the open conversation, tool output included (Enter / Shift+Enter next / previous) |
| Window | Ctrl+N | new session |
| Window | Ctrl+Tab / Ctrl+Shift+Tab | next / previous tab |
| Window | Ctrl+1..8 / Ctrl+9 | tab 1–8 / last tab (number row or numpad) |
| Window | Ctrl+Q | close the current tab (a running turn asks first; the app stays open) |
| Window | Ctrl+J / Ctrl+Shift+J | Attention Center, then next / previous item that needs you |
| Window | F6 / Shift+F6 | next / previous pane |
| Window | Ctrl+Shift+PgUp / PgDn | move the tab left / right |
| Window | Ctrl+Shift+T | reopen the last closed tab |
| Window | Ctrl+, | Settings |
| Window | Ctrl+L | caret to the prompt box (not in a terminal) |
| Window | Ctrl+Shift+P | change the permissions of this session (focuses the Permissions select) |
| Window | Esc | close palette, Attention Center, Automations, Send to, Open project folder, About, link offer/menu, drawers; close dialog with running turns = Cancel; in a filter with text: clear it (caret stays) |
| Layout | Ctrl+B | collapse / expand the left pane (drawer when narrow) |
| Layout | Ctrl+Alt+B | show / hide the right pane |
| Layout | Ctrl+Shift+M | maximize / restore the conversation |
| Layout | Ctrl+F1 | collapse / expand the ribbon |
| Layout | Alt+1 / 2 / 3 / 4 | centre only / left+centre+right / left+centre / centre+right (same key within 5 s restores) |
| Layout | Alt+` / Alt+Shift+` | next / previous layout |
| Layout | Ctrl+= / Ctrl+- / Ctrl+0 | zoom in / out / 100 % |
| Prompt box | Enter | send (turn running: queue) |
| Prompt box | Shift+Enter | new line |
| Prompt box | Ctrl+Enter | turn running: steer; question pending: send a normal prompt |
| Prompt box | Ctrl (held) | turn running: Queue ▶ becomes Steer ⤳ |
| Prompt box | Ctrl+Space or `/` | Commands menu (`/` as the first character of an empty box) |
| Prompt box | ↑ / ↓ | this session's prompt history (caret on first / last line) |
| Prompt box | Esc | return from history to your draft |
| Prompt box | Esc Esc | stop the running turn (within 1 s, empty box, nothing else open; asks first when sub-agents run, like every Stop) |
| Prompt box | Tab / Shift+Tab | with several questions: next / previous question target |
| Prompt box | Shift while dropping | plain-text reference instead of a chip; Explorer files insert `@path` |
| Questions | Alt+R | take the ★ recommended choice (never a destructive one) |
| Questions | Alt+S | skip the question |
| Questions | Enter | send the text as the answer |
| Questions | 1, 2, … or a, b, … then Enter | pick that choice |
| Permission card | Alt+O / Alt+S / Alt+D | allow once / allow this exact command for the session / deny (Alt+S goes to a pending question first) |
| Menus, lists, dialogs | ↑ / ↓, Enter, Esc | Commands menu (in /skill, Ctrl+Enter opens the skill's terminal; Esc goes back), palette, folder suggestions |
| Menus, lists, dialogs | Ctrl+Enter | palette: open session/transcript in a new tab |
| Menus, lists, dialogs | Enter / Esc | queue item edit: save / cancel |
| Menus, lists, dialogs | Enter | Add-to-My-items, Open-project-folder path, Settings fields: save / open; focused row, tab or section header: open / toggle |
| Menus, lists, dialogs | Enter / Esc | confirm and prompt modals (§3.27): primary / Cancel; Add work type dialog: Next / Cancel |
| Menus, lists, dialogs | ←/→, ↑/↓, Home, End | roving focus in tab bars and lists |
| Setup wizard | Alt+B; Enter | Back; Finish (on the Finish step) |
| Tab strip | wheel; drag; Esc | scroll; move a tab; cancel the drag |
| Terminal | Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+Shift+PgUp/PgDn, Alt+1..4 / Alt+` | still window keys |
| Terminal | Ctrl+C | copy selection (none: ^C to the program) |
| Terminal | Ctrl+V or right-click | paste (right-click with a selection copies) |
| Terminal | Ctrl+Shift+F | find in the terminal |
| Terminal | Ctrl+L | clear the screen |
| Terminal | Ctrl+Shift+A | Terminal Chat: ask about the selection (or the last lines) |

### 7.2 Command registry (single source for ribbon, File menu, palette, menus, shortcuts)
Entry shape: `{id, label, short?, icon?, group, keys?, title?, words?, palette?, enabled?, visible?, run}`. Tooltip = title or label + " (keys)". A disabled or invisible command is not offered in the palette. "Simple" column: ✓ visible in Simple; P = Power only (or in use); palette always reaches it.

| id | Label (short) | Icon | Keys | Ribbon / menu location | Palette | Enabled / visible | Simple |
|---|---|---|---|---|---|---|---|
| help.getting | Getting started | rocket | | Help ▸ Help | ✓ | | ✓ |
| help.guide | User guide | document | F1 | Help ▸ Help | ✓ | | ✓ |
| help.shortcuts | Keyboard shortcuts | keyboard | Ctrl+/ | Help ▸ Help; status bar ⌨ | ✓ | | ✓ |
| help.hints | Hints… | sparkle | | Help ▸ Help | ✓ | | ✓ |
| help.start | Start here | checkmark | | palette only (+ empty Home) | ✓ | | ✓ |
| help.about | About Simple Harness | info | | Help ▸ About; File | ✓ | | ✓ |
| help.doctor | Doctor | shield | | Help ▸ Help; File (Doctor…) | ✓ | | ✓ |
| help.updates | Check for updates (Updates) | arrow_down | | Help ▸ Help ("Update <ver>") | ✓ | | ✓ |
| help.whatsnew | What's new | gift | | Help ▸ Help | ✓ | | ✓ |
| help.report | Report issue | ticket_diagonal | | Help ▸ Help | ✓ | visible only with a profile `reportIssueUrl` | ✓ |
| file.importProfile | Import profile… | arrow_import | | File | ✓ | | ✓ |
| file.exportProfile | Export profile… | arrow_export | | File | ✓ | | ✓ |
| view.simple | Simple layout (Simple) | text_bullet_list_square | | View ▸ Layout | ✓ | enabled when not Simple | ✓ |
| view.power | Power layout (Power) | apps | | View ▸ Layout | ✓ | enabled when not Power | ✓ |
| view.theme.classic/.light/.dark/.hc | Theme: Classic / Light / Dark / High contrast | color | | View ▸ Theme | ✓ | current theme disabled | ✓ |
| win.refresh | Refresh all (Refresh) | arrow_sync | F5 | Home ▸ Refresh | ✓ | | ✓ |
| win.palette | Go to… | search | Ctrl+K | QAT; Home ▸ Find | – | | ✓ |
| win.find | Find in the conversation | search | Ctrl+F | | ✓ | a session is active | ✓ |
| win.new | New session | add | Ctrl+N | QAT; Home ▸ New; File; tab `+` | ✓ | | ✓ |
| win.nextTab | Next tab | | Ctrl+Tab / Ctrl+Shift+Tab | | – | | ✓ |
| win.tabN | Go to tab N | | Ctrl+1..8 / Ctrl+9 | | – | | ✓ |
| win.closeTab | Close tab | dismiss | Ctrl+Q | Session ▸ Session; tab menu | ✓ | a tab is active | ✓ |
| win.attention | Attention Center | warning | Ctrl+J / Ctrl+Shift+J | status-bar entry | ✓ | | ✓ |
| win.nextAttention | Next session that needs you | | Ctrl+J | | ✓ | | ✓ |
| win.prevAttention | Previous session that needs you | | Ctrl+Shift+J | | ✓ | | ✓ |
| win.panes | Next pane | | F6 / Shift+F6 | | – | | ✓ |
| win.moveTab | Move the tab | | Ctrl+Shift+PgUp / PgDn | | – | | ✓ |
| win.reopen | Reopen closed tab | arrow_undo | Ctrl+Shift+T | Session ▸ Session | ✓ | | ✓ |
| win.settings | Settings | settings | Ctrl+, | QAT; File (Settings…) | ✓ | | ✓ |
| win.composer | Go to the prompt box | | Ctrl+L | | – | | ✓ |
| win.esc | Close | | Esc | | – | | ✓ |
| win.stop | Stop the turn | stop | Esc Esc | QAT; Home ▸ Turn; header; Attention | ✓ | a turn is running | ✓ |
| lay.left | Left pane | panel_left | Ctrl+B | View ▸ Panes | ✓ | | ✓ |
| lay.right | Right pane | panel_right | Ctrl+Alt+B | View ▸ Panes | ✓ | | ✓ |
| lay.max | Maximize the conversation | maximize | Ctrl+Shift+M | tab strip ⤢ | ✓ | | ✓ |
| lay.ribbon | Collapse the ribbon | chevron_down | Ctrl+F1 | Settings ▸ Appearance | ✓ | | ✓ |
| lay.layouts | Layouts | | Alt+1 / 2 / 3 / 4 | | – | | ✓ |
| lay.cycle | Next layout | | Alt+` / Alt+Shift+` | | – | | ✓ |
| lay.zoom | Zoom in | | Ctrl+= / Ctrl+- | View ▸ Zoom | ✓ | | ✓ |
| lay.zoomOut | Zoom out | | | View ▸ Zoom | ✓ | | ✓ |
| lay.zoom100 | Zoom to 100% | | Ctrl+0 | status-bar zoom | ✓ | | ✓ |
| lay.reset | Reset layout | layout_column_three | | View ▸ Panes | ✓ | left 300, right 480, both shown | ✓ |
| file.openFolder | Open project folder… (registry short "New root…" is unused: the ribbon overrides it to **Open folder…**) | window_new | | Home ▸ New; File | ✓ | | ✓ |
| file.reveal | Go to the project folder (Explorer) | folder_open | | Home ▸ Open; File; status-bar folder | ✓ | | ✓ |
| file.backup | Backup state… | arrow_download | | File | ✓ | | ✓ |
| file.restore | Restore state… | arrow_upload | | File | ✓ | | ✓ |
| file.skills | Skills | puzzle_piece | | Home ▸ Library | ✓ | | ✓ |
| file.agents | Custom agents (Agents) | bot | | Home ▸ Library | ✓ | | P |
| file.exit | Exit | sign_out | | QAT; File | ✓ | | ✓ |
| sess.permissions | Change permissions for this session… | shield | Ctrl+Shift+P | Session ▸ Permissions | ✓ | a tab is active | ✓ |
| sess.rename | Rename session… (Rename) | rename | | Session ▸ Session; row/tab menu | ✓ | a tab is active | ✓ |
| sess.pin | Pin or unpin the session (Pin / Unpin) | pin | | Session ▸ Session | ✓ | a session is active | ✓ |
| sess.copyId | Copy session ID (Copy ID) | copy | | Session ▸ Session | ✓ | a session is active | ✓ |
| sess.clearQueue | Clear queue (Clear queue (n)) | delete | | Home ▸ Turn | ✓ | queue not empty | ✓ |
| auto.open | Automations | calendar_clock | | Automate ▸ Automations | ✓ | | P |
| auto.chain | Chain to another session… | flow | | Home ▸ Share | ✓ | | P |
| auto.pause | Pause all automations (Pause all) | pause | | Automate ▸ Control | ✓ | | P |
| auto.resume | Resume all automations (Resume all) | play | | Automate ▸ Control | ✓ | | P |
| acct.accounts | Accounts | person_circle | | status-bar account menu | ✓ | | ✓ |
| acct.signin | Sign in to GitHub… | person_circle | | File (Sign in…); account menu | ✓ | visible when signed out | ✓ |
| acct.another | Sign in another account… | person_circle | | File; account menu | ✓ | visible when signed in | ✓ |
| acct.signout | Sign out… | sign_out | | File; account menu | – | visible when signed in | ✓ |
| acct.secrets | Connector secrets… | key | | File; Settings ▸ Accounts | ✓ | | ✓ |
| work.addType | Add work type… | plug_connected | | File; Settings ▸ Connectors; empty Work pane | ✓ | | ✓ |
| work.connectors | Connectors settings | plug_connected | | Settings ▸ Connectors | ✓ | | ✓ |
| work.refresh.<typeId> | Refresh <work type label> | arrow_sync | | section header ⟳ / ⚙ | ✓ | one per work type | ✓ |
| work.open.<typeId> | Work: <work type label> | (its icon) | | rail; Work mode | ✓ | one per work type | ✓ (P when not `visibleInSimple`) |
| work.test.<typeId> | Test <work type label> | plug_connected | | section ⚙; Connectors list | ✓ | one per work type | P |

Ribbon-only controls without registry ids: Send to…, Console ▾, Session ▸ Permissions toggles + model select, Theme gallery, Show options, Zoom select, Auto-read, File ▸ Copy conversation as Markdown, Recent project folders.

---

## 8. Accessibility requirements

1. **Contrast**: ≥ 4.5:1 for all text pairs in Classic, Light and Dark; ≥ 7:1 in High contrast; placeholders use `--text-dim` at full opacity; small coloured text on tints uses `*-on-tint`. Add an automated token-contrast test.
2. **Forced colours**: map tokens to system colours (§4.3); every state conveyed by colour also has an outline, underline or glyph.
3. **Focus model**: one visible 2 px focus ring (3 px yellow in HC); never remove outlines. Every interactive element reachable by keyboard. Icon-only buttons have `aria-label`; tooltips repeat the label + shortcut.
4. **Regions and F6**: `data-pane` regions left, centre, right, attention (status bar is a `footer` landmark "Status bar"). F6 / Shift+F6 cycle visible regions and restore each region's last focus.
5. **Roving tabindex** (one tab stop, arrows inside, Home/End): ribbon tabs, tab strip, right-pane tabs, left mode switch, list bodies, Skills hub tabs, Attention filters.
6. **Roles**: splitters `separator` (labelled, oriented); tab bars `tablist/tab/tabpanel`; palette `listbox/option`; menus `menu/menuitem`; dialogs `dialog` + `aria-modal`; discard bar `alertdialog`; Start here progress `progressbar`; ErrorCard `group` labelled by its title (not `alert`); status lines `status`.
7. **Modals**: focus trap (initial focus: `initial` selector, `[autofocus]`, else first focusable), Tab/Shift+Tab wrap, Esc closes, focus returns to the opener. Drawers close on Esc and scrim click.
8. **Screen-reader announcer**: two visually hidden live regions (polite, assertive). Announce **outcomes only**: toasts, a turn finished (polite) or failed (assertive), a question waiting (assertive), a permission needed (assertive), a connector down/up, setup and update milestones. The transcript is never a live region. Rate-limit to **one announcement per 2 s**, coalescing queued messages with assertive parts first.
9. **Motion**: honour the Animations setting and `prefers-reduced-motion` under Follow Windows; HC disables fading pulses.
10. **Text size**: zoom 80–175 % via Ctrl+=/−/0; no text under 11 px at 100 %; chrome stays legible (counter-zoomed).
11. **Glossary terms**: first use focusable with `aria-description`.
12. **Hover-only affordances** must also appear on focus (row actions, message actions, code tools, tab pin/close).
13. **Destructive guards**: keyboard shortcuts never pick destructive question choices; confirmations for turn-killing actions use the app modal (§3.27), never a browser dialog; a confirm for a destructive verb opens with focus on Cancel.
14. **Secrets**: masked inputs (`type=password`, `autocomplete=off`), never echoed into the accessibility tree; fingerprints are read as "length N, fingerprint xxxx".

---

## 9. Microcopy appendix (strings a rebuild must match)

### 9.1 Chrome
* Brand: "Simple Harness" (QAT brand text, About title) · short form "Harness" (source tag and live pill only) · caption "<folder> - Simple Harness" · About "Simple Harness v<ver>". The "SH" monogram is a graphic, never text.
* Ribbon tabs: File · Home · Session · Automate · View · Help. Group captions: Refresh · New · Find · Turn · Share · Open · Library · Permissions (next turns) · Session · Automations · Control · Theme · Show · Panes · Zoom · Speech · Layout · Help · About.
* File menu headings: "RECENT PROJECT FOLDERS", "COPILOT CLI ACCOUNT: <login>" / "…: not signed in". File menu rows include "Add work type…", "Connector secrets…", "About Simple Harness".
* Setup banner buttons: "Finish setup", "Not now".
* Status bar: "📁 <folder>", "■ Stop reading", "● N running · N question(s) · N permission(s) · N failed", "Nothing running", "⏳ waiting on N agent(s)", "⚡ N source(s) down", "◔ Context N%", "⚠ Signed out", "Credits: 264k / 300k", "Credits: unlimited", "Credits: ?", "⌨", "100%".
* Left pane: "Needs attention", "next Ctrl+J", "Sessions", "Work", "Filter sessions… (Enter: search conversations)", "Filter work items…", "⌕ Search conversations for '<q>'", "Pinned", "Live", "Started here", "History", "Git repos", "My items", "<work type label>", "Load 100 more…", "no live sessions", "In use elsewhere", "Harness", "Terminal", "n new", "⊘ Unavailable", "⊘ Error", "⊘ Needs a secret", "⊘ Sign-in needed", "Retry", "Add secret…", "Sign in…", "reading <work type label>…", "Today", "Yesterday", "Earlier", "still reading…", "Triaged", "CC'd", "Read", "Noise", "All", "Unread", "Chats", "Channels", "Meetings", "Choose the conversations to watch", "⚠ unreadable", "Stop watching", "Reads when you open it, and on ⟳, ⚙ Refresh or F5. No timer.", "No work types yet. Add one in Settings ▸ Connectors or import a profile.", "Add work type…", "Import profile…", "Edit work type…", "Test connection", "Rows shown".
* Right pane: "Artifacts", "Steps", "Help", "Keep this open", "Opened from Work ▸ <section>", "turn N · <title>", "Locked to <item key or title>", "Summary", "Page", "Pin under My items", "Show all N steps", "Turn finished", "User guide", "Features", "Contents", "Work type: <label>", "Draft · not sent", "Show images", "Showing the last 50 messages", "Load 50 more", "new since you last looked", "Some messages could not be read (timed out).", "▶ Start session", "This item is no longer available.", "Cached <M/D h:mm>".
* Triage box: "Done", "Not mine", "No action needed", "Ignore", "Clear" (defaults; profile may relabel); noise row "Not noise", "Mark as noise", "Apply noise rules".
* Tab menu: "Rename…", "Close", "Close others", "Pin", "Unpin", "Reopen with terminal".
* Rows shown (everywhere a row count is chosen): 5 · 10 · 15 · 20 · 30 · 50.
* Connectors: "Connectors", "Work types bring items into the Work pane. Each one is a hook you configure here.", "Work type", "Kind", "Source", "Refresh", "Simple", "Health", "Edit", "Test", "Duplicate", "Export definition…", "Disable", "Enable", "Remove…", "‹ All work types", "Edit work type: <label>", "Save", "Test result:", "Preview", "Lock the pane to the item URL", "Hide site chrome (CSS)", "Manage in Accounts…", "Declare secret", "Drag ⋮⋮ to reorder: the Work pane shows sections in this order.", "Clear cache", "Notify me", "Off", "New unread items", "All new items", "Only when", "Keep for offline reading", "Cache size limit".
* Add work type: "Add work type", "Kind", "Source", "Secrets", "Test", "Show", "Review", "What should this work type bring in?", "Custom email", "Custom text messaging", "Custom list via web URL", "Custom list via CLI", "From a skill…", "Any command…", "Find it for me", "Use a secret", "None", "Secret in a header", "My browser sign-in", "Run test", "Save without testing", "Back to Source", "Show in the Simple layout", "Lock the pane to the item's page", "Hide site navigation (CSS)", "I trust this program to run on my computer.", "I trust this address to be read with my sign-in.", "Discard this work type?", "Needs review", "Review…", "Approve and enable", "Keep disabled", "Secrets reach a command only as environment variables (SH_SECRET_<NAME>).", "A program on this computer", "A web address", "Base address", "Common headers", "Requests", "List mail", "Open a message", "Download an attachment", "Check connection", "Conversations", "Messages", "Directory", "Photo", "Extra headers", "Response", "File", "JSON with a base64 file", "Rows path", "Object path", "Time format", "Field mapping", "Use these", "No unread field: no message will show as unread.".
* Accounts: "Copilot CLI", "Signed in as <login>", "Sign in with browser", "Use a device code", "Connector secrets", "Secrets your work types need. Stored in Windows Credential Manager; only a fingerprint is ever shown.", "Paste…", "Replace…", "Remove", "Test", "missing", "stored, not tested", "rejected at the last test", "tested <date>", "Unused secrets", "No work type declares a secret.".
* Attention Center (work items): "Work", "NEW WORK ITEMS", "● New", "N new items", "Open".
* Settings ▸ General ▸ Notifications: "New work items", "Flash the taskbar for new work items". Settings ▸ Advanced: "Work caches", "Clear work caches". Backup: "Include work caches".
* Confirm / prompt modal: primary verbs "Stop", "Uninstall", "Remove", "Discard", "Rename", "Clear", "Continue it", "Start a new one"; "Cancel"; "Don't ask again".

### 9.2 Composer and conversation
* Placeholders: "Message Copilot…", "First prompt for the new session…", "Answer…", "Answer the permission card first, or type to steer…".
* Captions: "Permissions", "Model", "Effort", "Context", "Engine". Options: "Allow all", "Scoped (asks)", "Scoped (ACP engine)", "Read only", "Auto (default)", "Unchanged", "More models", "Model default", "Long", "Default", "Default engine", "⚡ ACP", "◷ Classic".
* Buttons: "Send ▶", "Start ▶", "Starting…", "Queue ▶", "Steer ⤳", "Answer ▶", "Run ▶"; hints "Ctrl ⤳", "Stop turn Esc Esc", "Answering: <summary> (i of n)".
* Drop: "Drop to attach as a chip · hold Shift to insert as text (files: an @path)", "Drop to insert as text (files: an @path at the caret)".
* Banners: "⚠ This session's context is nearly full. A prompt you send still goes through; consider", "⏱ Cache expired, Nk context: compact first?" ("Compact and send", "Send as is", "Settings…"), "⚠ Switching to X rewrites ~Nk tokens (~N credits)." ("Switch", "Cancel"), "The session didn't start: …", "This session is in use elsewhere (a terminal, VS Code or another Simple Harness window)…", "Open another terminal on it".
* Queue: "Queued prompts", "run in order (FIFO) after the current turn", "paused", "Clear all", "⏸ Queued prompts are paused: this session's context is at the red line.", "Compact", "Hand off", "Send anyway".
* Steer: "Steer waiting", "· sending…", "· goes out now", "in the agent's inbox: it checks about every 90 s", "Interrupt now", "Interrupt anyway", "Keep waiting", "Cancel".
* Conversation: "You · 13:02", "You (steer)", "Copilot · 13:02 · <model>", "Sub-agent · <name>", "Working · N steps", "· N errors", "Copilot is working…", "⚠ No activity for N min", "⚠ cancelled (the CLI ended the turn)", "Continue", "context compacted", "Large session: showing the most recent part only.", "Load earlier", "⋯ Earlier part of this turn not loaded", "turn N · M items", "N artifacts", "No matches", "loaded part only".
* Header: "Waiting for your permission", "LIVE · read-only", "Stop", "🔔 Notify when done: on", "🔕 Notify when done", "tab view", "n new", "<conversation title>", "<work type label>", "No longer watched", "Console ▾", "N helpers".
* Ask card: "Copilot asks", "Sub-agent · <name> asks", "waiting <dur>", "goes ahead on an assumption in <dur>", "Skip", "★ Recommended", "Recommended (Alt+R)", "the turn ended with this question; your answer is sent as the next prompt".
* Permission card: "Copilot wants to run a command", "Copilot asks to use a tool: <title>", "(no command text)", "in <cwd> · not in your always-allowed commands", "Allow once", "Allow this exact command for this session", "Deny", "Refuse; Copilot ends this turn", "Always allow commands starting with <prefix>"; notes "✓ Allowed once", "✓ Allowed for this session", "✕ Denied", "✕ Denied after N min, nobody answered", "✕ Not answered, the Copilot process ended", "✕ Not answered, the turn was stopped".
* Sub-agents: "Sub-agents N running · M done · K stopped · J failed", "Ask for status", "Ask to stop", "No steps recorded yet", "Waiting in the inbox: …".
* Relay pills: "· running 2h13m · last event 1 min ago", "no event yet", "· Stalled · no event for X", "· Finished", "· Exited: <error>", "Resume".

### 9.3 Toasts (exact)
| Event | Text |
|---|---|
| auto-send | "Auto-sending the <cat> startup prompt (Simple Harness instructions)" |
| Scoped switch | "Scoped runs on the ACP engine only, so this session starts on ACP" |
| first turn failed | "The new session didn't start: … Your settings are back in the form." |
| stop | "Turn stopped (queued prompts kept)" / "Nothing running" (no toast when the user cancels the sub-agent confirm) |
| turn end, other tab | "✓ <title> finished" / "✕ <title> … the turn failed" |
| hold at red | "context N%. Queued prompts paused (Compact, Hand off or Send anyway)" |
| hand-off | "writing a hand-off summary…" · 'Handed off to "…" with N queued prompt(s)' · "…failed, nothing was moved" |
| steer | "Steer sent: the turn restarts with your correction after step N" · "Steer sent" · "Steer delivered: the agent picked it up from its inbox" · "The turn ended before the steer went out: it was sent as the next prompt" · "Steer not sent yet: <reason>" · "Steer not delivered… Interrupt now retries" |
| relay to sub-agent | "Queued in the agent's inbox: it relays it at its next check" · "The turn ended before the agent relayed …: withdrawn" |
| recovered reports | "N sub-agent report(s) from the stopped process added to the prompt" |
| auto-continue | "Auto-continue stopped; use Continue" |
| ACP fallback | "ACP unavailable… This turn runs on -p; the session stays on ACP and tries again next turn." · "This turn runs on Classic to keep the long context; ACP warms up again after it" |
| agent | "The next turns of this session run as the custom agent <name>" · "could not run as agent X" |
| attach | "Already attached" |
| permission rule | "Commands starting with X now run without asking" |
| fallback answer | "Answer sent as the next prompt" |
| attention jump | "No session needs your attention" · "This is the only session that needs you" |
| bell | "<title>: a Windows notification when this turn finishes (when Simple Harness is not in front)" · "<title>: no notification when this turn finishes" |
| automations | "Automation added: <name>" · "Automation saved: <name>" · "Chain added" · "Pick two different sessions" · "Chain: A → B" · "Repeat stopped: …" · "Paused N repeat(s), M chain(s)" · "Automations resumed" · "<name>: <title> is busy; the run starts when its turn ends" · "This run has no session to open" |
| folders | "New Blank sessions will start in …" · "Default new-session folder not found: … Using the project folder instead." · "Opening X… (an already-open project folder is brought forward)" · "Type a full path (for example C:\work\Project001 …) or use Browse…" |
| send to | "Sent to <title>" |
| triage | "Marked: <label>" · "Mark cleared" |
| work types | "Added <label>." · "Removed <label>." (Undo) · "Cleared the cache of <label>." · "Cleared all work caches." · "Work type <id> was skipped: its definition is not valid." · "Profile applied: <name>." |
| secrets | "Saved secret <name> of <work type>." · "Removed secret <name> of <work type>." (Undo) · "✓ <work type>: test passed" · "✕ <work type>: <connector error title>" |
| bound conversation | "<conversation>: N new" |
| new work items (OS toast) | one item: "<title>" / "<sender or subtitle>" (messages: "<sender> in <conversation>" / "New message"); several: "N new items in <type label>" / "Latest: <title>"; button "Open" |
| update | "Updated from x to y. Running the Doctor." |
| voice | "Voice input is not built in. Use Win+H" · "Voice: <error>, try Win+H dictation" |
| Undo | action label "Undo" (10 s) |
| Retry offer | action label "Retry" (60 s) |

### 9.4 Automations strings
* Repeat options: "Every N minutes", "Every N hours", "Daily at", "Weekdays (Mon-Fri) at", "Cron expression". Labels: "Every N min", "Every N h", "Daily HH:MM", "Weekdays HH:MM", "Cron <expr>", "Not set".
* Placeholders: "optional, e.g. Changes re-check", "regex, e.g. DONE"; "0 = no limit"; radio "an existing session", "a new session in"; Browse title "Folder for the new sessions of this automation".
* Validation: "Enter the prompt to send", "Pick how often it runs", "Minutes must be a whole number from 1 to 10080", "Hours must be a whole number from 1 to 720", "Enter a time as HH:MM (24-hour), for example 07:30", "This cron expression never runs", "Unknown kind of schedule", "Pick the folder for the new sessions", "Pick the session to send to", "Max runs must be 0 (no limit) or more", "\"Stop when the reply matches\" is not a valid pattern". Cron: "A cron expression has 5 fields (minute hour day month weekday); this one has N", "<Field> is empty", "<Field>: N is out of range (lo-hi)", "<Field>: the range \"…\" runs backwards" (and the other parse errors listed in `schedule.ts`).
* Status lines: "Next <when|now> · last run … | not run yet", "Off · last run …", "Paused: context red (Compact or Hand off resumes it)", "· N of M runs", "· N run(s)", "· until /regex/". Results: "running", "✓ finished", "failed: <why|the turn failed>", "skipped[: why]", "result unknown[: why]". Notes: "created", "edited", "switched on", "switched off", ", max runs reached", ", no next run: check the schedule", "stopped: reply matched /x/", "N run(s) missed while Simple Harness was closed: runs once now", "run N at HH:MM (catch-up for M missed) (Run now)". Times: "HH:MM", "tomorrow HH:MM", "yesterday HH:MM", "Mon HH:MM", "24 Dec HH:MM". History title "History (last 20 runs)", empty "No runs yet".
* Discard bar: "Discard this automation?", "What you typed in the form has not been added or saved.", "Discard", "Keep editing".

### 9.5 Error catalogue (ErrorCard titles, sentences, actions)
Action labels: Sign in again · Retry the turn (outside a turn: "Retry") · Copy details · Read again · Edit work type… · Add secret… · Sign in… · Open Accounts · Permissions settings · Open the Doctor · Open the Skills hub · Compact the conversation · Check again · Release page · Try again · Copy diagnostics · Open log folder.

| Title | Kind | Sentence | Actions |
|---|---|---|---|
| Turn stopped | warn | The turn was stopped before it finished. Send a prompt to go on. | – |
| Scoped refused a command / Read only refused a command | err | Read only: "Read only lets Copilot read and answer; it runs no commands and changes no files." Scoped with a deny rule: "The session's permissions never allow <cmd>, so Copilot did not run it." (rule `shell`: "The session's permissions allow no shell commands, so Copilot did not run it."). Otherwise: "Scoped runs on the ACP engine and asks before such commands; a turn that still ran without the engine (the first one, a model change) refuses them. Allow the command in Permissions settings, or send the turn again." | Permissions settings, Retry, Copy |
| Permission timed out | warn | Nobody answered the permission card in time, so Simple Harness denied the command and the turn ended. Run it again while you are at the tab, or always allow the command. | Permissions settings, Copy |
| Sign-in expired | err | Your GitHub sign-in has expired, so this turn could not run. Your message is kept. | Sign in again, Retry, Copy |
| Monthly quota used up | err | Your Copilot plan has no premium requests left for this model this month. Pick an included model, then retry the turn. | Retry, Copy |
| Rate limit reached | warn | Copilot is getting too many requests from you right now. Wait a minute, then retry the turn. | Retry, Copy |
| Effort not supported | err | The chosen effort level is not available for this model. Pick another effort or model in the composer, then retry the turn. | Retry, Copy |
| Too many images | err | This model accepts fewer images in one prompt. Remove some attachments, then send the prompt again. | Copy |
| Model not available | err | The chosen model is not available to your account or to this Copilot CLI. Pick another model in the composer, then retry the turn. | Retry, Copy |
| Conversation too large | err | The conversation no longer fits in the model's context window. Compact it, then retry the turn. | Compact, Retry, Copy |
| Blocked by the content filter | err | The service's content filter blocked this prompt or its reply. Rephrase the prompt, then send it again. | Copy |
| Not allowed by policy | err | Your organisation's Copilot policy does not allow this request. Ask your Copilot administrator if you need it. | Copy |
| Copilot service unavailable | warn | The Copilot service answered with a server error. This is usually brief: retry the turn in a minute. | Retry, Copy |
| Network problem | warn | Simple Harness could not reach the Copilot service: the connection dropped or timed out. Retry the turn when the network is back. | Retry, Copy |
| Copilot CLI not found | err | Simple Harness could not start the Copilot CLI: it is not installed or not on PATH. Install GitHub Copilot CLI 1.0.80 or later; the Doctor shows how. | Doctor, Copy |
| Copilot CLI too old | err | This Copilot CLI does not know an option Simple Harness passes. Update the CLI to 1.0.80 or later, then retry the turn. | Doctor, Retry, Copy |
| ACP handshake failed | warn | The Copilot CLI did not complete the ACP handshake, so this session can't use the ACP engine. Turns run on Classic until the Doctor's check passes. | Doctor, Copy |
| Work type not configured | warn | <label> has no working source yet: its definition is missing a command or URL. Finish it in Settings ▸ Connectors. | Edit work type…, Copy |
| Work type definition is not valid | err | The definition of <label> does not match the work-type schema (<field>: <problem>), so it was skipped. Fix it in Settings ▸ Connectors. | Edit work type…, Copy |
| Connector health check failed | warn | <label> did not pass its health check: <first line of the connector's message>. It is read again at the next refresh. | Read again, Edit work type…, Copy |
| Connector secret missing | err | <label> needs the secret "<name>", which is not stored. Add it in Accounts, then read again. | Add secret…, Read again, Copy |
| Connector secret rejected | err | The service refused the stored secret "<name>" of <label>. Replace it in Accounts, then read again. | Add secret…, Read again, Copy |
| Sign-in needed | warn | <label> reads through your browser sign-in, which has expired or never happened. Sign in once in the item pane, then read again. | Sign in…, Read again, Copy |
| The connector did not answer | warn | The <label> read took longer than its budget of N seconds, so Simple Harness ended it. It is read again at the next refresh. | Read again, Edit work type…, Copy |
| Connector output is not valid JSON | err | <label> printed something that is not JSON (at line L, column C), so nothing was read. Check the command's output with Test in Settings ▸ Connectors. | Edit work type…, Read again, Copy |
| Connector output does not match the schema | err | <label> returned JSON that does not match the <verb> payload (<path>: <problem>). Fix the connector or its field mapping. | Edit work type…, Read again, Copy |
| Connector command not found | err | The command of <label> could not be started: <path> does not exist or is not executable. | Edit work type…, Copy |
| <label> is unavailable | warn | <label> could not be read: <redacted message; exit code N when the program ended without an error>. It is read again automatically (1, 2, 5, 15 min). | Read again, Edit work type…, Copy |
| Too many requests | warn | <label> asked Simple Harness to wait before reading again. | Read again at h:mm (disabled until then), Copy |
| This connector needs your review | warn | <label> was imported or its command, address or secrets changed. Review what it runs before it reads anything. | Review…, Copy |
| The connector could not do that | err | <label> did not understand the request: <redacted message>. Check its arguments in Settings ▸ Connectors. | Edit work type…, Copy |
| Python package missing | err | Missing Python package `<pkg>` for <label> (Python: <path>). | Copy install command, Open a terminal, Copy |
| Python not found | err | <label> (or a skill it uses) needs Python 3.11 or later, which is not installed. The Doctor shows how to install it. | Doctor, Copy |
| Skill not installed | err | The skill <label> reads through is not installed. Install it from the Skills hub, then read again. | Skills hub, Read again, Copy |
| Not enough disk space | err | The disk is full, so the files could not be written. Free some space, then retry. | Retry, Copy |
| A file is in use | err | A file the installer must replace (or uninstaller must remove) is in use by another program. Close that program, then retry. | Retry, Copy |
| Update did not verify | err | The download did not match the published SHA-256 (or the release has none), so it was deleted and nothing was installed. | Check again, Release page, Copy |
| Could not check for updates | warn | The update URL did not answer. Check the network and the URL in Settings ▸ Advanced, then check again. | Check again, Copy |
| Update download failed | err | Simple Harness could not download the update, so nothing was installed. Check the network, then try again. | Check again, Release page, Copy |
| Install failed / Uninstall failed / Update failed | err | first line of the raw error, or "The install failed." / "The uninstall failed." / "The update failed." | Retry (or Check again, Release page), Copy |
| The Simple Harness engine did not start | err | Likely causes: another Simple Harness is running, or the install is incomplete. | Try again, Copy diagnostics, Open log folder |
| Something went wrong (label "Not a known error") | unknown | redacted first sentence | Retry (turn), Copy |

Connector errors map one to one onto the error codes of 04 §5; `<label>` is the work type's label. Connector messages are redacted before display (04 §6): secrets and `{secret:…}` values never appear in a card, a toast, Details or Copy details.

### 9.6 Glossary (for `Term` tooltips; plain language)
| Term | Definition |
|---|---|
| Session | One Copilot CLI session with its own folder, history, permissions, model and engine. |
| Tab | Where Simple Harness shows a session, terminal or view. Closing a tab does not delete the session. |
| Turn | One prompt plus everything Copilot does to answer it. |
| Project folder | The folder a Simple Harness window works in. Each project folder opens in its own window. |
| Allow all / Scoped / Read only | The three permission levels. Allow all runs anything without asking; Scoped edits files and runs git (not push), python and read-only commands, and asks for anything else (ACP only); Read only reads and answers, no changes or commands. |
| Permission card | The in-tab card with Allow once, Allow this exact command for this session and Deny. |
| ACP engine | One warm `copilot --acp` process per session: follow-up turns start in about 4 s and can ask permission. |
| Classic engine | A new `copilot -p` process per turn. It survives Simple Harness closing; automations and chains always use it. |
| Queue | Prompts sent while a turn runs; each is sent when the turn before it ends. |
| Steer | A correction sent while a turn runs (Ctrl+Enter); it is held until the current step ends. |
| Interrupt now | Sends the steer at once; running sub-agents are cancelled. |
| Hand off | The session writes a summary; a new "(cont.)" session continues from it and takes over the queue and automations. |
| Compaction | `/compact` replaces the older conversation with a summary. |
| Context gauge | Ring showing how full the context window is: green under 60 %, amber from 60 %, red from 85 %. |
| Cache chip | Countdown until the prompt cache expires (`⏱3:12`), then `❄cold`; `●` while active. |
| Cold rewrite | After the cache expires the whole conversation is re-sent at full price. |
| Effort | Reasoning effort per session. |
| Context tier | Long (default) or Default; fixed when the session is created. |
| Question card | A question an agent asks with `harness-ask`; the composer switches to "Answer…". |
| ★ Recommended | The choice the agent suggests; Alt+R takes it unless it is destructive. |
| Skip | Dismisses the question; the agent proceeds on a stated assumption. |
| Sub-agent | A helper the main agent starts inside the turn. |
| Relay | A detached session that outlives the turn, shown as a relay pill. |
| Auto-continue | Simple Harness continues a turn up to 2 times after the CLI's 10-minute idle cut-off. |
| Needs attention | Left-pane list of sessions waiting for you. |
| Attention Center | Right-hand panel for everything running or waiting. |
| Work type | One kind of work item you bring into the Work pane (your mail, a chat source, a list from a web API or a command), with its own section, icon, filters, refresh timer and instructions. |
| Connector | The program or web address a work type reads its items from. Simple Harness only reads; it never changes anything at the source. |
| Hook kind | The shape of a work type: Custom email, Custom text messaging, Custom list via web URL or Custom list via CLI. It decides how items look and open. |
| Connector secret | A token or password a work type needs. Stored in Windows Credential Manager and shown only as a fingerprint. |
| Triage | Your own mark on a work item (Done, Not mine, No action needed, Ignore). Kept on this computer only. |
| Bound conversation | A messaging conversation a session was started from; new messages show as "n new" on that session. |
| New work item | An item that arrived since the last refresh of its work type; it can show a Windows notification and a row in the Attention Center. |
| Work cache | Mail and chat messages kept on this computer, encrypted for you, so they open at once and can be read offline. |
| My items | Single items you pinned and simple lists (a folder, a file, a web page, a command) without a full work type. |
| Automation | A Repeat (recurring prompt) or a Chain (prompt B when A finishes). |
| Standing / startup instruction | Standing = a rule sent with every turn; startup = a first prompt pre-filled in a new session. |
| Simple / Power | The two layouts; Simple hides advanced controls. |
| Artifacts | Files, links and items a turn produced or you opened, shown in the right pane. |
| Doctor | The requirement checker with Fix buttons, including one row per work type. |
| Skills hub | Installed, Install, Backups. |
| Profile | A shareable JSON of instructions, triage labels, work-type definitions (without secrets), default filters and an optional Report issue link; never sessions or secrets. |
| In use elsewhere | A session held by another program; it opens read-only. |
| Custom agent | An `.agent.md` agent chosen with `/agent`. |

---

## 10. Open questions for the rebuilder

1. **Default UI mode**: the settings store must default to Simple for new installs and keep Power for an upgraded predecessor configuration; there is no other upgrade path.
2. **Mock vs spec widths**: the reference mocks draw 280/400 px panes; this spec uses 300/480.
3. **Brand mark artwork**: the "SH" monogram tile is a placeholder; a final logo may replace it as long as it stays an 18 px tile driven by the accent tokens.
4. **Email download format**: settled: no `.eml` (the contract has no MIME source); **Save as text** plus attachments (04 §7.3). A future schema may let a connector supply a raw message.
5. **Conversation bound-session context**: the "n new" chip inserts the new messages as a chip (not sent). Decide whether a profile may opt in to auto-sending them as a steer.
6. **Triage ledger retention**: settled in 04 §7.5 (90 days unseen; 30 days after a type is removed); make it a setting if testers ask.
7. Exact wording of a few secondary strings (setup Location checkbox labels, Terminal Chat placeholder, folder-manager empty/truncated notes) is open; keep them plain, sentence case, with "…" and no em dashes.

---

## Appendix X. Removed or changed from the CCMC 2.5.1 UI

Simple Harness is derived from CCMC 2.5.1. Everything below existed in that UI and is **removed** (do not build) or **changed**. Changes marked "fix" are intentional bug fixes, so a tester comparing with CCMC 2.5.1 knows they are expected.

**Removed**
| CCMC 2.5.1 UI | Simple Harness |
|---|---|
| Product name "Copilot CLI Workplace (CCMC)", "G" brand mark, old brand-colour wording, caption "<folder> - CCMC" | "Simple Harness", "SH" monogram tile on accent tokens, caption "<folder> - Simple Harness" |
| Work ▸ **Email** section built on classic Outlook (Outlook COM, EntryID links `mail:EntryID`, "Start Outlook and retry", "via <DL>" distribution-list tags, `.msg` download/export, "Open it in Outlook" toast) | Email exists only as a *Custom email* work type (04 §4.1); links are `item:<typeId>/<itemId>`; download offers **Save as text** and attachments |
| Work ▸ **Teams** section, Teams setup job, Teams directory/photos flow via Power Automate, "Set up Teams…" buttons (Skills hub, Doctor, Accounts, wizard) | Messaging exists only as a *Custom text messaging* work type (04 §4.2); "Conversations picker" and "Conversation transcript" |
| Work ▸ **Jira** section, Jira chips (Backlog · Ready · InProgress), Jira status chips, Jira-locked browser bar "Locked to <KEY>", Jira nav-strip CSS, Jira PDF / issue-summary download, Jira project keys setting, Jira token card | Generic *Custom list* work types (04 §4.3, §4.4) with definition-driven filters, optional `lockPaneToItemUrl` and `hideSiteChromeCss` |
| **Confluence**: Help ▸ "Open on Confluence ↗", Confluence site setting, Confluence update fallback, Confluence token card, Confluence pages in My items placeholder | Nothing (updates only from `updateUrl`) |
| **Active tasks** and **Future plans** sections, **Memory map** view, Home ▸ Library ▸ Memory map button, `file.memory` command, ✓ **Tracked** badge and `--tracked-*` tokens, Memory home setting, memory-item artifacts and `.md` download, Memory-map legend tokens `--ld-*`, `--mm-rel` | Nothing |
| Setup wizard **Components** step (bundled kit, Python install, kit skills table, Python packages), Check rows "Outlook desktop" and "Will install"; Full/Lite package wording | Steps Welcome → Location → Check → Install → Connectors → Sign in → Finish |
| Skills hub **Install & update** tab: kit status ("in kit", "update in kit"), **Install missing (n)**, **Update installed from kit…**, core/optional kit skill rows, skill-builder note | Tabs Installed · Install · Backups; install from folder/zip only |
| Accounts cards for **Jira**, **Confluence**, **GitHub** PAT creation, **Windows password**, **Teams** setup, **Outlook** report-only | Copilot CLI card + **Connector secrets** list |
| Doctor groups SKILLS (kit), TOOLS "Outlook · Teams", CREDENTIALS (named service tokens), Fix "Set up Teams" | Runtime checks + ACP handshake + one row per work type |
| Error cards "Classic Outlook is not installed", "Outlook is not available", "Outlook did not answer", "Python package missing", Confluence update fallback wording | Connector error rows in §9.5 |
| Sessions type chips Email · Teams · Jira; header buttons "💬 Teams" / "✉ Email" | One chip per work type; header button with the work type's icon and label |
| Profile keys for Jira keys, out-of-lane triage chips, skill-builder note; the team sample profile | Neutral example profile without work types |
| Glossary terms "Tracked item" and the vendor list in "Connector" | New terms Work type, Connector, Hook kind, Connector secret, Triage, Bound conversation |
| Organisation-specific URLs, ticket references and people's names in examples | Neutral examples |

**Changed (fixes and generalisations)**
| Area | Simple Harness behaviour |
|---|---|
| Icons (fix) | `warning` (Attention Center) and `maximize` (Maximize) resolve; unknown icon names fail a build-time test |
| Doctor (fix) | The ACP handshake row is shown |
| Refresh timers (fix) | No timer for My items or `refreshMinutes: 0`; no stray interval |
| Read budget (fix) | One source of truth: the definition's `budgetSeconds`, shown and enforced the same |
| Keyboard shortcuts view (fix) | Lists Alt+F and Ctrl+Shift+A |
| Browser dialogs (fix) | Every `confirm()` / `prompt()` replaced by the app's confirm and prompt modals (§3.27) |
| Stop (fix) | Every Stop entry point asks first when sub-agents are running (same confirm as Esc Esc); otherwise stops at once |
| Text (fix) | No em dashes in UI strings (the "Recommended" chip and the Notify tooltip were rewritten); "…" (U+2026) everywhere, no three-dot ellipses ("Checking…", "Go to…") |
| Rows shown (fix) | One option list everywhere: 5 / 10 / 15 / 20 / 30 / 50 |
| Names (fix) | Current names everywhere: "Started here" (group id `hosted`), "Go to… (Ctrl+K) › Start here", `harness-ask`, `harness-question` fallback block |
| Work mode | Git repos, My items, then one section per configured work type in definition order; Simple visibility from `visibleInSimple`; empty state when none |
| Triage | Generic labels Done · Not mine · No action needed · Ignore · Clear, local ledger, any work type |
| Instructions | Categories Blank session, Git repo, My items + one per work type; `{field.<name>}` tokens; Python-first rule is an optional "Insert recommended rules" snippet |
| Settings ▸ Connectors | Work-type list and editor (§3.28) replace the fixed connector fields |
| Updates | Only from `updateUrl`; SHA-256 required; hidden when empty |
| Start here | 7 items, adds "Add a work type" |
| Report issue | Unchanged rule: shown only when the profile sets `reportIssueUrl` |
