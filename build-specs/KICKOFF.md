# KICKOFF: build Simple Harness

Paste the prompt below into a fresh AI coding agent session. Put the `spec\` folder from this hand-off at the root of the new
repository first.

## Before you start (environment)

- Windows 10/11 x64, with WebView2 Runtime (built into Windows 11).
- Rust stable with the **MSVC** toolchain (Visual Studio Build Tools, "Desktop development with C++").
- Node.js LTS + npm.
- GitHub Copilot CLI **≥ 1.0.80** on PATH and signed in (`copilot --version`, `copilot login`). The app drives it, and the
  engine tests need it.
- git. Python is optional (only for connectors or skills that use it).

## Prompt

```text
You are building **Simple Harness**, a Windows desktop workplace for GitHub Copilot CLI agents (Tauri 2 Rust core + Svelte 5 /
TypeScript UI on WebView2), from the specification in `spec\`. The spec is ~850 KB, more than fits in context at once, so:
never read a spec file whole; read `spec\README.md` in full, then each document's contents, then only the sections a task
cites (use line ranges / grep).

Source of truth, in this order when documents seem to differ: 04-CONNECTOR-HOOKS.md for connector / work-type / hook /
secret facts; 03-ARCHITECTURE.md for engine, IPC, persistence; 02-UI-DESIGN-AND-FLOWS.md for UI layout, tokens and exact
labels; 01-FEATURE-LIST.md is the acceptance checklist (stable IDs) and agrees with all three. Images in spec\images\ are
optional layout references only (read spec\images\README.md).

Step 1: plan (no code yet)
- Read spec\README.md (build order, decisions, open questions) and the contents of 01-04.
- Write `PLAN.md` at the repo root: milestones following the README build order. For each milestone list the 01 feature
  IDs and 04 conformance tests it covers, the spec sections to read, and its exit checks (tests that must pass + a short
  manual check). Every 01 ID and every 04 §9 test must be assigned to exactly one milestone (add a coverage table).
- Add a "Questions" section: anything the spec leaves open or contradicts. Use the README default and keep building; never
  stop to wait.
- Stop and show me PLAN.md before writing code.

Step 2: milestone 1 (after I approve the plan)
- Scaffold the Tauri 2 + Svelte 5 + Vite + TypeScript app (binaries harness.exe and harness-ask.exe), the single
  `call(cmd, args)` IPC dispatcher and the `sh` event channel (03 §1-3), the window shell (title, Quick Access row, ribbon
  tabs, three panes with splitters, status bar) and the design tokens for the four themes (02 §2, §4).
- Set up the test harness: cargo test, node tests for the UI logic, and Playwright over WebView2 CDP for end-to-end tests
  (03 §11).

Every milestone after that
- Read only the cited sections; implement; write tests named after the 01 IDs / 04 test IDs they prove; run them; tick the
  IDs in PLAN.md; commit with a message naming the milestone and IDs.
- Judge the produced artifact, not a proxy: a green exit code is not proof. Check the behaviour or the output itself.

Rules
- Build only what the spec describes. Appendix X1 / X4 of 01 list things NOT to build. Do not add vendor-specific
  integrations (no Outlook, Teams, Jira, Gmail, Slack, ...): all work sources come through the connector hooks in 04.
- Never put secrets in code, logs, tests or commits. Connector secrets live only in Windows Credential Manager
  (`SimpleHarness:<typeId>:<name>`) and are shown only as fingerprints.
- UI strings exactly as 02 gives them: sentence case, "…" for ellipses, no em dashes.
- Respect the "hard-won constraints" in 03 §12 (Copilot CLI and WebView2 behaviour); they cost real debugging.
```

## Suggested milestones (the agent's PLAN.md should refine these)

1. Skeleton: IPC, window shell, tokens, themes, test harness.
2. Sessions core: Classic engine (`copilot -p`), session list from `~\.copilot\session-state`, conversation view, composer,
   queue / steer / stop.
3. ACP engine, warm pool, permissions + permission cards, `harness-ask` questions, inbox, relays, sub-agents.
4. Context gauge, cache chip, credits, hand-off, large sessions, search conversations, Attention Center, notifications.
5. Right pane (Artifacts / Steps / Help), embedded browser, file previews, folder manager, links, downloads.
6. Terminals (ConPTY) and Terminal Chat.
7. Connector runtime: definitions, `cli` adapter, list kind, Settings ▸ Connectors editor, secrets, Doctor rows.
8. `web` adapter, email and messaging kinds (cli then web), work cache, new-item notifications, triage, `item:` links.
9. Automations, Send to, chains, instructions, Skills hub, custom agents, profiles, Settings search, palette.
10. Doctor, updates, setup wizard, install / uninstall, backup / restore, packaging; final pass over the 01 checklist.
