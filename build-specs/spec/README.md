# Simple Harness — build specification

A complete specification for **Simple Harness**: a Windows desktop workplace for GitHub Copilot CLI agents. Hand it to an AI
coding agent to build the app from scratch.

**Lineage.** Simple Harness is derived from CCMC 2.5.1 (Copilot CLI Workplace). It keeps that app's proven engine, UI and workflow, with these changes:
- No organisation-specific integrations: no Outlook, Teams, Jira, Confluence, memory-management or starter kit.
- A generic **connector hook system** with four kinds: custom email, custom text messaging, custom list via web URL and custom
  list via CLI.
- The known defects of 2.5.1 are fixed.
- New names: `harness.exe`, `harness-ask`, `~\.simple-harness`, `SH_*`.

## Documents (hand them over in this order)

| # | File | Size | What it is |
|---|---|---|---|
| 1 | `01-FEATURE-LIST.md` | 187 KB, 978 lines | **Authoritative feature list.** Stable IDs (`AREA-NN`, hook features `HOOK-*`), each a testable statement of behaviour with exact labels, defaults, limits and keys; Simple/Power visibility. Appendices: superseded (do not build), planned/not built, intentional changes from the CCMC reference, and IDs removed from the CCMC baseline. |
| 2 | `02-UI-DESIGN-AND-FLOWS.md` | 247 KB, 2,093 lines | **UI design and flows.** Principles; main-window anatomy (ASCII wireframes, ribbon, panes, status bar, breakpoints, Simple vs Power); dialog and view wireframes (including the Connectors editor, the Add work type dialog, Accounts and the setup wizard); design tokens for 4 themes; components; turn states and step-by-step flows; keyboard map and command registry; accessibility; microcopy, errors and glossary. |
| 3 | `03-ARCHITECTURE.md` | 204 KB, 2,142 lines | **Technical spec.** Stack; processes and modules; IPC contract and events; Classic and ACP engines; permissions engine; the `harness-ask` protocol and engine-rule texts; connector runtime; persistence, config, credentials and registry; install, update and Doctor; embedded browser, terminals and notifications; tests; hard-won Copilot CLI and Windows constraints. |
| 4 | `04-CONNECTOR-HOOKS.md` | 199 KB, 2,575 lines | **Connector hook contract.** Work-type definition schema, `cli` and `web` source adapters, the four hook kinds, verbs and payload schemas, runtime rules, UI integration, security model, conformance tests and stub connectors, new-item notifications and the encrypted work cache. Only the contract is defined; no vendor examples are included. |
| 5 | `images\` | - | Visual references from CCMC (`README.md`, `B1-left-sessions.png` through `B8-profile-import.png`). Their layout and styling apply, but their branding and their Outlook, Teams and Jira content do not; where they differ from 02, follow 02. |

Suggested build order:
1. 03 §1-3 (skeleton, IPC).
2. 03 §4-6 with 01 §7-14 (engines, permissions, questions).
3. 02 §2-5 (window, tokens, components).
4. Sessions list, conversation, composer and right pane.
5. Connector runtime with 04 (start with the CLI list kind, then web list, email and messaging over `cli`, then their
   per-verb `web` requests, the work cache and new-item notifications).
6. Everything else.

Use the IDs in 01 and the conformance tests in 04 §9 as the acceptance checklist.

Which document wins when they seem to differ: 04 for connector, work-type, hook, secret and connector-runtime facts;
03 for the engine, IPC and persistence; 02 for UI layout and labels; 01 agrees with all three.

## Decided 2026-12-08

These four former open questions (04 Appendix C, items 1-4) are decided; 01-04 describe the decided behaviour.

1. **Email and messaging may use the `web` source.** Every kind accepts `cli` or `web`. A web email or messaging type
   declares one HTTP request per verb (email `list` / `get` / `attachment`; messaging `conversations` / `messages` /
   optional `directory` / `photo`), each with its own URL template, headers, body, response format, rows or object path
   and field mapping, the same auth options (none, header secret, browser sign-in) and the same runtime rules (04 §3.2.8;
   01 HOOK-GEN-13 / -14).
2. **Work types raise Windows notifications for new items.** `notify` (`off` / `unread` / `all`; default `unread` for
   email and messaging, `off` for lists) plus `notifyFilter`; one toast per type per refresh with **Open**, only when the
   app is not in front, at most one per type per 5 minutes, master switch Settings ▸ General ▸ Notifications ▸ **New work
   items** (on), and an Attention Center **Work** / **NEW WORK ITEMS** group (04 §6.14, §7.7; 01 HOOK-GEN-15 / -16).
3. **Email and conversation messages are cached on disk**, DPAPI-encrypted for the current user, under
   `~\.simple-harness\cache\work\<typeId>\` (`cacheDays` 30, `cacheMaxMB` 200), for instant reopen and offline
   reading with "Cached <time>", cleared per type or globally, excluded from backups unless **Include work caches** is
   ticked (04 §6.8.2; 03 §7.3, §8.1; 01 HOOK-GEN-17 / -18).
4. **50 confirmed** as the default watched-conversations cap (`maxWatched` 50, range 1-200).

## Open questions (consolidated from 02 §10, 03 Appendix Q and 04 Appendix C)

Each item names the behaviour the spec currently prescribes; build that unless the question is decided otherwise.

| # | Question | Current default in the spec |
|---|---|---|
| 1 | `auth: "browser"` reads of `json` / `csv` use an in-page `fetch`: are cookies sent (SameSite, CSP) on every target site, or is a per-type "fetch from page" URL needed? (03 Q, 04 C5) | Navigate to the origin or `signInUrl`, then `fetch` with `credentials: "include"`; fall back to `html-table` extraction of the rendered page. |
| 2 | May a connector supply a raw message so email can be downloaded as `.eml`? (02 §10.4) | No `.eml`: **Save as text** (`.txt`) plus attachments. |
| 3 | May a profile opt in to sending a bound conversation's new messages automatically (as a steer)? (02 §10.5) | No: the "n new" chip fills the composer; nothing is sent. |
| 4 | Should triage-ledger retention be a setting? (02 §10.6) | Fixed: entries unseen for 90 days are pruned; entries of a removed type are kept 30 days. |
| 5 | Default UI mode for an upgraded install. (02 §10.1) | New installs start Simple; an existing install keeps its mode. |
| 6 | Pane widths: reference mocks draw 280 / 400 px. (02 §10.2) | 300 / 480 px. |
| 7 | Final brand mark. (02 §10.3) | "SH" monogram placeholder tile driven by the accent tokens. |
| 8 | Wording of a few secondary strings (setup Location checkbox labels, Terminal Chat placeholder, folder-manager notes). (02 §10.7) | Plain sentence case, "…" for ellipses, no em dashes. |
| 9 | Complete `NEVER_ALWAYS` list and `GIT_BUILTINS` / runner tables. (03 Q) | 03 §5.3 / §5.4 give the classes and required members; the build completes and pins them with tests. |
| 10 | Do ACP turns on "Model default" effort run at the session's effort or the process default? (03 Q) | Not measured; no spec behaviour depends on it. Verify in the build. |
| 11 | Does `shell(git -)` on Classic catch every `git -<x>` spelling? (03 Q) | Inferred, not measured; pin with a test. |
