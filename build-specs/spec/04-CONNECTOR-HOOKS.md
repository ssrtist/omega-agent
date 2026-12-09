# Simple Harness: Connector Hook Contract (04)

> **Lineage.** Simple Harness is derived from CCMC 2.5.1. CCMC shipped fixed, vendor-specific work connectors; Simple
> Harness replaces them with the generic hook system below. The runtime rules (budgets, single-flight, backoff, redaction,
> partial results, seen watermarks, triage, noise, "Find it for me") are carried over from the proven CCMC behaviour and
> generalised; where CCMC was inconsistent the FIXED behaviour is stated (notably one budget value shared by UI and
> backend, §6.1). Differences are listed in Appendix B.

This document is the **contract** between Simple Harness ("the harness", `harness.exe`) and any **connector** a user or
team plugs in. It is normative for the rebuild. It contains no vendor definitions; the only connectors it describes are
neutral test stubs (§9).

Keywords MUST, MUST NOT, SHOULD, MAY are used as in RFC 2119. "UI" = the Svelte 5 front end; "backend" = the Tauri 2 Rust
core. `<home>` = `%SH_HOME%` if set, else `~\.simple-harness`. `<ws>` = the window's project folder. Every UI string quoted
in this document is exact; UI strings use the ellipsis character "…" and never an em dash.

## Contents

- §1 Concepts and glossary
- §2 Work-type definition schema
- §3 Source adapters: §3.1 `cli`, §3.2 `web`
- §4 Hook kinds: §4.1 Custom email, §4.2 Custom text messaging, §4.3 Custom list via web URL, §4.4 Custom list via CLI
- §5 Verbs and payload schemas
- §6 Runtime rules
- §7 UI integration
- §8 Security model
- §9 Conformance tests, reference stub connectors, rebuild checklist
- Appendix A Formal JSON Schema (condensed)
- Appendix B Changes from the CCMC 2.5.1 reference behaviour
- Appendix C Open questions

---------------------------------------------------------------------------------------------------------------------

## 1. Concepts and glossary

| Term | Meaning |
|---|---|
| **Work type** | A user-configured source of work items shown as one section in the left pane's **Work** mode. Identified by a type id (`tickets`, `team-mail`). Defined by one JSON object (§2). Built-in work types that are not hooks: **Git repos** (`repos`) and **My items** (`other`). |
| **Connector** | The thing that actually produces the data for a work type: an executable that follows the `cli` protocol (§3.1), or a URL read by the harness through the `web` adapter (§3.2). One work type has exactly one connector. |
| **Kind** | What the items are and therefore which UI renders them: `email` (§4.1), `messages` (§4.2), `list` (§4.3, §4.4). The kind fixes the verbs, the payload shapes and the right-pane renderer. |
| **Source** | How the harness talks to the connector: `cli` (spawn a process, read one JSON document from stdout) or `web` (HTTP(S) request or hidden-browser read). Every kind accepts both. A `web` list reads one URL; a `web` email or messaging type declares one HTTP request per verb (§3.2.8). |
| **Verb** | One operation of the contract: `list`, `get`, `attachment`, `conversations`, `messages`, `directory`, `photo`, `health` (§5). A definition declares which verbs its connector implements; the harness never calls an undeclared verb. |
| **Item** | One row of a work type: an email, a conversation, or a list row. Has an **item id** (string, unique within the type) and a **title**. Addressed globally as `<typeId>/<itemId>`. |
| **Field** | A named value of an item. **Canonical fields** have meaning to the harness (`id`, `title`, `subtitle`, `time`, `unread`, `url`, `body`, `sender`, `status`); any other name is a **custom field**, usable in filters, columns and `{field.<name>}` tokens. |
| **Field mapping** | The `fields` object of a definition: for each field name, where to find the value in the connector's raw row (a path, CSV column or HTML column; §2.6). |
| **Rows path** | A JSONPath-subset expression (§3.3) selecting the array of rows inside a JSON document. |
| **Item link** | A Markdown link `[<title>](item:<typeId>/<itemId>)` in conversation text. Clicking it resolves the item (§7.9). |
| **Item folder** | The folder a session started on an item runs in: `<ws>\<typeId>-<slug>` by default (§2.10, §7.6). |
| **Bound session** | A session started with ▶ on an item. It remembers the item (header button, first artifact) and, for `messages`, receives the **"n new"** chip (§4.2.7). |
| **Triage** | A local, per-item disposition (**Done**, **Not mine**, **No action needed**, **Ignore**, **Clear**) stored in the harness's ledger, never written back to the source (§7.5). |
| **Noise rule** | A regular expression over an email's sender / subject / recipients that classifies the email as noise (hidden unless the **Noise** chip is on) (§4.1.6). |
| **Seen watermark** | For `messages`: the newest message time the user has seen per conversation; unread = newer messages not sent by the user (§4.2.5). |
| **Budget** | The wall-clock limit of one connector call, `budgetSeconds` (§6.1). At the budget the harness ends the whole process tree / aborts the request. |
| **Single-flight** | At most one identical call runs at a time; a second identical request joins the running one (§6.2). |
| **Last-good data** | The most recent successful result of a section, kept visible (dimmed) while the source fails (§6.5). |
| **Secret** | A credential a definition declares in `secrets[]`. Stored only in Windows Credential Manager, injected only into its own connector call, never shown, logged or returned (§8.2). |
| **Approval** | The user's explicit OK of a definition's executable / URL / headers. A definition whose approval fingerprint does not match its current content is disabled (§8.4). |
| **Stub connector** | A neutral, fixture-echoing connector used only for conformance tests (§9). |
| **New item** | An item (or, for `messages`, a message) that was not in the previous successful read of its type and passes the type's `notify` rules; it can raise a Windows notification and an Attention Center row (§6.14, §7.7). |
| **Work cache** | The on-disk, DPAPI-encrypted cache of email messages and conversation messages, used for instant reopen and offline reading (§6.8.2). |

**Data flow (one read).**

```
 UI section (Work mode)                         backend (Rust)                                   connector
 ──────────────────────                         ──────────────                                   ─────────
 timer / open / ⟳ / F5 ──call work_read──▶ single-flight key ─▶ cache? ─▶ adapter (cli|web) ──▶ process / HTTP / hidden WebView2
                                              │                             │  budget, secrets, caps
                                              │                             ◀── one JSON doc / body
                                              │      parse ▸ envelope ▸ rows path ▸ field mapping ▸ normalise ▸ caps
                                              ◀──────── {items, partial, notices, at, joined}  ─▶ provider log (redacted)
 render rows, chips, unread, triage, noise ◀──┘
```

---------------------------------------------------------------------------------------------------------------------

## 2. Work-type definition schema

### 2.1 Where definitions live, versions, identity

- **Store.** All definitions live in `<home>\global.json` under the key **`workTypes`**: an array of definition objects in
  left-pane order. The array is written by the Settings ▸ Connectors editor (§7.11) and by profile import (§7.13); hand
  edits are read at the next start (the approval check of §8.4 then applies).
- **Profiles** carry `workTypes[]` too (definitions WITHOUT secrets and WITHOUT `trust`), so a team can share connector
  definitions. Import rules: §7.13 and §8.4.
- **`schemaVersion`** (integer, required, currently **1**) on every definition. The harness MUST refuse (disable and show
  "This connector was made for a newer Simple Harness (schema N). Update the app to use it.") a definition with a higher
  version, and MUST migrate a lower one on load (none exist for version 1).
- **Unknown keys** are preserved on save (forward compatibility) and ignored at run time. Keys starting with `x-` are
  reserved for users' own notes.
- **Runtime state is never stored in the definition** (watch lists, seen watermarks, triage, filters chosen in the pane,
  intervals; see §6.10).

### 2.2 Id rules

| Rule | Value |
|---|---|
| Pattern | `^[a-z][a-z0-9-]{1,31}$` (2-32 chars, lower-case ASCII letter first, no trailing `-`, no `--`) |
| Reserved (refused) | `blank`, `repo`, `repos`, `other`, `my-items`, `items`, `sessions`, `live`, `hosted`, `history`, `pinned`, `work`, `all`, `global`, `settings`, `item`, `mail`, `file`, `http`, `https`, `harness` |
| Uniqueness | case-insensitive, among all work types |
| Immutability | the id cannot be changed after the first save (it keys secrets, ledgers, watermarks, item folders, instruction categories and item links). **Duplicate** creates a new id (`<id>-2`, `-3`, …). |
| Display | never shown as the label; shown in mono dim text in the editor and in item links |

### 2.3 Top-level fields (all kinds)

Types use JSON Schema names. "Req" = required. Examples use a neutral "team tickets / team mail / team chat" domain.

| Field | Type | Req | Default | Constraints | Example |
|---|---|---|---|---|---|
| `schemaVersion` | integer | yes | - | `1` | `1` |
| `id` | string | yes | - | §2.2 | `"tickets"` |
| `label` | string | yes | - | 1-40 chars, trimmed, no control chars; unique label recommended (warning only) | `"Team tickets"` |
| `kind` | string enum | yes | - | `email` \| `messages` \| `list` | `"list"` |
| `source` | string enum | yes | - | `cli` \| `web`; every kind accepts both (`web` email / messaging: one request per verb, §3.2.8) | `"web"` |
| `enabled` | boolean | no | `true` (editor); `false` for an imported cli/web type until approved | - | `true` |
| `placement` | string enum | no | `section` | `section` = its own Work-mode section; `myItems` = a connector list inside the built-in **My items** section (§7.1, §7.18) | `"section"` |
| `icon` | string | no | by kind: `email` → `mail`, `messages` → `chat`, `list` → `list` | a Fluent UI System Icons name from the app's icon set; an unknown name falls back to the kind default (never a blank square) | `"ticket_diagonal"` |
| `description` | string | no | `""` | ≤ 200 chars; shown as the section header tooltip and in the editor | `"Open tickets assigned to the team"` |
| `cli` | object | if `source=cli` | - | §2.4 | |
| `web` | object | if `source=web` | - | §2.5 | |
| `verbs` | object | no | kind defaults (§5.1) | keys ⊆ verbs allowed for the kind; values = verb options (§2.4.3) | `{"list":{},"get":{},"health":{}}` |
| `fields` | object | no | kind default mapping (§2.6) | map field name → selector; `id` and `title` must resolve | `{"id":"key","title":"summary","status":"state.name"}` |
| `columns` | array of string | no | `[]` (list); ignored for email/messages | ≤ 3 field names shown after the title | `["status","owner"]` |
| `filters` | array of object | no | `[]` | ≤ 4 filters; §2.7 | |
| `groupBy` | string | no | `email`: `"day"`; others `""` | `""` \| `"day"` \| a field name | `"status"` |
| `sort` | object | no | `{"field":"time","order":"desc"}` for email/messages; list keeps source order | `field` = field name; `order` `asc`\|`desc` | |
| `refreshMinutes` | integer | no | `email` 5, `messages` 30, `list` 15 | 0-1440; **0 = no timer** (reads on open, ⟳, F5 only) | `15` |
| `refreshWhileClosed` | boolean | no | `email` and `messages` `true`; `list` `false` | `true` = timer runs while the accordion section is closed (counts stay live); a type that can notify always does (§6.3) | `false` |
| `budgetSeconds` | integer | no | `90` | 10-600; the ONE value used by backend and UI (§6.1) | `90` |
| `cacheSeconds` | integer | no | `60` | 0-3600; memory cache TTL; 0 = no memory cache; ⟳ and F5 bypass (§6.8.1) | `120` |
| `cacheDays` | integer | no | `email` / `messages` `30`; `list` `0` | 0-365; age cap of the on-disk work cache (§6.8.2); 0 = no disk cache for this type (existing files are deleted); `list` kinds MUST be 0 | `30` |
| `cacheMaxMB` | integer | no | `200` | 10-2,000; size cap of this type's work cache, least recently opened entries evicted first (§6.8.2); ignored when `cacheDays` is 0 | `200` |
| `notify` | string enum | no | `email` / `messages` `"unread"`; `list` `"off"` | `off` \| `unread` (new items that are unread) \| `all` (every new item); Windows notification and Attention Center row for new items (§6.14, §7.7) | `"unread"` |
| `notifyFilter` | object | no | absent | only new items that match it notify: `{"field": <field>, "pattern": <regex>}` or `{"field": <field>, "values": [..]}` (exactly one of `pattern` / `values`), optional `caseSensitive` (default false); §6.14 | `{"field":"senderAddress","pattern":"@example\\.test$"}` |
| `maxRows` | integer | no | `500` | 1-500 (hard cap 500) | `200` |
| `rowsShown` | integer | no | Settings ▸ Connectors ▸ Rows shown (10) | one of 5, 10, 15, 20, 30, 50 | `10` |
| `visibleInSimple` | boolean | no | `true` | `false` hides the section in the Simple layout (always shown in Power). A visible section with zero items and no error is still hidden in Simple (§7.10). | `true` |
| `openItemIn` | string enum | no | `auto` | `auto` \| `details` \| `browser`; `auto` = `browser` when the item has a `url` and the source is `web`, else the kind's renderer | `"browser"` |
| `itemUrl` | string | no | `""` | URL template (§3.4) building `url` when the row has none; `http`/`https` only | `"https://tickets.example.test/t/{field.id}"` |
| `lockPaneToItemUrl` | boolean | no | `false` | §2.9 | `true` |
| `lockAllow` | array of string | no | `[]` | ≤ 10 URL-prefix strings (https) whose top-level navigations stay in the locked pane (sign-in round-trips) | `["https://login.example.test/"]` |
| `hideSiteChromeCss` | string | no | `""` | ≤ 8 KB CSS; §2.9 | `"header,.sidebar{display:none!important}"` |
| `itemFolder` | string | no | `"{type}-{slug}"` | template, §2.10 | `"{type}-{field.id}-{slug}"` |
| `writeItemSnapshot` | boolean | no | `true` | write `item.json` into the item folder on ▶ (§7.6) | `true` |
| `instructionCategory` | string | no | = `id` | an existing category id (`blank`, `repo`, `other`, or a work-type id) | `"tickets"` |
| `startupPrompt` | string | no | `"Look at {kind} {item}: {title} and tell me what it needs from me."` | ≤ 20,000 chars; tokens §7.8 | |
| `standingInstructions` | string | no | `""` | ≤ 20,000 chars; tokens §7.8 | |
| `autoSend` | boolean | no | `false` | send the startup prompt at once on ▶ (runs with the composer's permissions) | `false` |
| `secrets` | array of object | no | `[]` | ≤ 8; §2.8 | |
| `triage` | object | no | `email`/`list`: `{"enabled":true}`; `messages`: `{"enabled":false}` | §7.5 | |
| `noise` | object | email only | `{"rules":[]}` | §4.1.6 | |
| `email` | object | email only | §4.1.1 | | |
| `messages` | object | messages only | §4.2.1 | | |
| `trust` | object | no | absent | written ONLY by the harness on approval; §8.4. Never exported. | |

### 2.4 The `cli` object

| Field | Type | Req | Default | Constraints | Example |
|---|---|---|---|---|---|
| `command` | string | yes | - | absolute path to an executable, OR a bare file name resolved on `PATH` + `PATHEXT` at run time; `%VAR%` expanded (user env only); no arguments inside; §3.1.2 | `"C:\\Tools\\teamlist\\teamlist.exe"`, `"python"` |
| `args` | array | no | `[]` | base argv prefix placed before the verb; elements are strings or optional groups (§3.1.4); ≤ 64 elements, each ≤ 4,096 chars | `["C:\\Tools\\mail-hook\\hook.py"]` |
| `cwd` | string | no | the folder of `command` when it is a path; else `<home>\connectors\<id>` | absolute existing folder | `"C:\\Tools\\teamlist"` |
| `env` | object | no | `{}` | ≤ 32 entries; names `^[A-Za-z_][A-Za-z0-9_]{0,63}$`; values ≤ 4,096 chars; MUST NOT set names starting `SH_`, nor `PATH`, `PATHEXT`, `SystemRoot`, `ComSpec`, `TEMP`, `TMP`; MUST NOT contain `{secret:…}` | `{"TEAMLIST_PROFILE":"default"}` |
| `verbStyle` | string enum | no | `email`/`messages`: `"subcommand"`; `list`: `"none"` | `subcommand` = the verb name is inserted after `args` (`<command> <args…> <verb> <verb args…>`); `none` = no verb word (a plain list command; only valid for `kind: list`) | `"none"` |
| `output` | string enum | no | `email`/`messages`: `"strict"`; `list`: `"lenient"` | `strict` = exactly one JSON document; `lenient` = one JSON document, or JSON Lines, or leading non-JSON noise before the first `{`/`[` (§3.1.6) | `"lenient"` |
| `rowsPath` | string | list only | `""` = auto-detect at preview, then frozen on Save | JSONPath subset (§3.3) | `"$.data.items"` |
| `skill` | string | no | absent | UI hint only: the skill folder name this command was built from (§4.4.2); no runtime meaning | `"team-list"` |

#### 2.4.3 Verb options (`verbs.<verb>`)

Every declared verb is an object (empty = defaults). Fields:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `args` | array | the default template of §5 for that verb | the verb's argv template (after the verb word for `subcommand` style). Replaces the default entirely. |
| `budgetSeconds` | integer | the type's `budgetSeconds` (health: `min(30, budgetSeconds)`) | per-verb override, 5-600 |
| `cacheSeconds` | integer | the type's `cacheSeconds` (`get` 120, `photo` 7 days via the avatar cache, `health` 0) | per-verb override |
| `url` | string | - | for web lists: URL template of `get` (`{id}`, `{field.<name>}`) or `health` (§4.3); same headers / auth as `web`. Shorthand for `"request": {"url": …}` |
| `request` | object | - | `source: web`: the verb's HTTP request block (§3.2.8). Required for every declared verb of a web `email` / `messages` type; optional for a web list's `get` / `health` |
| `maxPages` | integer | 10 | `list` with `{cursor}` paging (§5.10), 1-50 |
| `serverQuery` | boolean | `false` | `list` only: pass the Work search text as `{query}` and re-read (debounced 600 ms) instead of filtering locally |

Example (a mail connector whose `get` takes a named flag instead of a positional id):

```json
"verbs": { "list": {}, "get": { "args": ["--id", "{id}"] }, "attachment": {}, "health": {} }
```

### 2.5 The `web` object

| Field | Type | Req | Default | Constraints | Example |
|---|---|---|---|---|---|
| `url` | string | `list` | - | `https://` (or `http://` only for `localhost`/`127.0.0.1`/`[::1]`); template (§3.4); ≤ 4,096 chars. Not used by `email` / `messages` (their URLs are per verb, §3.2.8) | `"https://tickets.example.test/api/tickets?since={since}&page={page}"` |
| `baseUrl` | string | `email` / `messages` | - | same scheme rules as `url`; ends with `/`; request URLs starting with `/` are resolved against it and every request must stay on its origin (§3.2.8, §8.5); also the origin used by `auth: "browser"` | `"https://mail.example.test/api/v1/"` |
| `method` | string enum | no | `GET` | `GET` \| `POST` (`list`; email / messaging set it per request) | `"GET"` |
| `headers` | object | no | `{}` | ≤ 32; header names RFC 7230 tokens; values are templates and MAY contain `{secret:<NAME>}`; forbidden names: `Host`, `Content-Length`, `Cookie`, `Connection`, `Transfer-Encoding`. For email / messaging these are the common headers of every request (a request's own `headers` are merged over them) | `{"Authorization":"Bearer {secret:TOKEN}","Accept":"application/json"}` |
| `body` | string | no | `""` | POST only; template; ≤ 64 KB | `"{\"since\":\"{since}\"}"` |
| `contentType` | string | no | `application/json` when `body` starts with `{` or `[`, else `application/x-www-form-urlencoded` | | |
| `auth` | string enum | no | `none` | `none` \| `header` (headers carry `{secret:…}`; at least one header must) \| `browser` (hidden WebView2 sharing the pane's sign-in; §3.2.4) | `"header"` |
| `signInUrl` | string | no | origin of `url` (`baseUrl` for email / messaging) | `browser` only; same origin as `url` / `baseUrl`; the page opened in the right pane when a sign-in is needed | `"https://tickets.example.test/login"` |
| `format` | string enum | `list` | - | `json` \| `csv` \| `html-table` \| `html-links` (email / messaging: per request, §3.2.8) | `"json"` |
| `rowsPath` | string | `json` | `""` = auto-detect at preview, frozen on Save | JSONPath subset (§3.3) | `"$.results"` |
| `csv` | object | no | `{"delimiter":"auto","header":true}` | `delimiter` `auto`, `,`, `;`, `\t` or the pipe character; `header` boolean | |
| `table` | object | `html-table` | `{"match":"auto"}` | `match` = `auto` (first table whose header row contains every mapped column; else the largest table) \| `{"index":n}` (0-based among `<table>` elements) \| `{"selector":"<css>"}` | `{"selector":"table#queue"}` |
| `links` | object | `html-links` | `{"within":"main"}` | `within` = CSS selector of the region to collect `<a href>` from (`main`, else `body`); `sameOrigin` boolean (default `true`) | |
| `pagination` | object | no | `{"mode":"none"}` | §3.2.6 | |
| `minIntervalMs` | integer | no | `250` | 0-10,000; minimum gap between two requests of this type | |

### 2.6 Field mapping (`fields`)

`fields` maps a field name to a **selector**. A selector is a string (shorthand for `{"path": "<string>"}`) or an object:

| Key | Type | Default | Meaning |
|---|---|---|---|
| `path` | string | - | where the value is: a row-relative JSONPath-subset path for `json`/cli output (`key`, `state.name`, `assignees[0].name`, `['due date']`); a column header name for `csv` / `html-table` (case-insensitive, trimmed); for `html-table` a column header with suffix `.href` selects the first link's URL in that cell; for `html-links` only `text` and `href` exist |
| `type` | enum | by field (see below) | `string` \| `number` \| `boolean` \| `time` \| `url` |
| `format` | string | auto | `time` only: `iso` (RFC 3339 / ISO 8601, with or without zone; no zone = local time), `epoch-s`, `epoch-ms`, or a pattern using `YYYY MM DD HH mm ss` tokens. Auto tries iso, then epoch (s if < 10^11 else ms) |
| `map` | object | `{}` | value translation applied after stringifying (`{"1":"Open","2":"Closed"}`); exact match, case-sensitive |
| `default` | any | `""` | value when the path is missing or null |
| `join` | string | `", "` | an array value is joined with this (first 10 elements, then ` (+N)`) |
| `truth` | array of string | `["true","1","yes","y","unread"]` | `boolean` only: case-insensitive strings that mean true (`["false"]` inverts an `isRead`-style field into `unread`) |
| `items` | object | - | array values only: a nested mapping (key → selector, evaluated per element) that turns the array into an array of objects; used by web email / messaging payload keys such as `to`, `attachments`, `members` (§3.2.8) |
| `when` | object | - | `{"path": <path>, "equals": [<strings>]}`: use the value only when the value at `path` (row-relative) equals one of the strings (case-insensitive); otherwise the field counts as missing (for example `html` vs `text` from one `body.content` by `body.type`) |

**Canonical fields** (types are enforced after mapping; a value that cannot be converted becomes the default and adds one
notice per read: "N values of <field> could not be read as <type>"):

| Field | Type | Required | Used for |
|---|---|---|---|
| `id` | string (1-256 chars after trim) | **yes** | identity, item links, triage, item folder, watermark keys. Rows without an id are dropped (notice "N rows had no id and were skipped"). Duplicate ids: the first wins (notice). |
| `title` | string (displayed ≤ 300 chars) | **yes** (empty becomes `(no <path>)`) | row title, `{title}`, session name |
| `subtitle` | string | no | second line of a list row (shown unless Compact density) |
| `time` | time | no | age/time column, day grouping, `since` watermark, sort |
| `unread` | boolean | no | bold title + 3 px unread bar, section count |
| `url` | url (`http`/`https` only; others dropped) | no | pane navigation, `{url}`, **Open externally** |
| `body` | string (≤ 500,000 chars) | no | details renderer text block; `item.json` |
| `sender` | string | no | `{field.sender}`; email noise rules |
| `status` | string | no | status chip at the row's right end (≤ 24 chars displayed) |
| anything else | string by default | no | custom fields: details table, `columns`, `filters`, `{field.<name>}` |

Default mappings per kind: `email` and `messages` with `source: cli` map their canonical payloads (§5) to fields automatically (for example
`email`: `id`←`id`, `title`←`subject`, `sender`←`from.name`, `time`←`received`, `unread`←`unread`, `url`←`url`,
`subtitle`←`preview`); a definition MAY override entries and add custom fields read from each payload item's `extra`
object (`"fields":{"priority":"extra.priority"}`). With `source: web` the request blocks' `map` objects first build the
same canonical payloads from the HTTP responses (§3.2.8); `fields` then works exactly as for `cli`. `list` has no implicit mapping except `id`/`title` auto-guess at
preview (§4.4.4).

### 2.7 Filters (chips)

`filters[]`: each entry produces one chip group in the section header.

| Field | Type | Req | Default | Constraints |
|---|---|---|---|---|
| `field` | string | yes | - | a mapped field name, or for email the built-ins `triaged`, `cc`, `read`, `noise` (§4.1.5) |
| `label` | string | no | the field name | ≤ 24 chars; tooltip |
| `values` | array of string | no | `[]` = **auto**: one chip per distinct value seen in the current data (most frequent first, ≤ 12; the rest under **More ▾**) | ≤ 20 fixed values; a fixed value with no rows still shows (count 0) |
| `labels` | object | no | `{}` | value → chip text (≤ 24 chars) |
| `mode` | enum | no | `include` | `include` (show rows whose value is one of the ON chips; no chip ON = show all) \| `exclude` (hide rows whose value is ON; email include chips are of this family, see §4.1.5) |
| `default` | array of string | no | `[]` | the chips ON when the section starts (overridden by Settings ▸ Connectors ▸ Default filters, §7.12) |
| `match` | enum | no | `exact` | `exact` \| `prefix` (chip `In` matches `In progress`) |

Chips show counts in parentheses (`Open (12)`). Clicking toggles a chip for this run only. Filter state never triggers a
read; filtering is local over the last result.

### 2.8 Secrets (`secrets[]`)

| Field | Type | Req | Constraints | Example |
|---|---|---|---|---|
| `name` | string | yes | `^[A-Z][A-Z0-9_]{0,31}$`, unique in the type | `"TOKEN"` |
| `label` | string | yes | ≤ 60 chars | `"API token"` |
| `help` | string | no | ≤ 300 chars plain text; MAY contain one https link shown as "Where do I get this?" | `"Create a read-only token in your profile settings."` |
| `required` | boolean | no | default `true`; a missing required secret makes reads fail with `auth` / "Sign-in needed" without starting the connector | `true` |

Storage: Windows Credential Manager generic credential, target **`SimpleHarness:<typeId>:<name>`**, user name
`SimpleHarness`, persistence `CRED_PERSIST_LOCAL_MACHINE`. Delivery: cli → env var `SH_SECRET_<NAME>` of that one process;
web → `{secret:<NAME>}` substitution in headers / body / URL (URL use is discouraged and warned in the editor:
"Secrets in a URL can end up in server logs. Prefer a header."). Full rules §8.2.

### 2.9 Pane lock and site chrome

- `lockPaneToItemUrl: true` (requires `url` or `itemUrl`): when an item opens in the embedded browser, top-level
  navigations stay in the pane only when the target URL starts with the item URL (path prefix, same origin), with one of
  `lockAllow[]`, or is a redirect chain that returns to the item URL within 30 s (sign-in round-trips). Anything else is
  cancelled in the pane and offered through **Open this link outside Simple Harness?**. A bar under the pane toolbar reads
  **"Locked to <title>. Links elsewhere open in your browser."**
- `hideSiteChromeCss`: CSS injected at document start ONLY on pages of the item URL's origin while the item is shown. It
  must fail open (a syntax error or missing selector changes nothing). The pane toolbar gets a toggle **Site navigation**
  that removes the CSS for that artifact (and reloads). The CSS is sanitised: `@import`, `url(`, `expression(` and
  `behavior:` are refused at save ("This CSS may load other files and is not allowed.").

### 2.10 Item folder template (`itemFolder`)

Tokens: `{type}` (type id), `{id}` (item id), `{slug}` (slug of the title), `{field.<name>}`, `{date}` (YYYY-MM-DD of
▶). After expansion the result is slugged again per path segment: lower-case ASCII letters and digits kept, every other
run → `-`, trimmed of `-`, each segment ≤ 40 chars, at most 2 segments (`\` separates), empty → `item`. Must stay
inside `<ws>` (no `..`, no drive, no UNC). Default `{type}-{slug}` gives `<ws>\tickets-printer-on-floor-3-jams`.
Clash and reuse rules: §7.6.

### 2.11 Complete examples (neutral)

A list via web URL:

```json
{
  "schemaVersion": 1, "id": "tickets", "label": "Team tickets", "kind": "list", "source": "web",
  "icon": "ticket_diagonal", "refreshMinutes": 15, "budgetSeconds": 60,
  "web": {
    "url": "https://tickets.example.test/api/v2/tickets?assigned=me&page={page}",
    "headers": { "Authorization": "Bearer {secret:TOKEN}", "Accept": "application/json" },
    "auth": "header", "format": "json", "rowsPath": "$.data[*]",
    "pagination": { "mode": "page", "start": 1, "maxPages": 5 }
  },
  "fields": { "id": "number", "title": "summary", "status": "state", "time": { "path": "updated", "type": "time" },
              "url": "links.self", "owner": "owner.display" },
  "columns": ["owner"],
  "filters": [ { "field": "status", "values": ["New", "Open", "Waiting"], "default": ["Open"] } ],
  "lockPaneToItemUrl": true,
  "secrets": [ { "name": "TOKEN", "label": "API token" } ],
  "startupPrompt": "Look at ticket {item}: {title} ({url}) and tell me what it needs from me."
}
```

A custom email type:

```json
{
  "schemaVersion": 1, "id": "team-mail", "label": "Team mail", "kind": "email", "source": "cli",
  "cli": { "command": "python", "args": ["C:\\Tools\\mail-hook\\hook.py"] },
  "verbs": { "list": {}, "get": {}, "attachment": {}, "health": {} },
  "email": { "sinceDays": 7, "folders": ["inbox"] },
  "noise": { "rules": [ { "id": "auto", "label": "Automatic replies", "field": "subject", "pattern": "^(automatic reply|out of office)" } ] },
  "secrets": [ { "name": "PASSWORD", "label": "Mailbox app password" } ]
}
```

A custom text messaging type:

```json
{
  "schemaVersion": 1, "id": "team-chat", "label": "Team chat", "kind": "messages", "source": "cli",
  "cli": { "command": "C:\\Tools\\chat-hook\\chat-hook.exe" },
  "verbs": { "conversations": {}, "messages": {}, "directory": {}, "photo": {}, "health": {} },
  "messages": { "lastN": 10, "batch": true }
}
```

A custom email type read from a web API (`source: "web"`, one request per verb, §3.2.8):

```json
{
  "schemaVersion": 1, "id": "web-mail", "label": "Web mail", "kind": "email", "source": "web",
  "web": { "baseUrl": "https://mail.example.test/api/v1/", "auth": "header",
           "headers": { "Authorization": "Bearer {secret:TOKEN}", "Accept": "application/json" } },
  "verbs": {
    "list": { "request": { "url": "/messages?since={since}&cursor={cursor}", "rowsPath": "$.messages[*]",
      "pagination": { "mode": "cursor", "cursorPath": "$.next" },
      "map": { "id": "id", "subject": "subject", "from.name": "from.name", "from.address": "from.email",
               "received": "receivedAt", "unread": { "path": "read", "type": "boolean", "truth": ["false"] },
               "hasAttachments": "hasFiles", "preview": "snippet" } } },
    "get": { "request": { "url": "/messages/{id}",
      "map": { "html": { "path": "body.content", "when": { "path": "body.type", "equals": ["html"] } },
               "text": { "path": "body.content", "when": { "path": "body.type", "equals": ["text"] } },
               "to": { "path": "to[*]", "items": { "name": "name", "address": "email" } },
               "attachments": { "path": "files[*]", "items": { "id": "id", "name": "fileName", "size": "bytes",
                                                              "contentType": "mime", "inline": "isInline", "cid": "contentId" } } } } },
    "attachment": { "request": { "url": "/messages/{id}/files/{attId}/content", "response": "binary" } },
    "health": { "request": { "url": "/me" } }
  },
  "email": { "sinceDays": 7 },
  "notify": "unread", "cacheDays": 30,
  "secrets": [ { "name": "TOKEN", "label": "API token" } ]
}
```

A custom text messaging type read from a web API:

```json
{
  "schemaVersion": 1, "id": "web-chat", "label": "Web chat", "kind": "messages", "source": "web",
  "web": { "baseUrl": "https://chat.example.test/api/", "auth": "header",
           "headers": { "Authorization": "Bearer {secret:TOKEN}" } },
  "verbs": {
    "conversations": { "request": { "url": "/conversations?page={page}", "rowsPath": "$.value[*]",
      "pagination": { "mode": "page", "start": 1, "maxPages": 20 },
      "docMap": { "me.id": "$.me.id", "me.name": "$.me.name" },
      "map": { "id": "id", "title": "topic",
               "type": { "path": "kind", "map": { "direct": "one-on-one", "group": "group", "call": "meeting", "channel": "channel" } },
               "members": { "path": "members[*]", "items": { "id": "userId", "name": "displayName" } },
               "lastActivity": "updatedAt", "avatar.userId": "members[0].userId", "url": "webLink" } } },
    "messages": { "request": { "url": "/conversations/{convId}/messages?top={last}&since={since}", "rowsPath": "$.value[*]",
      "map": { "id": "id", "time": "createdAt", "from.id": "sender.id", "from.name": "sender.name",
               "html": "content", "url": "webLink" } } },
    "photo": { "request": { "url": "/users/{userId}/photo", "response": "binary" } },
    "health": { "request": { "url": "/me" } }
  },
  "messages": { "lastN": 10 },
  "notify": "unread",
  "secrets": [ { "name": "TOKEN", "label": "API token" } ]
}
```

---------------------------------------------------------------------------------------------------------------------

## 3. Source adapters

### 3.1 `cli` adapter

#### 3.1.1 Invocation

The backend spawns the connector with Rust `std::process::Command`; **never through a shell** for `.exe` targets.

| Aspect | Rule |
|---|---|
| argv | `[command] + expand(cli.args) + ([verb] if verbStyle=subcommand) + expand(verbs.<verb>.args or the default template)`. Each element is ONE argument; a substituted value is never split, never re-parsed, and may contain spaces or quotes. Rust's Windows argument quoting (MSVCRT rules) is used to build the command line. |
| Working directory | `cli.cwd` (default §2.4). Must exist; else error `not_installed` "The connector's folder does not exist: <path>". |
| Window | `CREATE_NO_WINDOW` (0x08000000); no console ever flashes. |
| stdin | closed (`Stdio::null()`). Connectors MUST NOT prompt. |
| stdout / stderr | both piped, read on their own threads; after the process ends (or is killed) the reader threads are joined with a 3 s cap (a grandchild holding the pipe cannot hang the harness). |
| Encoding | stdout and stderr are decoded as UTF-8 (a leading BOM is stripped; invalid sequences become U+FFFD and add the notice "The connector printed text that is not UTF-8."). |
| Process tree | the child is assigned to a **Job object** with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` at spawn (before it can start children; spawn suspended, assign, resume). At the budget, or when the harness exits, the job is terminated: the whole tree ends. Error text: `timed out after N s (ended by Simple Harness)`. |
| Priority | `BELOW_NORMAL_PRIORITY_CLASS`, so a busy connector does not stall the UI. |
| Exit | the harness waits for exit, polling every 10 ms for the first 2 s, then every 50 ms. |

#### 3.1.2 Command resolution and script types

- An absolute `command` must exist and be a file. A bare name is resolved on the harness's `PATH` with `PATHEXT` at call
  time (so a later installed tool is found); not found → error `not_installed` "The connector's program was not found:
  <name>". Resolution result is shown in the editor's Test panel.
- `.exe` and `.com`: spawned directly.
- `.cmd` / `.bat`: run as `"%ComSpec%" /d /s /c "<quoted command line>"` ONLY when no expanded argument contains any of
  `& | < > ^ % ! " ( )` or a line break; otherwise the call is refused with `bad_args` "This value cannot be passed safely
  to a batch file. Use an .exe or a script host." (batch files are parsed by cmd.exe; see §8.3).
- `.ps1`: refused at save ("Run PowerShell scripts through pwsh.exe -NoProfile -File <script>."). Recommended form:
  `command: "pwsh"`, `args: ["-NoProfile","-NonInteractive","-File","C:\\Tools\\x\\hook.ps1"]`.
- `.py`: refused as `command`; use `command: "python"` (or the venv's `python.exe`) with the script as the first arg.
  When `command` is a bare `python`/`python3`/`py`, the harness substitutes the configured Python (`config.json
  pythonExe`, auto-resolved ≥ 3.11) and adds `PYTHONIOENCODING=utf-8` and `PYTHONUTF8=1`.
- `.lnk`, `.scr`, `.msi`, `.vbs`, `.js`, `.hta`: refused at save.

#### 3.1.3 Environment

The child's environment is the harness's environment, **minus** the stripped set, **plus** the injected set.

Stripped (never passed): every `SH_*` variable of the harness itself (`SH_HOME` included), `SH_ASK_DIR`, `SH_ASK_MODE`,
`SH_ASK_TIMEOUT`, `SH_SESSION_ID`, `SH_ACP_OWNER`, `COPILOT_AGENT_SESSION_ID`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`,
`GH_TOKEN`, `GITHUB_TOKEN`, `COPILOT_GITHUB_TOKEN`, `WEBVIEW2_*`.

Injected:

| Variable | Value |
|---|---|
| `SH_PROTOCOL` | `1` (the contract version of this document) |
| `SH_TYPE_ID` | the work-type id |
| `SH_KIND` | `email` \| `messages` \| `list` |
| `SH_VERB` | the verb being called (`list` for a `verbStyle: none` list command) |
| `SH_BUDGET_S` | the call's budget in whole seconds (§6.1) |
| `SH_DEADLINE_MS` | Unix epoch milliseconds at which the harness will end the process |
| `SH_WORKSPACE` | the window's project folder `<ws>` |
| `SH_STATE_DIR` | `<home>\connectors\<typeId>\state` (created; the connector's own persistent cache; survives updates; removed with the type) |
| `SH_TEMP_DIR` | `<home>\connectors\<typeId>\tmp\<call-id>` (created empty; deleted after the call; §6.12) |
| `SH_LOCALE` | the UI locale (`en-US`) |
| `SH_TZ` | the Windows time zone id (`W. Europe Standard Time`) |
| `SH_SECRET_<NAME>` | one per declared secret that is set, ONLY for this process (§8.2) |
| `PYTHONIOENCODING`, `PYTHONUTF8` | `utf-8`, `1` (always; harmless for non-Python) |
| `cli.env` entries | as defined (non-secret) |

A connector SHOULD finish by `SH_DEADLINE_MS − 5000` and return what it has with `partial: true` (§5.9) rather than be
killed.

#### 3.1.4 Argument templating

An argv template element is:

- a **string**: placeholders `{token}` are replaced; literal braces are written `{{` and `}}`. An unknown token is a
  save-time error ("Unknown placeholder {x}."). An element that expands to an empty string is KEPT as an empty argument
  only if the template had text besides the placeholder; an element that is exactly one placeholder expanding to empty is
  dropped.
- an **optional group**: a JSON array of strings, e.g. `["--folder", "{folder}"]`. The group is emitted only if every
  placeholder in it expands to a non-empty value; otherwise all its elements are dropped.
- a **repeat group**: an optional group containing a token with `*` (`["--folder", "{folder*}"]`): the group is emitted
  once per value of that list token, in order; no values → dropped.

Tokens available to cli argv templates (value types are strings; times are UTC RFC 3339 with `Z`, e.g.
`2026-11-29T00:00:00Z`):

| Token | Verbs | Value |
|---|---|---|
| `{since}` | list, messages | start of the window: email = now − `email.sinceDays` days (midnight local, as UTC); messages = per conversation, the newest message time already held (omitted on first read); list = time of the last successful read (empty on the first read and on F5) |
| `{sinceDays}` | list | email `sinceDays` as an integer |
| `{folder}`, `{folder*}` | list (email) | one / each entry of `email.folders` |
| `{id}` | get, attachment | the item id |
| `{attId}` | attachment | the attachment id |
| `{dest}` | attachment, photo | a harness-chosen absolute file path inside `SH_TEMP_DIR` (§5.4) |
| `{convId}` | messages | the conversation id (per-conversation mode) |
| `{convsFile}` | messages | path of a JSON file listing the conversations (batch mode, §4.2.3) |
| `{last}` | messages | `messages.lastN` |
| `{query}` | directory, list | directory: the picker's search text (empty = full directory); list: the section filter text only when the definition sets `"serverQuery": true` on the list verb |
| `{userId}` | photo | the user id |
| `{cursor}` | list | the `nextCursor` of the previous page (§5.10); empty on the first page |
| `{page}`, `{pageSize}` | list | page number / size for cli pagination (same semantics as §3.2.6) |
| `{workspace}`, `{typeId}` | all | `<ws>`, the type id |

`{secret:<NAME>}` is NOT allowed in cli templates (process command lines are visible to other processes); save refuses it:
"Secrets reach a command only as environment variables (SH_SECRET_<NAME>)."

#### 3.1.5 Exit codes

| Exit | Meaning when stdout has no valid error envelope |
|---|---|
| 0 | success; stdout MUST be the result document |
| 2 | `bad_args` (the connector did not understand the arguments) |
| 3 | `unavailable` (the source cannot be reached right now) |
| 4 | `auth` (sign-in / secret missing, rejected or expired) |
| 5 | `not_found` (the item / conversation does not exist) |
| 6 | `unsupported` (the verb is not implemented) |
| 7 | `rate_limited` |
| other non-zero | `internal` |

A valid JSON error envelope on stdout wins over the exit code. Exit 0 with an envelope is an error. A non-zero exit with a
valid NON-error document on stdout is accepted as success with the notice "The connector exited with code N but returned
data." (keeps lenient tools usable).

#### 3.1.6 stdout: exactly one JSON document

- `strict` (`email`, `messages`, and every `health`, `get`, `attachment`, `photo`, `directory` call): stdout, trimmed,
  MUST parse as one JSON value. Anything else is error `protocol` "The connector's output was not understood (not one JSON
  document)." with the first 200 redacted characters in Details.
- `lenient` (`list` verb of `kind: list` only), tried in order: (1) the whole trimmed text as one JSON value; (2) JSON
  Lines: every non-empty line starting with `{` or `[` parses → the array of those values (a single line → that value);
  (3) skip leading noise up to the first `{` or `[` and parse the rest as one value. Otherwise `protocol`.
- An empty stdout with exit 0 is a protocol error for every verb except `list` of `kind: list`, where it means zero rows
  and adds the hint "The command printed nothing (does it need a --json flag?)".
- Size caps (bytes of stdout): `health`, `attachment`, `photo` 64 KB; `get` 16 MB; everything else 8 MB. Over the cap the
  read fails with `too_large` "The connector returned more than N MB." (the process is ended at once).

#### 3.1.7 Error envelope

```json
{ "error": { "code": "auth", "message": "The token was rejected.", "retryable": false,
             "retryAfterSeconds": 0, "details": { "status": 401 } } }
```

| Key | Type | Req | Rule |
|---|---|---|---|
| `code` | string enum | yes | `unavailable`, `auth`, `not_found`, `bad_args`, `rate_limited`, `timeout`, `unsupported`, `too_large`, `protocol`, `not_installed`, `internal`. Unknown codes are treated as `internal`. |
| `message` | string | yes | ≤ 400 chars, one sentence for a person; redacted before display and logging |
| `retryable` | boolean | no | default: `true` for `unavailable`, `rate_limited`, `timeout`, `internal`; `false` otherwise |
| `retryAfterSeconds` | integer | no | 0-3600; honoured by the backoff (§6.4) |
| `details` | object | no | ≤ 4 KB; scalar values only; shown under Details ▸ after redaction; never content |

Compatibility forms (also accepted): `{"error": "<text>"}` (a string). A text that starts with `unavailable:` (case
insensitive) maps to code `unavailable` with the rest as message; `auth:` → `auth`; `not found:` → `not_found`; any other
string → `internal`. A missing Python module (`No module named '<pkg>'` in the message or stderr) maps to code
`not_installed` with `details.pythonPackage = "<pkg>"` (UI §7.14).

#### 3.1.8 stderr

Captured (last 64 KB kept in memory). Never parsed for data. On an error outcome the last 400 redacted characters are
shown under Details ▸ and written to the provider log as `stderrTail`; on success stderr is discarded. Connectors SHOULD
write diagnostics to stderr, never to stdout.

#### 3.1.9 `_log` side channel

A result object MAY contain a top-level `_log` value (object or array). The backend removes it before any other
processing, redacts every string in it (§6.9), caps it at 8 KB serialised (cut with `"_truncated": true`) and appends it as
one line `{t, typeId, verb, log}` to `<home>\logs\providers-notes.jsonl`. `_log` MUST contain ids, counts and timings only,
never message text, subjects or names (connector authors' responsibility; the harness additionally drops any string value
longer than 200 chars).

### 3.2 `web` adapter

#### 3.2.1 Requests

- HTTP client: the backend's own HTTP path with the **native Windows TLS** stack / SChannel (the reference build uses
  the Windows built-in `curl.exe` with headers on stdin and redirects followed by the backend, 03 §7.2). TLS ≥ 1.2,
  certificate validation against the **Windows certificate store** (so corporate roots work); there is no option to
  disable validation. HTTP/2 allowed.
- `User-Agent: SimpleHarness/<version> (+connector <typeId>)`. `Accept` defaults by format (`application/json`,
  `text/csv, text/plain`, `text/html`) unless a header overrides it. `Accept-Encoding: gzip, deflate, br`.
- Redirects: followed up to **5**. `https → http` is refused (`unavailable` "The site redirected to an insecure
  address."). A redirect to another origin drops `Authorization` and every header whose template contained `{secret:…}`.
- Per-request timeout = the remaining call budget. No retries inside a call except one retry after `Retry-After` when the
  wait fits the remaining budget (§3.2.7).
- Response cap: **10 MB** after decompression per page; over → `too_large`. Binary responses of web email / messaging
  (`attachment`, `photo`) have their own caps (§3.2.8). Charset from `Content-Type`, else UTF-8 (BOM
  respected).
- HTTP status mapping: 2xx ok; 401, 403 → `auth`; 404, 410 → `not_found` (`list` → `unavailable` "The address returned
  404."; `photo` → `{ "none": true }`); 408, 504 → `timeout`; 429 → `rate_limited`; other 5xx → `unavailable` (retryable); other 4xx → `bad_args`.
  A 2xx body that does not match `format` → `protocol`.

#### 3.2.2 URL and body templating

The same tokens as §3.1.4 where they make sense (`{since}`, `{sinceDays}`, `{page}`, `{pageSize}`, `{offset}`, `{cursor}`,
`{query}`, `{typeId}`; per-verb requests add `{id}`, `{attId}`, `{attUrl}`, `{convId}`, `{last}`, `{userId}`,
`{photoUrl}`, `{field.<name>}`, §3.2.8) plus `{secret:<NAME>}`. Values are **percent-encoded** (RFC 3986 unreserved kept) when substituted
into a URL, **JSON-string-escaped** (without quotes) inside a JSON body, form-encoded in a form body, and inserted
verbatim (CR/LF refused) into header values. Optional parts in a URL use the query-parameter rule: a parameter whose value
is exactly one placeholder that expands to empty is removed with its `&`/`?`. The expanded URL must keep the origin of the
template (a token cannot change scheme, host or port; validated after expansion).

#### 3.2.3 `auth`

| Value | Behaviour |
|---|---|
| `none` | no credentials; no cookies (the HTTP client has no cookie store across calls). |
| `header` | `{secret:<NAME>}` placeholders in headers are filled from Credential Manager just before sending. A missing required secret → `auth` "Sign-in needed: <label> is not set." without any request. |
| `browser` | §3.2.4. |

#### 3.2.4 `auth: "browser"` (hidden WebView2 read)

For sites that only accept the user's interactive sign-in (SSO cookies). It reuses the right pane's WebView2 **user data
folder** (same profile, so a sign-in done in the pane applies; Windows-account SSO enabled through
`--enable-features=msSingleSignOnOSForPrimaryAccountIsShared`).

1. The backend creates a **hidden** WebView2 window (not shown in the taskbar), at most **2** at a time app-wide (others
   queue within their budget).
2. `format: json` / `csv` (and every request of a web email / messaging type): navigate to the definition's **origin** root (or `signInUrl`), wait for `DOMContentLoaded`, then
   run `fetch(<url>, {method, headers (non-secret only), body, credentials: "include"})` in the page and return
   `{status, headers, text}` to the backend through a one-shot message channel (binary responses: `{status, headers,
   base64}`, same size caps, §3.2.8). Headers containing secrets are refused at
   save when `auth` is `browser`.
3. `format: html-table` / `html-links`: navigate to the URL and, after load, inject the harness's extraction script, which
   first scrolls lazily loaded / virtualised lists to the end (silent for up to **20 s**, stops at 500 rows), then returns
   the tables / links as JSON.
4. **Sign-in detection** (proven timings): if the page settles on another origin than the definition's (an identity
   provider) for **40 s**, or shows a visible password / e-mail / user-name box for **12 s**, the read ends with code
   `auth`, `details.signin = true`, message "Sign-in needed. Open the page in the pane and sign in." The extraction
   script is NEVER injected on a page of another origin (injecting into an identity provider's page breaks silent
   sign-in).
5. **Origin restriction**: the hidden WebView2 cancels every top-level navigation that is not the definition's origin,
   its redirect chain during sign-in, or `lockAllow[]` prefixes; it never opens new windows; downloads are cancelled;
   permission requests (camera, notifications…) are denied.
6. The window is destroyed after each call (no long-lived hidden browsers). Budget clamp: 10-180 s for browser reads
   (`budgetSeconds` above 180 is clamped for this adapter, and the editor says so).

#### 3.2.5 Response formats

- `json`: parse; apply `rowsPath` (§3.3); each selected element is a row. A selected value that is an object (not an
  array) is treated as a one-row list. Scalar arrays become rows `{"value": <scalar>}`.
- `csv`: RFC 4180 (quoted fields, doubled quotes, CRLF or LF). `delimiter: auto` picks the one of `,` `;` `\t` `|` that
  gives the most consistent column count over the first 20 lines. `header: true` → the first row names the columns
  (duplicates get ` (2)`); `false` → `c1..cN`. Rows with fewer cells are padded; extra cells dropped (notice once).
- `html-table`: parsed with an HTML5 parser (no script execution when `auth` is not `browser`). Table selection per
  `table.match`. Header names from the `<thead>` `<th>` cells, else the first row; `colspan` repeated; cell value =
  trimmed text content with whitespace collapsed; for each cell the first `<a href>` is exposed as `<column>.href`
  (absolute URL resolved against the page URL). If no table is found → `protocol` "No table found on the page."
- `html-links`: every `<a href>` inside `links.within` (default `main`, else `body`) with non-empty text → rows
  `{text, href}`; `sameOrigin: true` keeps only same-origin links; duplicates by `href` removed; `javascript:` and
  `mailto:` dropped. Default mapping `id`←`href`, `title`←`text`, `url`←`href`. (This is the form the My items "web page" connector
  takes, §4.3.)

#### 3.2.6 Pagination (`web.pagination`)

| Field | Type | Default | Meaning |
|---|---|---|---|
| `mode` | enum | `none` | `none` \| `nextLink` \| `page` \| `offset` \| `cursor` |
| `nextPath` | string | - | `nextLink`: JSONPath-subset to the next URL in the body, or the literal `"header"` = the RFC 8288 `Link: <…>; rel="next"` header |
| `start` | integer | 1 (`page`), 0 (`offset`) | first `{page}` / `{offset}` |
| `pageSize` | integer | 50 | `{pageSize}`; also the `offset` step |
| `cursorPath` | string | - | `cursor`: JSONPath-subset to the next cursor in the body; `{cursor}` is empty on the first request |
| `maxPages` | integer | 10 | 1-50 |

Stop conditions (any): `maxPages` reached; total rows ≥ `maxRows` (≤ 500; result `truncated: true`, notice
"Showing the first N rows."); a page with 0 rows; for `page`/`offset` a page with fewer rows than `pageSize`; no next link
/ cursor; a next link on another origin (notice "Stopped at a link to another site."); the same next URL / cursor twice;
the budget would be exceeded by another request (result `partial: true`). Pages are fetched **sequentially** with at
least `minIntervalMs` between requests.

#### 3.2.7 Rate limits

On 429 or 503 with `Retry-After` (seconds or HTTP date): if the wait is ≤ 10 s and fits the remaining budget, wait and
retry that request once; else end the call with `rate_limited`, `retryAfterSeconds` from the header. Without
`Retry-After`, no in-call retry. The section backoff then uses `max(retryAfterSeconds, next backoff step)` (§6.4).

#### 3.2.8 Per-verb requests (web email and web messaging)

A `kind: "email"` or `kind: "messages"` type with `source: "web"` reads through **one HTTP request per verb**. The `web`
object carries what every request shares (`baseUrl`, `auth`, `signInUrl`, common `headers`, `minIntervalMs`); `web.url`
and `web.format` are not used. Each declared verb carries a **request block** in `verbs.<verb>.request`, which turns the
HTTP response into the verb's canonical payload (§5), so everything downstream (field mapping, renderers, triage, noise,
watermarks, notifications, work cache) is identical for `cli` and `web`. Every rule of §3.2.1-§3.2.7 (TLS, redirects,
templating, `auth` none / header / browser, pagination, rate limits) applies to each request, and every runtime rule of
§6 applies to each verb call: one budget per call (§6.1), single-flight per verb and expanded parameters (§6.2), memory
cache (§6.8.1), concurrency (§6.7), backoff (§6.4), the 500-row cap (§3.2.6), logging and redaction (§6.9).

**Request block** (`verbs.<verb>.request`):

| Field | Type | Default | Constraints / meaning |
|---|---|---|---|
| `url` | string | required | URL template (§3.2.2) using the verb's tokens (tables below); a value starting with `/` is resolved against `web.baseUrl`; after expansion it must be on the origin of `baseUrl` (only `{attUrl}` / `{photoUrl}` may lead elsewhere, §8.5) |
| `method` | enum | `GET` | `GET` \| `POST` |
| `headers` | object | `{}` | merged over `web.headers` (same rules as §2.5; `{secret:<NAME>}` with `auth: "header"`) |
| `body` | string | `""` | POST only; template; ≤ 64 KB; `contentType` as in §2.5 |
| `response` | enum | `json`; `attachment` and `photo`: `binary` | `json` \| `binary` (the body is the file) \| `json-base64` (`attachment` only: a JSON document whose `dataPath` holds the file as base64) |
| `rowsPath` | string | `"$"` | array verbs (`list`, `conversations`, `messages`, `directory`): JSONPath subset (§3.3) selecting the rows |
| `objectPath` | string | `"$"` | `get`: JSONPath to the one object |
| `dataPath` | string | - | `json-base64`: path to the base64 string |
| `docMap` | object | `{}` | payload keys read from the whole document rather than a row: `me.id`, `me.name`, `me.addresses` (email `list`), `complete` (`conversations`, `directory`) |
| `map` | object | `{}` | payload key → selector (§2.6) evaluated per row (or on the object): which response value fills each key of the verb's payload (§5.2-§5.8). Dotted keys address nested payload keys (`from.name`, `avatar.userId`); array keys (`to`, `cc`, `bcc`, `attachments`, `inline`, `members`) take a selector with `items` |
| `pagination` | object | `{"mode":"none"}` | §3.2.6; array verbs only |
| `sinceFormat` | enum | `iso` | how `{since}` is written: `iso` (RFC 3339 UTC) \| `iso-date` (`YYYY-MM-DD`) \| `epoch-s` \| `epoch-ms` |
| `maxBytes` | integer | `attachment` 50 MB, `photo` 2 MB | binary verbs only; may lower the cap, never raise it |

**Custom email (web)**:

| Verb | Required | Tokens | Response → payload |
|---|---|---|---|
| `list` | yes | `{since}`, `{sinceDays}`, `{folder}` (one request chain per entry of `email.folders`, results merged and sorted newest first; no folders = one chain without it), `{page}`, `{pageSize}`, `{offset}`, `{cursor}` | `json`; each row → one §5.2 item. Must map `id`, `subject`, `received` and `from.name` or `from.address`; `unread` unmapped = every message reads as not unread (the editor warns "No unread field: no message will show as unread."); `docMap` may supply `me.addresses` |
| `get` | yes | `{id}`, `{field.<name>}` of the row | `json`; the object → §5.3. Must map `html` or `text`; keys not mapped are taken from the list row. `attachments` items: `id`, `name`, `size`, `contentType`, `inline`, `cid`, `url` (→ `{attUrl}`) |
| `attachment` | no | `{id}`, `{attId}`, `{attUrl}` | `binary` (file name from the mapped `name`, else `Content-Disposition`, else `attachment`; type from `Content-Type`) or `json-base64` (`map` may name `name` / `contentType`) |
| `health` | no | - | any 2xx = `ok`; `map` may read `message` and `account` from a JSON body. Without `health`, **Test** runs a one-page `list` |

**Custom text messaging (web)**:

| Verb | Required | Tokens | Response → payload |
|---|---|---|---|
| `conversations` | yes | `{page}`, `{pageSize}`, `{offset}`, `{cursor}` | `json`; rows → §5.5 conversations. Must map `id` and `title`; `type` usually needs a `map` translation (unknown → `group`); `docMap` supplies `me.id` / `me.name` (or the definition sets `messages.me`) and `complete` |
| `messages` | yes | `{convId}`, `{last}`, `{since}` (omitted on a conversation's first read) | `json`; rows → §5.6 messages. Must map `id`, `time`, `from.name` and `text` or `html`. One request per watched conversation: there is no batch mode for web (`messages.batch` is ignored); at most `messages.concurrency` requests in flight, each started ≥ `minIntervalMs` after the previous one, each within `perConversationSeconds`; a request still running at the overall budget is abandoned and its conversation is `timedOut` (§4.2.3). A 404 is that conversation's `not_found` failure (§4.2.6) |
| `directory` | no | `{query}` (≥ 2 characters, §5.7) | `json`; rows → §5.7 entries |
| `photo` | no | `{userId}`, `{photoUrl}` (the conversation's mapped `avatar.url`) | `binary` image; 404 or an empty body → `{ "none": true }` (initials, cached 7 days); the bytes must start with a PNG, JPEG, GIF, WebP or BMP signature whatever the `Content-Type` says, else the photo fails (`.fail`, retried after 1 day) |
| `health` | no | - | as for email; without `health`, **Test** runs `conversations` (first page) |

**Binary responses** (`attachment`, `photo`): the backend streams the body to `SH_TEMP_DIR\att.bin` / `photo.bin`
(§6.12); above `maxBytes` the transfer is aborted, the partial file deleted and the call ends `too_large` ("The file is
larger than N MB."). `json-base64` responses may be up to `maxBytes × 1.4 + 64 KB` (an exception to the 10 MB cap).
The harness, not a connector, wrote the file, so the `{dest}` check of §5.4 is implicit; every other rule of §5.4, §5.7
and §8.7 (regular file, size, sanitised name, save without overwriting, preview rules, avatar store) applies unchanged.

**Inline images** (email `get`): `inline` items with `dataBase64` are used as received; an attachment with
`inline: true` and a `cid` but no data is fetched through the `attachment` request when the message is shown, within the
1.5 MB inline total (§5.3); a failed fetch shows the placeholder "Image not shown (too large)".

**Validation at save**: every required verb has a `request.url`; every required payload key is mapped ("<verb>: map
<key> to a field of the response."); `{secret:…}` only in headers / body / URL with `auth: "header"`; templates use only
the verb's tokens ("Unknown placeholder {x}."); `rowsPath`, `objectPath`, `dataPath` and every selector path are valid
JSONPath subsets (§3.3). The editor's per-verb **Test** (§7.16) proposes `rowsPath` and a `map` by key-name matching
(for example `subject`/`title`, `from`/`sender`, `received`/`receivedAt`/`date`, `isRead` inverted with `truth: ["false"]`);
the user confirms it before Save.

**Logging**: one provider-log line per verb call (`src: "web"`, URL as origin + path template, status codes, rows,
bytes); messages per-conversation entries carry ids only (§6.9).

### 3.3 JSONPath subset (rows paths, field paths, next links, cursors)

Grammar (whitespace not allowed except inside quoted names):

```
path      := root? segment*
root      := "$"                         ; optional; a path without "$" is relative to the current value
segment   := "." name | "[" index "]" | "[" quoted "]" | "[*]" | ".*"
name      := [A-Za-z_$][A-Za-z0-9_$-]*
index     := "-"? [0-9]+                 ; negative = from the end
quoted    := "'" ( [^'\\] | "\\'" | "\\\\" )* "'"   ; also "…" with double quotes
```

Semantics: evaluation over a JSON value; `[*]` / `.*` fan out over array elements / object values (in document order);
a missing name or out-of-range index yields nothing (not an error). A **rows path** must yield either one array (its
elements are the rows) or several values (they are the rows), e.g. `$.groups[*].members[*]` flattens. A **field path**
evaluated against a row takes the FIRST value it yields. Not supported (save-time error "Only simple paths are
supported: names, [n], ['name'] and [*]."): filters `[?()]`, recursive descent `..`, slices `[a:b]`, unions `[a,b]`,
functions.

Shorthand: `""`, `"$"` = the document itself. The dotted form `data.items` is accepted (it is a valid relative path).

**Auto-detect** (editor preview only, never at run time): collect every array that looks like rows (non-empty and at
least half of its elements are objects, or all scalars) to depth 4, with its path; propose the one with the most rows,
ties to the shallower path; offer the others in a dropdown "Rows: `<path>` (N)". The chosen path is frozen into the
definition on Save.

### 3.4 Item URL templates (`itemUrl`)

Tokens `{field.<name>}` and `{id}` (percent-encoded per path segment / query value), `{typeId}`. The result must be
`http(s)`; else the item has no URL. Applied only when the mapped `url` is empty.

---------------------------------------------------------------------------------------------------------------------

## 4. Hook kinds

Common to all four: a work type becomes one **section** of the left pane's Work mode (§7.1), rows support click / ▶ / ＋ /
drag (§7.2), each read follows §6, items are addressable as `item:<typeId>/<itemId>` (§7.9), and each type has its own
instruction category (§7.8).

### 4.1 Custom email (`kind: "email"`, `source: "cli"` or `"web"`)

#### 4.1.1 Definition block `email`

| Field | Type | Default | Constraints | Meaning |
|---|---|---|---|---|
| `sinceDays` | integer | 7 | 1-90 | window of mail shown (`{since}`, `{sinceDays}`) |
| `folders` | array of string | `[]` | ≤ 10, each ≤ 200 chars | connector-defined folder ids passed as `{folder*}`; empty = the connector's default (its inbox) |
| `me` | array of string | `[]` | e-mail addresses, ≤ 10 | the user's addresses for the **CC'd** chip when the connector does not return `me` (§5.2) |
| `allowRemoteImages` | boolean | `false` | | §8.6; when false a **Load images** button shows per message |

#### 4.1.2 Verbs

The argv column applies to `source: "cli"`. With `source: "web"` each verb is a request block instead (§3.2.8); the
required / optional status and the payloads are the same.

| Verb | Required | Default argv (after the verb word) | Purpose |
|---|---|---|---|
| `list` | **yes** | `["--since","{since}", ["--folder","{folder*}"]]` | messages received since `{since}`, newest first, ≤ 500 |
| `get` | **yes** | `["{id}"]` | one message with headers, body and attachment list |
| `attachment` | no | `["{id}","{attId}","--dest","{dest}"]` | write one attachment to `{dest}` (lazy; only when the user saves or previews it) |
| `health` | no (recommended) | `[]` | Doctor row, Accounts **Test**, editor **Test** |

#### 4.1.3 Behaviour and UI

- **Section rows** (3 lines): sender + time (`M/D h:mm`) right-aligned; subject (accent + weight 600 when
  unread); a tags line (hidden in Compact density): `CC`, triage tag `✓ <label>`, 📎 when `hasAttachments`, `Noise` when
  classified noise and the Noise chip is on. Grouped by day: **Today**, **Yesterday**, **Earlier**.
- **Unread** = the connector's `unread` boolean only. Bold title + 3 px left `--unread` bar. The harness NEVER marks a
  message read and has no verb to do so; opening a message does not change it. Section count = unread messages that are
  not noise and not triaged.
- **Right-pane renderer: email viewer** (§7.3.1): header block (16 px subject; From; To; Cc; Folder · time; "Draft · not
  sent" when `draft`), the triage box and noise row **[Power]**, sanitised HTML body in a shadow root (or the text body
  in a `pre-wrap` block when no HTML), attachments row (save / preview; "+N embedded" for inline ones).
- **Item folder**: default template gives `<ws>\<typeId>-<subject slug>`; mail-specific clash rule: `-2`, `-3`, … when a
  different message already owns the folder (marker check, §7.6).
- **▶** starts a session bound to the message: the message is the first artifact, the header gets a **✉ <label>** button
  that reopens it; `item.json` holds headers + text body (≤ 500,000 chars) + attachment names (not contents).
- **＋** attaches the message as a reference chip (title = subject, link `item:<typeId>/<id>`).
- **Open externally** (header ↗): opens `url` when the message has one; otherwise the button is disabled with the tooltip
  "This connector gives no web address for its messages."
- **Refresh**: timer every `refreshMinutes` (default 5), running while the section is closed (`refreshWhileClosed`
  default true) so the count stays live. `{since}` always covers the whole window (the list is replaced, not merged), so
  deleted or moved mail disappears.
- **New mail** raises a Windows notification and an Attention Center row by default (`notify: "unread"`; §6.14, §7.7).
- **Work cache**: every opened message is kept on disk, encrypted, for instant reopen and offline reading (`cacheDays`
  30, `cacheMaxMB` 200; §6.8.2).

#### 4.1.4 Triage

The triage box (dashed border; solid green when the item has a label) shows the profile's triage labels (defaults
**Done**, **Not mine**, **No action needed**, **Ignore**, **Clear**). Rules in §7.5. Triaged rows are 55 % opacity and are
hidden unless the **Triaged** include chip is on.

#### 4.1.5 Built-in include chips (email)

Shown **[Power]** in this order, all OFF by default (an OFF chip HIDES its rows; ON shows them). These are "include
chips":

| Chip | Rows it governs |
|---|---|
| **Triaged** | items with a triage label other than Clear |
| **CC'd** | items where none of the user's addresses (`me` from `list`, else `email.me`) is in `to` but one is in `cc`; a connector may instead set `via: "cc"` on the item. With no addresses known the chip is not shown. |
| **Read** | items with `unread: false` |
| **Noise** | items classified noise (§4.1.6) |

Definition `filters[]` (auto or fixed chips over other fields) are shown after these.

#### 4.1.6 Noise rules (`noise`)

```json
"noise": { "rules": [ { "id": "auto", "label": "Automatic replies", "field": "subject",
                        "pattern": "^(automatic reply|out of office)", "caseSensitive": false } ] }
```

| Field | Type | Req | Constraints |
|---|---|---|---|
| `rules[].id` | string | yes | `^[a-z0-9-]{1,32}$`, unique |
| `rules[].label` | string | no | ≤ 40 chars; shown as the item's noise tag tooltip ("Noise: <label>") |
| `rules[].field` | enum | yes | `sender` (display name), `senderAddress`, `subject`, `to`, `cc`, `preview`, `any` |
| `rules[].pattern` | string | yes | Rust `regex` syntax (no look-around, no back-references), ≤ 500 chars, compiled with a 1 MB size limit; invalid → save error with the parser's message |
| `rules[].caseSensitive` | boolean | no | default false |

- An item is noise if any rule matches (to / cc: any address or name in the list). Evaluated in the backend after each
  read; cached per item id + rules hash.
- Per-item override in the ledger (§7.5): **Not noise**, **Mark as noise**, **Apply noise rules** (clears the override).
  Override beats rules.
- Settings ▸ Connectors ▸ <type> ▸ Noise rules edits the list (table with Add, Edit, Remove, and **Test against current
  mail**: shows how many of the current items each rule matches).
- A connector MAY also flag noise itself with `noise: ["<reason>"]` on the item; such items are noise unless overridden.

#### 4.1.7 Errors specific to email

`get` of an id no longer present → `not_found`; the viewer shows "This message is no longer available from <label>." with
**Read again** (the message's work-cache entry is deleted). Any other `get` error while a cached copy exists keeps the
cached copy on screen with "Cached <M/D h:mm>" (§6.8.2). An `attachment` that fails shows a toast "Could not save <name>: <message>".

### 4.2 Custom text messaging (`kind: "messages"`, `source: "cli"` or `"web"`)

Read-only by contract: there is no verb to send, react or mark read.

#### 4.2.1 Definition block `messages`

| Field | Type | Default | Constraints | Meaning |
|---|---|---|---|---|
| `lastN` | integer | 10 | 1-50 | messages read per conversation (`{last}`) |
| `batch` | boolean | `false` | | `true` = one `messages` call for all watched conversations (`{convsFile}`); `false` = one call per conversation. Programs (`cli`) only; a `web` type always reads per conversation (§3.2.8) |
| `concurrency` | integer | 4 | 1-6 | per-conversation mode: processes (web: requests) in parallel for this type |
| `perConversationSeconds` | integer | 20 | 5-120 | per-conversation budget (both modes: passed as `perConversationSeconds` in the convs file) |
| `maxWatched` | integer | 50 | 1-200 | watch-list cap (default decided 2026-12-08); the picker refuses more ("You can watch up to N conversations.") |
| `openUrlLabel` | string | `"Open in app"` | ≤ 24 chars | label of the transcript's open-externally button (uses the conversation's `url`) |
| `me` | object | absent | `{id, name}`, each ≤ 256 chars | the user's own identity when the connector (or a web `docMap`) does not return `me`; used for own-message detection (§4.2.5) |

#### 4.2.2 Verbs

The argv column applies to `source: "cli"`; with `source: "web"` each verb is a request block (§3.2.8).

| Verb | Required | Default argv | Purpose |
|---|---|---|---|
| `conversations` | **yes** | `[]` | the conversations the user can watch, with metadata (§5.5). Called by the picker and once per day / on picker **Refresh list** to refresh titles; NOT on every timer. |
| `messages` | **yes** | per conversation: `["{convId}","--last","{last}", ["--since","{since}"]]`; batch: `["--convs-file","{convsFile}","--last","{last}"]` | recent messages of watched conversations |
| `directory` | no | `[["--query","{query}"]]` | searchable directory for the picker when `conversations` is large; if absent the picker searches `conversations` locally |
| `photo` | no | `["{userId}","--dest","{dest}"]` | one avatar image |
| `health` | no (recommended) | `[]` | |

#### 4.2.3 Read cycle

1. The section's watch list (§7.4) is the set of conversation ids to read. Empty watch list → no read; the section shows
   "No conversations watched. ⚙ Choose conversations…" (and is hidden in Simple).
2. Batch mode: the backend writes `SH_TEMP_DIR\convs.json` = `{"conversations":[{"id","since"?}], "last": N,
   "perConversationSeconds": S}` and makes ONE call. Per-conversation mode: up to `concurrency` calls in parallel, each
   with budget `min(perConversationSeconds, remaining)`; all within the type's `budgetSeconds`.
3. **Overall deadline**: the read returns at `budgetSeconds`; conversations not finished are reported `timedOut: true`
   and **keep their previous messages**; the result is `partial: true`. (Per-conversation processes still running are
   killed.)
4. Merge: messages are merged by id into the held set per conversation, sorted by time, the newest `lastN` kept.
5. The held set of each conversation is written to the work cache (§6.8.2), so the transcript reopens at once and stays
   readable while the source is down or after a restart; new messages from others in watched conversations feed the
   new-item rules (`notify`, §6.14). A `web` type runs step 2 as one request per conversation (§3.2.8).

#### 4.2.4 Rows and picker

- Sub-groups in order: **★ Favorites**, **1-on-1**, **Group**, **Meeting**, **Channel** (from the conversation `type`;
  favourites appear only under Favorites). Empty groups hidden.
- One-line row: avatar (photo, else initials on a hashed `--avatar-1..12` colour; a group shows two stacked avatars; a
  channel a square tile), title, unread pill (count; tooltip "New since you last opened it here"), time of the newest
  message (tabular numerals) or **⚠ unreadable**.
- Filter pills **All · Unread · Chats · Channels** (Chats = one-on-one + group + meeting).
- **Picker** (⚙ in the section header, tooltip "Choose the conversations to watch"; also Settings ▸ Connectors ▸ <type> ▸
  **Choose conversations…**): modal with a search box, type filter, list with a tick (watch) and ★ (favourite) per row,
  **Refresh list** (re-runs `conversations` / `directory`, bypassing cache) and, when `photo` exists, **Refresh photos**
  (clears the avatar cache of this type). Footer "Watching N of max M. Read-only: Simple Harness never sends messages."
  Changes apply at **Done**; a newly watched conversation is read at once.

#### 4.2.5 Unread = seen watermark

- Per (type, conversation) the harness stores `seen = {t: <time of newest seen message>, id}` (§6.10).
- Unread count = messages with `time > seen.t` that are not the user's own (`mine: true`, or `from.id` equal to the
  `me.id` returned by `conversations`).
- The watermark advances to the newest message when the user opens the transcript in the right pane, or when the "n new"
  chip sends messages to the bound session.
- When a conversation is first watched, its watermark is set to its newest message at the first successful read (no
  flood of old messages as unread).

#### 4.2.6 Failures per conversation

A conversation whose read returns an error (not `timedOut`) **3 times in a row** shows **⚠ unreadable** with **Stop
watching** (removes it from the watch list, with a 10 s Undo toast). A success resets the count. Timeouts never count. A
`not_found` error counts as a failure.

#### 4.2.7 Session binding and the "n new" chip

- **▶** on a conversation starts a session in `<ws>\<typeId>-<slug>` bound to it: the transcript is the first artifact,
  the header gets a **💬 <label>** button that reopens the transcript, and `item.json` holds the conversation metadata and
  its held messages as plain text (sender, time, text; ≤ 200,000 chars).
- While a bound session exists, new messages in that conversation (newer than the session's `itemSentAt`, not the user's
  own) show an **"n new"** chip in that session's composer strip. Clicking it puts into the composer (not sent; the user
  presses Enter) the text:

  ```
  New messages in {title} since you last saw them:

  <sender> (<YYYY-MM-DD HH:MM>): <text>
  …
  ```

  ≤ 20 messages, ≤ 8,000 chars (oldest dropped first, with "(N earlier messages not shown)"). After sending, the session's
  `itemSentAt` and the conversation watermark advance.

#### 4.2.8 Right-pane renderer: transcript

Grouped bubbles (the user's own on the right with the accent tint), avatars, day dividers, a **Last read** divider at the
watermark, sanitised message HTML (same sanitiser as email, §8.6; images blocked unless loaded) or text. Toolbar:
**<openUrlLabel>** (when the conversation has `url`), **Refresh** (reads this conversation now, bypassing cache),
**Start a session on it** (= ▶). Read-only; shows the last `lastN` messages and "Showing the last N messages." When the
messages come from the work cache because the source is down, the toolbar shows the dim label "Cached <M/D h:mm>".

### 4.3 Custom list via web URL (`kind: "list"`, `source: "web"`)

- Required: `web.url`, `web.format`, `fields.id` and `fields.title` resolvable (json/csv/html-table) or the html-links
  defaults.
- Verbs: `list` implicit (the URL read). `get` optional: `verbs.get.url` (a URL template using `{id}` and
  `{field.<name>}`), same headers/auth, format `json` only; its object (or `rowsPath` element) is mapped with the same
  `fields` and merged over the row for the details renderer. `health` optional: `verbs.health.url` (any 2xx = ok; the
  body is not parsed), else **Test** performs a one-page read.
- Rows: one line: title; `columns` values after it in dim text separated by ` · `; status chip right; age right
  (from `time`). Unread bar when `unread` is mapped and true. Rows shown per the type's `rowsShown`, then **Show more**.
- Right pane: `openItemIn` (§2.3). `browser`: the embedded browser at the item URL with `lockPaneToItemUrl` and
  `hideSiteChromeCss` applied; **Page / Details** toggle on the toolbar switches to the details renderer (a key/value
  table of all mapped fields plus the raw row's other values, ≤ 60). `details`: the details renderer with **Open page**
  when a URL exists.
- Refresh default 15 min; `refreshWhileClosed` default false (the section reads when opened, then on its timer while
  open).
- **Generic web page (My items)**: the My items "web page" connector is a quick-add form of this kind: Add to
  My items ▸ URL produces a definition with `auth: "browser"`, `format: "html-table"` (if a table was detected) or
  `"html-links"`, `refreshMinutes: 0`, `visibleInSimple: true`, shown inside the **My items** section rather than as its
  own section (`"placement": "myItems"`, §7.1).

### 4.4 Custom list via CLI (`kind: "list"`, `source: "cli"`)

#### 4.4.1 Contract

- `cli.command` + `cli.args` (templated), `verbStyle: "none"` by default (the command itself lists), `output: "lenient"`,
  `cli.rowsPath`, `fields`, `columns`.
- Verbs: `list` implicit (argv = `command` + `args`); `get` optional (`verbs.get.args` template with `{id}`; strict
  output; merged over the row); `health` optional (`verbs.health.args`; exit 0 = ok, stdout optional; if it prints a JSON
  document it follows §5.8).
- Max rows 500 (`truncated: true` beyond). Cells displayed ≤ 300 chars. Paging only when the command returns
  `nextCursor` (§5.10).
- Same rows, renderers, refresh rules as §4.3. ▶ and ＋ name the command and the row's fields in the prompt / chip (no
  item URL needed).
- Reads never use the model.

#### 4.4.2 Built from a skill

The editor offers **From a skill…**: pick an installed skill (folder under the skills dir with `SKILL.md`); the harness
finds its package (a sub-folder holding `__main__.py`, preferring the one named after the skill with `-` → `_`), and the
Python (`<skill>\.venv\Scripts\python.exe` if present, else the configured Python). It reads `python -m <pkg> --help`
(30 s) and lists the verbs it finds (argparse `{a,b,c}` lists, or an indented `name  description` block under
`Commands:` / `Verbs:`), **list-like verbs first** (a verb whose name, split on `-`/`_`, contains one of `list ls show
get search find query enum enumerate report status inventory describe groups projects states members`); **All verbs**
shows the rest. Choosing a verb fills an **Arguments** box and produces the plain cli definition
`command = <python>`, `args = ["-m", <pkg>, <verb>, …arguments…, "--json"]` (`--json` appended once unless present),
`cwd = <skill folder>`, `cli.skill = "<skill name>"`. From then on it is an ordinary §4.4 connector.

#### 4.4.3 Any command

**Any command…**: Command (file picker or PATH name), Arguments (one per line in the editor, so no quoting is needed;
a line may use `{since}` etc.), Working folder. Then **Preview**.

#### 4.4.4 Preview, rows and columns

**Preview** runs the list call once (real budget, no cache, no model), shows: the resolved command line (display only,
secrets never present), exit code, duration, the rows-path dropdown (§3.3 auto-detect), a sample table of the first 5
rows (flattened: nested objects one level as `a.b`, arrays joined), and pickers: **Title column** (auto-guess: first of
`name title displayname display_name label summary hostname computer id key` present, else the first column with a
non-numeric value), **Id column** (auto-guess: `id`, `key`, `uuid`, `number`, else the title column), and **up to 3 more
columns** (auto-guess: the first 3 other columns with values ≤ 80 chars). Save freezes `rowsPath` and the mapping.

#### 4.4.5 Find it for me

See §7.15 (one read-only Copilot turn proposes verb / arguments / columns; the user previews before saving).

---------------------------------------------------------------------------------------------------------------------

## 5. Verbs and payload schemas

### 5.1 Verb matrix

| Verb | email | messages | list (web) | list (cli) | Output mode | Default budget | Cache |
|---|---|---|---|---|---|---|---|
| `list` | required | - | implicit | implicit | email strict / list lenient | type | type `cacheSeconds`; email: last result also in the work cache |
| `get` | required | - | optional | optional | strict | type | 120 s (memory); email: work cache on disk (§6.8.2) |
| `attachment` | optional | - | - | - | strict | type | none (file); bytes kept in the work cache once opened or saved |
| `conversations` | - | required | - | - | strict | type | 24 h (memory) + on picker open |
| `messages` | - | required | - | - | strict | type (overall) | none (memory); held messages in the work cache (§6.8.2) |
| `directory` | - | optional | - | - | strict | type | 10 min per query |
| `photo` | - | optional | - | - | strict | 20 s | avatar cache 7 d (`none` 7 d, failure 1 d) |
| `health` | optional | optional | optional | optional | strict | min(30, type) | none |

The email and messages columns hold for both sources. A `cli` connector prints the payloads below; for a `web` type the
harness builds the same payloads from each verb's HTTP response through its request block (§3.2.8), so the "Output
mode" column then means "the mapped payload must satisfy the schema".

Conventions for every payload below:

- Times are strings in RFC 3339 / ISO 8601 (`2026-12-06T14:05:00Z`, offsets allowed). A time without a zone is read as
  local time. The harness also accepts epoch numbers (seconds if < 10^11, else milliseconds).
- Ids are strings (numbers are accepted and stringified). Ids MUST be stable across reads.
- Unknown keys are ignored (forward compatibility). `extra` (object of scalar values, ≤ 40 keys) carries custom fields
  for `fields` mappings.
- Every result object MAY carry: `notices` (array of ≤ 5 strings, each ≤ 200 chars, shown as dim info lines under the
  section header), `partial` (boolean), `truncated` (boolean), `_log` (§3.1.9).
- Strings longer than the stated caps are cut by the harness (with `…`), not rejected.

### 5.2 `list` (email)

Request: argv per §4.1.2. Response:

```json
{
  "me": { "addresses": ["me@example.test"] },
  "items": [
    {
      "id": "m-1001",
      "subject": "Printer on floor 3 jams",
      "from": { "name": "Alex Doe", "address": "alex@example.test" },
      "to":   [ { "name": "Team", "address": "team@example.test" } ],
      "cc":   [],
      "received": "2026-12-06T09:12:00Z",
      "unread": true,
      "hasAttachments": false,
      "preview": "Hi, the printer near the kitchen…",
      "folder": "inbox",
      "draft": false,
      "via": "to",
      "url": "https://mail.example.test/m/1001",
      "noise": [],
      "extra": { "importance": "normal" }
    }
  ],
  "truncated": false, "partial": false, "notices": []
}
```

| Key | Type | Req | Cap / rule |
|---|---|---|---|
| `me.addresses` | array of string | no | ≤ 10; used for CC'd |
| `items[]` | array | yes | ≤ 500 used (newest first after sorting by `received`); more → `truncated` and notice "Showing the newest 500 messages." |
| `id` | string | yes | ≤ 256 |
| `subject` | string | yes | ≤ 500; empty → "(no subject)" |
| `from.name` / `from.address` | string | yes (one of them) | ≤ 200 each |
| `to[]`, `cc[]` | array of `{name, address}` | no | ≤ 100 entries each kept |
| `received` | time | yes | |
| `unread` | boolean | yes | |
| `hasAttachments` | boolean | no | default false |
| `preview` | string | no | ≤ 255 chars |
| `folder` | string | no | ≤ 200; shown in the viewer header |
| `draft` | boolean | no | "Draft · not sent" |
| `via` | enum | no | `to` \| `cc` \| `bcc` \| `other`; overrides the CC'd computation |
| `url` | string | no | http(s) |
| `noise` | array of string | no | connector-side noise reasons |
| `extra` | object | no | custom fields |

### 5.3 `get` (email)

Request: `get <id>` (default). Response:

```json
{
  "id": "m-1001", "subject": "Printer on floor 3 jams",
  "from": { "name": "Alex Doe", "address": "alex@example.test" },
  "to": [ { "name": "Team", "address": "team@example.test" } ], "cc": [], "bcc": [],
  "received": "2026-12-06T09:12:00Z", "unread": true, "folder": "inbox", "draft": false,
  "html": "<p>Hi, the printer…</p><img src=\"cid:img1\">",
  "text": "Hi, the printer…",
  "inline": [ { "cid": "img1", "contentType": "image/png", "dataBase64": "iVBORw0…" } ],
  "attachments": [ { "id": "a1", "name": "error.png", "size": 48211, "contentType": "image/png", "inline": false } ],
  "url": "https://mail.example.test/m/1001"
}
```

| Key | Type | Req | Cap / rule |
|---|---|---|---|
| `html` | string | one of html/text | ≤ 4,000,000 chars; over → dropped and `text` used, notice "This message is too large to show formatted." |
| `text` | string | one of html/text | ≤ 500,000 chars |
| `inline[]` | array | no | `cid:` references in `html` are replaced by `data:` URIs by the harness; total decoded ≤ 1.5 MB (beyond: remaining inline images show as a placeholder "Image not shown (too large)"); allowed types `image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/bmp` (SVG refused) |
| `attachments[]` | array | no | ≤ 200; `id` (string, required, ≤ 256), `name` (required; sanitised, §8.7), `size` (bytes), `contentType`, `inline` (bool; inline ones are counted as "+N embedded") |
| other keys | | | as in §5.2 |

### 5.4 `attachment` (email)

Request: `attachment <id> <attId> --dest <path>` where `<path>` is a harness-chosen file path inside `SH_TEMP_DIR`
(`…\tmp\<call-id>\att.bin`). The connector writes the bytes to exactly that path. Response:

```json
{ "path": "C:\\Users\\u\\.simple-harness\\connectors\\team-mail\\tmp\\c-81\\att.bin", "name": "error.png", "size": 48211, "contentType": "image/png" }
```

The harness verifies (§8.7): `path` equals the `{dest}` it passed (case-insensitive, after canonicalisation), the file
exists, is a regular file (not a link / junction), its size ≤ **50 MB** and equals `size` when given. It then moves it to
the destination the user chose (Downloads without overwriting, ` (1)` suffix; or **Save as…**) under a sanitised `name`,
or opens it in the preview pane (FVW rules). The temp folder is deleted afterwards.

`source: "web"`: the harness downloads the file itself through the `attachment` request (`binary` or `json-base64`,
§3.2.8) into the same temp path, then applies the same checks, save and preview rules.

### 5.5 `conversations` (messages)

```json
{
  "me": { "id": "u-1", "name": "Me Myself" },
  "conversations": [
    { "id": "c-42", "title": "Release crew", "type": "group",
      "members": [ { "id": "u-2", "name": "Alex Doe" }, { "id": "u-3", "name": "Sam Roe" } ],
      "lastActivity": "2026-12-06T10:00:00Z",
      "avatar": { "userId": "u-2" },
      "url": "https://chat.example.test/c/42",
      "extra": {} }
  ],
  "complete": true
}
```

| Key | Type | Req | Cap / rule |
|---|---|---|---|
| `me.id` / `me.name` | string | recommended | own-message detection |
| `conversations[]` | array | yes | ≤ 5,000 used |
| `id` | string | yes | ≤ 256 |
| `title` | string | yes | ≤ 200; empty → member names joined ", " |
| `type` | enum | yes | `one-on-one` \| `group` \| `meeting` \| `channel` (unknown → `group`) |
| `members[]` | array of `{id, name}` | no | ≤ 50 kept |
| `lastActivity` | time | no | picker sort |
| `avatar` | object | no | one of `{userId}` (fetched via `photo`), `{url}` (https, fetched by the harness with no credentials, ≤ 2 MB), `{dataUri}` (≤ 200 KB, image types of §5.3) |
| `url` | string | no | open-externally target |
| `complete` | boolean | no | false = the list is partial; the picker says "Showing some conversations. Search to find others." and uses `directory` if declared |

### 5.6 `messages` (messages)

Per-conversation response:

```json
{ "conversation": "c-42",
  "messages": [
    { "id": "msg-9", "time": "2026-12-06T10:00:00Z",
      "from": { "id": "u-2", "name": "Alex Doe" },
      "text": "Build is green.", "html": "<p>Build is <b>green</b>.</p>",
      "mine": false, "url": "https://chat.example.test/c/42/msg-9",
      "attachments": [ { "name": "log.txt", "url": "https://chat.example.test/f/77" } ] } ] }
```

Batch response (`--convs-file`):

```json
{ "convs": {
    "c-42": { "messages": [ … ], "error": "", "timedOut": false },
    "c-43": { "messages": [], "error": "timed out", "timedOut": true },
    "c-44": { "messages": [], "error": { "code": "not_found", "message": "Conversation not found." } } },
  "partial": true }
```

| Key | Type | Req | Cap / rule |
|---|---|---|---|
| `messages[]` | array | yes | any order; ≤ `lastN` kept (newest) |
| `id` | string | yes | ≤ 256, unique per conversation |
| `time` | time | yes | |
| `from.id`, `from.name` | string | name required | system messages use `name: "(system)"` |
| `text` | string | one of text/html | ≤ 4,000 chars |
| `html` | string | one of text/html | ≤ 200,000 chars; sanitised (§8.6) |
| `mine` | boolean | no | own message (else `from.id == me.id`) |
| `url` | string | no | http(s) |
| `attachments[]` | array of `{name, url?}` | no | shown as links; never downloaded automatically |
| batch `convs.<id>.error` | string or error object | no | non-empty = this conversation failed (counts toward §4.2.6 unless `timedOut`) |
| batch `convs.<id>.timedOut` | boolean | no | keeps previous messages; not a failure |

A batch response missing a requested conversation id treats it as `timedOut`.

### 5.7 `directory` and `photo` (messages)

`directory [--query <text>]` → `{ "entries": [ <conversation objects as §5.5> ], "complete": bool }`, ≤ 500 entries.
Used only by the picker; a query of < 2 characters is not sent (the picker filters locally).

`photo <userId> --dest <path>` → `{ "path": "<the dest path>", "contentType": "image/jpeg" }` or `{ "none": true }` (the
user has no photo: initials are used, cached 7 days). File ≤ 2 MB, types of §5.3; verified like §5.4. Stored in
`<home>\connectors\<typeId>\avatars\<sha256(userId)[0..16]>.<png|jpg|gif|webp|none|fail>`; `.fail` (any error) is retried
after 1 day. At most 8 photo calls per read cycle, 2 in parallel. A `web` type fetches the image through its `photo`
request (§3.2.8: 404 → `none`, signature check, 2 MB cap).

### 5.8 `health` (all kinds)

```json
{ "status": "ok", "message": "Connected as a.doe (read-only).", "version": "1.4.2", "protocol": 1,
  "account": "a.doe", "checks": [ { "name": "Token", "ok": true, "message": "valid for 41 more days" } ] }
```

| Key | Type | Req | Rule |
|---|---|---|---|
| `status` | enum | yes | `ok` \| `warning` \| `failing` |
| `message` | string | yes | ≤ 200 chars, shown in the Doctor row and the Test panel |
| `version` | string | no | connector version, shown dim |
| `protocol` | integer | no | contract version implemented; > 1 shows the warning "This connector expects a newer Simple Harness." |
| `account` | string | no | display only (no secrets), ≤ 100 chars |
| `checks[]` | array | no | ≤ 10 `{name, ok, message}` shown under Details ▸ |

`health` MUST be read-only and fast (≤ 30 s). An error envelope maps to `failing` with its message. No `health` verb:
Doctor row = result of the last read (`ok` / "No health check; last read failed: <message>" / "not read yet").

### 5.9 Partial results

- Any result MAY set `partial: true` = "this is what could be read within the budget". The UI shows the rows plus an
  amber line under the header: "Partial: some data could not be read in time." (messages: "Partial: N conversations
  timed out."). A partial result is a **success** for health / backoff purposes and replaces last-good data for the parts
  it contains; for messages, timed-out conversations keep their previous messages.
- Per-item `timedOut: true` (messages batch; also accepted on list rows, where it renders a dim ⏱ "not fully read").

### 5.10 Pagination cursors (cli)

A `list` result (list kind or email) MAY return `nextCursor` (string ≤ 2,048 chars). If the list verb's template uses
`{cursor}`, the harness calls again with it, sequentially, until no `nextCursor`, the same cursor twice, `maxRows`
reached, `web.pagination.maxPages`-equivalent `verbs.list.maxPages` (default 10, ≤ 50) reached, or the budget is nearly
used (the remaining budget < 25 % of the first page's duration × 2: stop with `partial: true`). Rows are concatenated in
order. Templates without `{cursor}` ignore `nextCursor`.

### 5.11 Error schema (all verbs, all sources)

The normalised error the backend returns to the UI (after mapping §3.1.5 / §3.1.7 / §3.2.1):

```json
{ "ok": false, "error": { "code": "timeout", "message": "timed out after 90 s (ended by Simple Harness)",
  "retryable": true, "retryAfterSeconds": 0, "details": { "exit": null, "stderrTail": "…" },
  "typeId": "tickets", "verb": "list", "at": "2026-12-06T14:05:00Z" } }
```

Backend-originated codes in addition to connector codes: `timeout` (budget), `not_installed` (program / folder / Python
package missing), `protocol` (unparseable output, missing required keys), `too_large`, `not_approved` (definition not
approved, §8.4), `disabled`, `secret_missing` (shown as "Sign-in needed"). Required-key violations name the key: "The
connector's output has no items[] array." / "Item 3 has no id."

### 5.12 Normalised result returned to the UI (backend → UI)

```json
{ "ok": true, "typeId": "tickets", "verb": "list", "at": "2026-12-06T14:05:00Z", "ms": 812,
  "joined": false, "cached": false, "partial": false, "truncated": false,
  "items": [ { "id": "T-77", "title": "Printer on floor 3 jams", "subtitle": "", "time": "2026-12-06T09:00:00Z",
               "unread": false, "url": "https://tickets.example.test/t/T-77", "status": "Open",
               "fields": { "owner": "Alex Doe", "priority": "2" }, "raw": { "…": "≤ 60 flattened keys" } } ],
  "notices": [] }
```

`raw` (flattened row, ≤ 60 keys, values ≤ 300 chars) is kept only for `list` kinds (details renderer, `item.json`); email
and messages items carry their canonical payload instead. `cached: true` means the memory cache answered (§6.8.1); a
result served from the work cache because the source failed carries `diskCachedAt: "<time>"` plus the error (§6.8.2).

---------------------------------------------------------------------------------------------------------------------

## 6. Runtime rules

### 6.1 Budgets (one source of truth)

- Every connector call has ONE budget: the verb's `budgetSeconds` if set, else the type's `budgetSeconds` (default
  **90**, range 10-600; `health` min(30, budget); `photo` 20 s; `auth: browser` reads clamped to 180 s).
- The **backend enforces it** (process tree / request / hidden WebView2 ended at the budget) and returns `timeout` with
  the message `timed out after N s (ended by Simple Harness)`. The **UI uses the same value** for its own guard plus a
  fixed **5 s transport grace** (budget + 5 s), so the backend's clear message always arrives first and both always agree.
  (An intentional change from the reference behaviour; Appendix B.)
- The connector learns its budget through `SH_BUDGET_S` / `SH_DEADLINE_MS` and SHOULD return a partial result 5 s early.
- A late success (the UI guard fired but the backend result arrives later) is still applied and clears the error.
- Queue wait (§6.7) does NOT count against the budget; the budget starts when the process is spawned / the first request
  is sent.

### 6.2 Single-flight and "still reading…"

- Key = `<typeId>␁<verb>␁<canonical JSON of the expanded call parameters without the refresh flag>`.
- While a call with that key runs, an identical request (timer, ⟳, F5, a second window of the same app instance, a link
  resolution) **joins** it and receives the same result with `joined: true`. A forced refresh joins too (it does not
  start a second process).
- UI: the header's refresh-age button shows `…` while reading; a click while reading shows **"still reading…"** in the
  tooltip and the button text for 2 s.
- If the leader fails internally (panic), joiners get "the read failed (internal error)".

### 6.3 Refresh timers

| Rule | Behaviour |
|---|---|
| Interval | `refreshMinutes` (definition) unless the user chose another interval in the header's right-click menu (**Off, 1 min, 5 min, 15 min, 30 min, 60 min**), stored per window (§6.10). |
| `0` / Off | **no timer at all** (no stray interval is created); the section reads when first opened in a run, on ⟳, on its ⚙ **Refresh**, and on F5. Header tooltip: "Reads when you open it, and on ⟳, ⚙ Refresh or F5. No timer." |
| First read | at startup for `refreshWhileClosed` types (staggered 2 s apart in left-pane order); others when the section is first opened. |
| While closed | timers of `refreshWhileClosed: false` types do not fire while the section is closed; on opening, an overdue section reads at once. A type that can notify (`notify` not `off` and the master switch **New work items** on, §7.7) always reads while closed. |
| Minimised | connector timers pause while the window is minimised; on restore every overdue section reads once (staggered 2 s). Exception: a type that can notify keeps its timer while minimised, so new items can be announced (§7.7). |
| Tooltip | "Next refresh <h:mm> (every X)" or the error text. |
| F5 / Refresh all | reads every section (open or closed, timer or not), **bypassing caches** (§6.8), staggered 250 ms. |

### 6.4 Failure, backoff, recovery

- A call that ends with an error (not `partial`) marks the source **down**: header tag **⊘ Unavailable** (codes
  `unavailable`, `timeout`, `rate_limited`, `internal`, `protocol`, `too_large`) or **⊘ Error** (`auth`, `bad_args`,
  `not_installed`, `not_approved`, `unsupported`, `secret_missing`; the more specific tags **⊘ Needs a secret**
  (`secret_missing`) and **⊘ Sign-in needed** (`auth`) of 02 §9 replace ⊘ Error for those codes), red-outlined, with **Retry**.
- An inline compact error card (§7.14) under the header carries the message and the fix buttons.
- **Automatic retry backoff**: 1 → 2 → 5 → 15 min (then every 15 min), each step `max(step, retryAfterSeconds)`. Codes
  with `retryable: false` do not retry automatically (only on Retry / ⟳ / F5 / a settings change). A success resets the
  ladder.
- The outage and the recovery are each announced once (screen-reader live region + a toast "<label> is unavailable:
  <message>" / "<label> is back"); repeated failures are silent.
- A result with zero items is NOT a failure.

### 6.5 Last-good data

The last successful items stay visible while the source is down, **dimmed** (opacity and 45 % greyscale), with the
header tag. Row actions remain usable (▶, ＋, open from the last-good snapshot; `get` may then fail on its own, and email
/ messages then show their work-cache copy). Last-good data is held in memory; email and messaging types also restore
it from the work cache after a restart (§6.8.2; header tooltip "Cached <M/D h:mm>"). A list type whose source is down
after a restart shows only the error.

### 6.6 Status bar

The status bar shows **"N sources down"** (warning colour) when ≥ 1 work type (or Git repos) is down; click opens Work
mode at the first down section. Rail icons of down sections get a tooltip suffix ": unavailable".

### 6.7 Concurrency limits

| Limit | Value |
|---|---|
| Connector processes running app-wide | 4 (`config.json connectorConcurrency`, 1-8); further calls queue FIFO (queue wait ≤ 30 s, then `timeout` "Waited too long for a free connector slot.") |
| Per type | 1 running `list`/`messages` read; `get`/`attachment`/`photo` may run beside it (max 2 more) |
| Messages per-conversation mode | `messages.concurrency` (≤ 6) within the app-wide limit |
| Hidden WebView2 reads | 2 app-wide |
| Web requests per type | sequential, `minIntervalMs` apart (web messaging `messages` reads: up to `messages.concurrency` per-conversation requests in flight, started `minIntervalMs` apart, §3.2.8) |

### 6.8 Caching

#### 6.8.1 Memory cache

- Per type and key (§6.2), in memory, TTL `cacheSeconds` (verb override; `get` default 120 s; `directory` 10 min;
  `conversations` 24 h; `health` none).
- Timer reads and section opens use the cache; **⟳, ⚙ Refresh, F5, Retry and any settings change bypass it** (and replace
  it). Editing a definition clears all caches of that type.
- Memory caches are dropped when the type is removed or disabled. The avatar cache (§5.7) and the work cache (§6.8.2)
  are the only connector caches on disk.

#### 6.8.2 Work cache on disk (email and messaging)

Email and messaging types keep what they read on disk so that items reopen at once and stay readable while the provider
is unavailable or after a restart. The same mechanism serves email message bodies and conversation messages. List kinds
have no disk cache (`cacheDays` 0).

- **What is stored.** Email: every successful `get` result as received (headers, the `html` and / or `text` body before
  sanitising, since the sanitiser of §8.6 runs at every display; `inline` images; attachment metadata) and the last
  successful `list` result (rows only). Attachment bytes are stored only after the user opened or saved that attachment
  (so the second open works offline). Messaging: per watched conversation, the held messages (§4.2.3: ≤ `lastN`, text /
  html as received, sender, time, attachment names and URLs) and its conversation metadata. Avatars stay in the avatar
  cache (§5.7). Secrets, request headers and URLs with query strings are never stored.
- **Where.** `<home>\cache\work\<typeId>\`: one file per entry named `<h>.json.enc`, `h` = the first 32 hex characters of
  SHA-256 of `<typeId>/<itemId>` (messaging: `<typeId>/conv/<convId>`; the list snapshot: `list.json.enc`); attachment
  bytes `<h>-<first 16 hex of SHA-256 of attId>.bin.enc`; an `index.json` with hashed names, sizes, `fetchedAt` and
  `openedAt` only (no ids, titles or content).
- **Encryption at rest.** Each file is a Windows **DPAPI** blob (`CryptProtectData`, CurrentUser scope,
  `CRYPTPROTECT_UI_FORBIDDEN`, entropy = the UTF-8 bytes of "SimpleHarness work cache v1") of the UTF-8 JSON
  `{"v":1,"typeId","itemId","kind","fetchedAt","payload"}` (or of the raw attachment bytes). Only the same Windows user
  on the same machine can read it. A file that fails to decrypt or parse (another user or machine, a restored backup,
  corruption) is deleted silently and treated as a miss.
- **Limits.** `cacheDays` (default 30, 0-365): entries neither fetched nor opened for that many days are deleted;
  0 = no disk cache for the type (existing files are deleted at once). `cacheMaxMB` (default 200, 10-2,000): when the
  type's folder grows above it, the least recently opened entries (then the oldest fetched) are deleted until it is under
  90 % of the cap; a single entry larger than the cap is not stored. Eviction runs at start, after each write and hourly.
- **Reading.** Opening an email or a conversation that has an entry shows it **at once**; the normal read (`get`, or the
  conversation's messages) runs in the background under the memory-cache and single-flight rules and updates the view
  in place when it returns (scroll position kept, no flicker when nothing changed). If that read fails with any code
  other than `not_found`, the cached copy stays, with the dim label **"Cached <M/D h:mm>"** (tooltip: the error title)
  in the viewer header. `not_found` deletes the entry and shows the not-available message (§4.1.7). After a restart an
  email or messaging section shows its cached list / conversations as last-good data (§6.5) until the first read
  succeeds. Item links (§7.9) try the work cache after the in-memory result and before `get`.
- **Writing.** After every successful `get` / conversation read and on attachment open or save; atomic (temp + rename),
  off the UI thread; `openedAt` is updated when the user opens the entry.
- **Clearing.** **Clear cache** per type (Settings ▸ Connectors, the type's ⋯ menu; app confirm modal "Clear the cached
  items of <label>? They are read again from the source when you open them." **Clear** / **Cancel**); **Clear work
  caches** for every type (Settings ▸ Advanced, showing the total size); removing a type deletes its folder when the
  Undo window ends (§6.11); disabling keeps it (the age cap still applies); saving a change to an execution field (§8.4)
  clears it, since the source may now be a different mailbox.
- **Backups.** `cache\work\` is excluded from File ▸ Backup state… unless the user ticks **Include work caches**; the
  files stay DPAPI-encrypted, so a backup restored for another user or on another machine cannot read them (they are
  then deleted as misses).
- Cached content is never logged, never sent to the model (only `item.json` on ▶ is, §7.6) and never written anywhere
  else.

### 6.9 Logging and redaction

- `<home>\logs\providers-YYYYMMDD.jsonl` (UTC date), one line per call:

  ```json
  {"t":"2026-12-06T14:05:00.123Z","typeId":"tickets","verb":"list","src":"web","ms":812,"outcome":"ok",
   "rows":37,"pages":1,"bytes":20411,"http":[200],"joined":false,"cached":false}
  ```

  Fields: `t`, `typeId`, `verb`, `src` (`cli`|`web`|`browser`), `ms`, `outcome` (`ok` \| `partial` \| `error` \| `timeout`),
  `code?`, `error?` (redacted), `exit?`, `rows?`, `pages?`, `bytes?`, `http?` (status codes), `stderrTail?` (errors
  only, redacted, ≤ 400), per-conversation `convs?: [{id, ms, error?, timedOut?}]` (messages; ids only), `queueMs?`.
- NEVER logged: item content (subjects, bodies, titles, names, message text), expanded argument values, URL query strings,
  header values, request bodies, secrets. Commands are logged as the **definition's template** (`argvTemplate`) and URLs
  as **origin + path template** only.
- `redact()` (applied to every logged or displayed error string, stderr tail and `_log` string): URL query strings →
  `?…` (also after a bare path); `(sig|signature|code|token|access_token|refresh_token|apikey|api_key|key|password|pwd|
  secret|client_secret)=<v>` → `=***`; `(bearer|basic) <8+ chars>` → `*** `; GitHub-style tokens `gh[pousr]_…`, JWTs
  `eyJ….….` → `***`; the exact value of every secret of the type (and its base64 and URL-encoded forms) → `***`; result cut
  to 400 chars with `…`.
- `_log` notes → `<home>\logs\providers-notes.jsonl` (§3.1.9).
- Retention: files older than **14 days** (by the date in the file name) are deleted at start and daily.

### 6.10 Persistence of connector state

| Data | Where | Shape |
|---|---|---|
| Definitions | `global.json` `workTypes[]` | §2 |
| Watch lists, favourites | `global.json` `workWatch` | `{typeId: {convId: {fav: bool, title, type, at}}}` |
| Seen watermarks | `global.json` `workSeen` | `{typeId: {convId: {t, id}}}` |
| Consecutive failures | `global.json` `workFails` | `{typeId: {convId: n}}` |
| Default filters | `global.json` `filterDefaults` | `{typeId: {field: [values]}}` |
| Section intervals, open section | `<ws>\.simple-harness\workspace.json` `intervals`, `collapsed` | `{typeId: minutes}` |
| Bound item of a session | `global.json` `meta[sid].item` | `{typeId, itemId, title, url, kind, folder, itemSentAt}` |
| Triage + noise overrides | `<home>\triage-ledger.json` | §7.5 |
| Connector state / temp | `<home>\connectors\<typeId>\state\`, `tmp\`, `avatars\` | §3.1.3 |
| Work cache (email, messaging) | `<home>\cache\work\<typeId>\` (DPAPI-encrypted files + `index.json`) | §6.8.2 |
| Notification switches | `global.json` `notify.workItems` (default `true`), `notify.workFlash` (default `false`) | §7.7 |
| Known item sets, unseen new items, toast quiet windows | kept in memory, never on disk (rebuilt by a baseline read after start) | §6.14, §7.7 |
| Secrets | Credential Manager `SimpleHarness:<typeId>:<name>` | §8.2 |

All JSON writes are atomic (temp + rename) and never overwrite a file that failed to parse (it is renamed
`*.broken-<ms>.json` and a toast says so).

### 6.11 Removing or disabling a type

- **Disable**: section hidden, timers stopped, memory caches dropped, no notifications; state and work cache kept (the
  work cache's age cap still applies).
- **Remove** (with a 10 s Undo toast): section, caches, watch lists, watermarks, failures, filters, intervals, the
  `<home>\connectors\<typeId>\` folder and the work cache `<home>\cache\work\<typeId>\` are removed when the Undo window expires; secrets are deleted from Credential
  Manager at the same moment; triage-ledger entries are kept 30 days (so a re-added type with the same id gets them back),
  then pruned. Item folders in project folders and sessions are never deleted.

### 6.12 Temp files

Each call gets `SH_TEMP_DIR` = `<home>\connectors\<typeId>\tmp\<call-id>` (`call-id` = `c-<ms>-<4 hex>`), deleted when the
call ends (success, error or kill). At start, every `tmp\*` older than 15 minutes is deleted (orphans of a crash).

### 6.13 Python packages

A `not_installed` error with `details.pythonPackage` shows "Missing Python package `<pkg>` for <label> (Python: <path>)"
with **Copy install command** (`"<python>" -m pip install <pkg>`) and **Open a terminal** (a PowerShell terminal tab in
the connector's working folder with that command typed but NOT run). The harness never installs packages by itself.

### 6.14 New items (source of notifications)

- **Known set.** Per type the backend keeps, in memory, the keys of the last successful read: item ids (email, list) or
  message ids per watched conversation (messages). A partial read updates only the parts it read (timed-out
  conversations keep theirs). Capped at 5,000 keys per type (oldest dropped).
- **Baseline.** These reads only fill the known set and never produce new items: the first successful read after
  start-up; the first read after the type is added, enabled, approved, or its definition saved; for messages, the first
  read of a newly watched conversation.
- **New items of a read** = keys not in the known set that pass every rule:
  1. `notify` is `unread`: the item is unread (email and list: `unread: true`; messages: not the user's own message
     (§4.2.5) and newer than the conversation's seen watermark); `all`: any new item (messages: still never the user's
     own); `off`: no detection at all.
  2. Not triaged (a label other than Clear) and, for email, not noise (rule or override, §4.1.6).
  3. `notifyFilter`, when set, matches: `field` is a mapped field or canonical name (email adds `senderAddress`,
     `subject`; messages: `sender`, `conversation`, `convType`, `text`); `pattern` = Rust `regex` (≤ 500 chars, compiled
     at save like noise rules); `values` = exact values; case-insensitive unless `caseSensitive`.
  4. Messages: the conversation is watched (only watched conversations are read).
- The known set is then replaced by this read's keys. A read with at least one new item emits
  `work-new {typeId, count, items: [{id, title, subtitle, convId?}] (newest first, ≤ 5)}` to the UI (03 §3.4), which
  applies §7.7. Detection never reads bodies or message text beyond what `list` / `messages` already returned, and
  never calls a verb by itself.

---------------------------------------------------------------------------------------------------------------------

## 7. UI integration

### 7.1 Work mode sections

- Work mode lists, top to bottom (02 §2.7.5): **Git repos** (`repos`, built-in); **My items** (`other`, built-in),
  which also hosts types with `"placement": "myItems"` as its connectors; then every **enabled** work type whose
  `placement` is `section` (default), in `workTypes[]` order (one sub-list each, §4.3 generic web page / §4.4 lists added
  from the Add to My items dialog).
- **Accordion**: opening one section closes the open one; all may be closed. The open section is remembered per window.
- Section header (`.sh` styling, 02 §2.7.6): 12 px chevron, the type's `icon`, `label`, count, then right-aligned refresh-age
  button `⟳ 8s` (`…` while reading). Count = unread count for email / messages (when `unread` is mapped for lists), else
  the visible row count. A ⚙ button opens the section menu: **Refresh**, **Rows shown ▸** (5, 10, 15, 20, 30, 50),
  **Choose conversations…** (messages), **Connector settings…** (opens Settings ▸ Connectors at this type), **Open the
  source** (web: the URL's origin in the pane; cli: the working folder in the folder manager), **Hide** (disables; Undo
  toast).
- Right-click on the header: interval menu (§6.3).
- Filter chips (§2.7, §4.1.5) on a line under the header, only while the section is open.
- Empty states (dim italic): "Nothing here." (list), "No mail in the last N days." (email), "No conversations watched.
  ⚙ Choose conversations…" (messages), "Not read yet." (before the first read). With no work types at all, Work mode shows (02 §2.7.5) "No work types yet. Add one in Settings ▸ Connectors or import a profile." with **Add work type…** and **Import profile…**.
- The shared Work search box ("Filter work items…") filters the open section's rows locally over `title`, `subtitle`,
  `sender`, `status` and `columns` (case-insensitive substring); it never triggers a read (unless `serverQuery`).
- The **rail** (collapsed left pane) shows one icon per visible section (type `icon`), with unread badges.
- The left-pane mode tooltip becomes "Work: Git repos, My items and your work types".

### 7.2 Row actions (all kinds)

| Action | Behaviour |
|---|---|
| Click / Enter | shows the item in the right pane's **Artifacts** tab (origin line "Opened from Work ▸ <label>"), selecting the tab and opening a collapsed pane. Messages: opens the transcript and advances the watermark. |
| **▶** (hover; also row menu **Start a session on it**) | starts a NEW session on the item (§7.6). |
| **＋** (hover; row menu **Add to the active session**) | attaches the item to the active session as a chip (title, `item:` link, `url`, kind, type label, the item snapshot path if one exists). "Already attached" if duplicate; refused with the toast "Open a session first" / "This session is read-only". |
| Drag into the composer | chip (Shift-drag = a text reference `[<title>](item:<typeId>/<itemId>)`). |
| Row menu (right-click) | Open · Start a session on it · Add to the active session · Copy link (the `item:` link as Markdown) · Copy id · Open externally (when `url`) · Triage ▸ (when enabled) · Pin under My items (copies the item as a pinned single item) |

### 7.3 Right-pane renderers

The Artifacts tab item header shows the kind icon, title, **↓ Download ▾**, **📌 Pin under My items**, **↶ Attach to the
active session**, **↗ Open externally** (disabled without `url`). Download formats: email → `.eml` is NOT produced (no
MIME source in the contract); instead **Save as text** (`.txt`: headers + text body) and each attachment; messages →
**Save transcript** (`.txt`); list → `.json` (the normalised item). Any page shown in the embedded browser → `.pdf`
(printed by the pane's WebView2).

#### 7.3.1 Email viewer (kind `email`)

```
┌ Printer on floor 3 jams (16 px) ───────────────────────────────── [↓▾][📌][↶][↗] ┐
│ From   Alex Doe <alex@example.test>                                              │
│ To     Team <team@example.test>                                                  │
│ Folder inbox · 12/06 09:12                     📎 error.png  +1 embedded         │
│ ┌ Triage (dashed; solid green when labelled) [Power] ───────────────────────────┐│
│ │ [Done] [Not mine] [No action needed] [Ignore] [Clear]                          ││
│ │ Noise: [Not noise] [Mark as noise] [Apply noise rules]                         ││
│ └────────────────────────────────────────────────────────────────────────────────┘│
│ ⓘ Remote images are blocked.  [Load images]                                     │
│ body: sanitised HTML in a shadow root on a white page (or text, pre-wrap)        │
└──────────────────────────────────────────────────────────────────────────────────┘
```

`get` is called on open (cached 120 s in memory). With a work-cache entry (§6.8.2) the cached message is shown at once
and `get` refreshes it in the background; when `get` fails the header shows "Cached <M/D h:mm>". Without an entry,
while loading: the list row's subject/sender/preview are shown with a dim
"Loading…" line. Links in the body open through the link offer (http, https, mailto only; others toast "Not opened
(unsupported link): <first 80 chars>"). Attachments: click = preview (FVW rules) after a lazy `attachment` call; row menu
**Save** / **Save as…**.

#### 7.3.2 Transcript (kind `messages`): §4.2.8.

#### 7.3.3 Details (kind `list`)

A header (title, status chip, time), the `subtitle`, the `body` (Markdown-escaped plain text, pre-wrap, ≤ 500,000 chars),
then a key/value table of mapped fields followed by the other raw values (≤ 60 rows; values ≤ 300 chars, wrap; URLs
linkified through the link rules). When `get` is declared it is called on open and its values are merged.

#### 7.3.4 Browser (kind `list`, `openItemIn` browser)

The embedded browser (BRW-01) at the item URL; `lockPaneToItemUrl` / `hideSiteChromeCss` / **Site navigation** per §2.9;
**Page / Details** toggle on the toolbar.

### 7.4 Watch picker (messages)

```
┌ Choose conversations: Team chat ──────────────────────────────────────────── × ┐
│ [Search conversations…                    ] [All ▾ types]  [Refresh list]      │
│ ☑ ★ Release crew          Group        10:00                                    │
│ ☑ ☆ Alex Doe              1-on-1       Yesterday                                │
│ ☐ ☆ Weekly sync           Meeting      Mon                                      │
│ ☐ ☆ #builds               Channel      12/01                                    │
│ …                                                                              │
│ Watching 2 of max 50. Read-only: Simple Harness never sends messages.          │
│                                        [Refresh photos]   [Cancel]  [Done]     │
└────────────────────────────────────────────────────────────────────────────────┘
```

Keyboard: arrows move, Space ticks, F toggles favourite, Enter = Done, Esc = Cancel. `directory` (if declared) is used
when the search text has ≥ 2 characters and `conversations` returned `complete: false`.

### 7.5 Triage (any kind with `triage.enabled`)

- Labels: from the profile `triageLabels` (`{"done":"Done","not-mine":"Not mine","no-action":"No action needed",
  "ignore":"Ignore","clear":"Clear"}`; labels 1-60 chars); a definition may override with `triage.labels` (same keys).
  Optional `triage.askRef: ["done"]`: those labels open the app modal **"Reference (optional)"** with a one-line input
  (Enter = OK, Esc = Cancel = nothing changes).
- Where: the email viewer's triage box **[Power]**; for lists, the details renderer's header gets the same button row
  **[Power]**; every kind's row menu **Triage ▸** (Power).
- Effect: row at 55 % opacity with tag `✓ <label>` (and `· <ref>`); email rows hidden unless **Triaged** is on; list rows
  hidden only when the type defines a `triaged` filter. **Clear** removes the label.
- Ledger `<home>\triage-ledger.json`:

  ```json
  { "version": 1,
    "items": { "tickets/T-77": { "label": "done", "ref": "", "at": "2026-12-06T14:10:00Z" } },
    "noise": { "team-mail/m-1001": true } }
  ```

  Keys are `<typeId>/<itemId>`. Entries for items not seen in any read for 90 days are pruned at start. Triage is never
  sent to the connector.

### 7.6 Starting a session on an item (▶)

1. Resolve the **item folder**: expand `itemFolder` (§2.10) under `<ws>`. If a folder with the marker file
   `.simple-harness-item` naming this `<typeId>/<itemId>` exists anywhere directly under `<ws>` (or 2 levels for
   two-segment templates), reuse it. Else if the target name exists and belongs to a different item (marker mismatch, or
   no marker and not empty), append `-2`, `-3`, … Else create it and write the marker
   (`{"typeId","itemId","title","createdAt"}`, hidden attribute).
2. If `writeItemSnapshot`, write `<folder>\item.json`: `{typeId, typeLabel, kind, itemId, title, url, fields, raw?,
   body/text (email: text body ≤ 500,000; messages: transcript text ≤ 200,000), attachments (names only), readAt}`.
   Overwritten at each ▶ (not on ＋).
3. Open the new-session draft (NEW-08 flow) with: folder = the item folder, instruction category =
   `instructionCategory`, the startup prompt (type `startupPrompt` layered with Settings ▸ Instructions for that
   category) with tokens resolved, standing instructions likewise; the item is the first artifact; session name = item
   title (≤ 80 chars). `autoSend` sends at once.
4. Bind: `meta[sid].item = {typeId, itemId, title, url, kind, folder, itemSentAt: now}`. The conversation header gets a
   button with the type icon + label that reopens the item in the right pane.
5. Sessions-mode **type chips** gain one chip per work type that has sessions (label = type label), plus the existing
   Repo / General chips.

### 7.7 Unread, new items and notifications

- Section count badges (header and rail): email = unread ∧ ¬noise ∧ ¬triaged; messages = sum of unread counts over
  watched conversations; list = rows with `unread: true` (no badge when `unread` is not mapped).
- Unread rows: bold title + 3 px `--unread` left bar.
- **Windows notifications for new items** (§6.14). A toast is shown when all hold: the type's `notify` is not `off`
  (defaults: email and messages `unread`, list `off`; per-type override in the Connectors editor, §7.16 step 5); the
  master switch **Settings ▸ General ▸ Notifications ▸ New work items** is on (default on); Simple Harness is not the
  window in front (the same rule as the question / finished-turn notifications, 02 §6.28).
  - **One toast per type per read.** One new item: first line = the item title (email: subject; messages:
    "<sender> in <conversation>"; list: title), second line = email: the sender; messages: "New message"; list: the
    `subtitle`, else the type label. Several: first line "N new items in <type label>", second line "Latest: <title of
    the newest>". Header: the app name with the type's icon.
  - **Content limits**: never body text, previews, message text, attachment names or other field values; only the
    title / subject, sender and the type label.
  - **Open** button (and a click on the toast): brings Simple Harness to the front, switches the left pane to Work mode,
    opens that type's section and shows the item in the right pane (several items: the newest), exactly as clicking its
    row (§7.2; a transcript advances the watermark). Toast tag `work:<typeId>`, so a newer toast of the same type
    replaces the older one in the Windows notification centre.
  - **Rate limit**: at most one toast per type per **5 minutes**. New items that arrive inside that quiet window are
    coalesced: when it ends, one toast "N new items in <type label>" covers those still unseen, if Simple Harness is
    still not in front; none when they were all seen meanwhile.
  - **Focus Assist / Do Not Disturb**: toasts use the normal Windows toast priority (never alarm or urgent), so Windows
    suppresses or queues them under Focus Assist / Do Not Disturb as it does for any app; the harness never bypasses it.
  - **Taskbar flash**: only when **Flash the taskbar for new work items** is on (Settings ▸ General ▸ Notifications,
    default off).
- **Attention Center ▸ New work items.** A filter pill **Work** (with its count; shown while it has rows) and a section
  **NEW WORK ITEMS** with one row per type that has unseen new items: chip `● New` (accent), title = type label (with its
  icon), detail "N new items" (one item: its title), age = the newest arrival, action **Open** (same as the toast's
  Open). These rows count in the header's "N items" and under **All**; they never appear in the left pane's **Needs
  attention** list and Ctrl+J does not jump to them (sessions only). They follow the type's `notify` (a type with
  `notify: "off"` has no row) and do not depend on the OS-toast master switch.
- **Unseen** = new items since the user last opened that type's section. Opening the section, or **Open** on the row or
  the toast, clears it for the type; opening, triaging or marking one item as noise removes that item. Kept in memory, never on disk (a
  restart starts empty, with a baseline read).
- Messaging: only watched conversations produce new items; the bound session's **"n new"** chip (§4.2.7) is unchanged
  and independent of `notify`.
- The window title does not change for work items. The "N sources down" status-bar item (§6.6) stays the global
  connector health indicator.

### 7.8 Instruction categories and tokens

- Categories: **Blank session** (`blank`), **Git repo** (`repo`), **My items** (`other`), plus **one category per work
  type** (id = type id, label = type label), in left-pane order. Settings ▸ Instructions shows one tab per category.
- A work type's built-in defaults for its tab are its `startupPrompt` (default "Look at {kind} {item}: {title} and tell
  me what it needs from me.") and `standingInstructions`. **Restore this tab** returns to these definition values.
- `instructionCategory` may point a type at another category (for example several list types sharing one tab).
- Tokens (unknown or empty tokens resolve to nothing and are listed under the preview as "Not available here: …"):

| Token | Value |
|---|---|
| `{item}` | the item id |
| `{title}` | the item title |
| `{url}` | the item URL (mapped or `itemUrl`) |
| `{kind}` | `email` → "email", `messages` → "conversation", `list` → "item" |
| `{type}` | the work type's label |
| `{folder}` | the item folder |
| `{workspace}` | the project folder |
| `{date}` / `{time}` | YYYY-MM-DD / HH:MM at session start |
| `{login}` | the Copilot CLI login |
| `{field.<name>}` | any mapped field (`{field.sender}`, `{field.status}`, `{field.owner}`); email also exposes `{field.subject}`, `{field.senderAddress}`, `{field.received}`; messages `{field.convType}`, `{field.members}` |
| `{link}` | the Markdown item link `[<title>](item:<typeId>/<itemId>)` |

- Token buttons in the editor are generated from the category's type (its mapped fields).
- The engine rule (harness-engine.instructions.md) contains: "Cite work items as `[<title>](item:<type>/<id>)` so
  Simple Harness can open them." and, when the session has a bound item with a snapshot: "The work item is described in
  item.json in this folder."

### 7.9 Item links (`item:<typeId>/<itemId>`)

- Syntax: `item:` + type id + `/` + the item id percent-encoded (RFC 3986 unreserved characters kept; `/` in ids encoded
  as `%2F`). Recognised in conversation Markdown links, question and permission cards, chips and pasted text.
- Click resolution, in order: (1) the item in the type's current in-memory result; (2) for email and messages, the work
  cache (§6.8.2; shown at once, refreshed by step 3 in the background); (3) the `get` verb (email: always
  `get`); (4) the last-good snapshot; (5) for messages, the conversation in the watch list. Then open in the right pane
  with the kind's renderer. Failure: the pane shows "This item is no longer available from <label>." with **Read again**.
  Unknown type id: "This link points to a work type that is not set up here (<typeId>)." with **Connector settings**.
- Link menu: **Open in artifact pane**, **Open outside Simple Harness** (only when the item has a URL), **Copy link**,
  **Copy id**.
- Each `item:` link in a turn becomes one of that turn's artifact chips (kind icon = the type icon).

### 7.10 Simple / Power

| Element | Simple | Power |
|---|---|---|
| Work-type section | shown when `visibleInSimple` and (it has items, is reading, or is down); messages only with ≥ 1 watched conversation | always (enabled types) |
| Email include chips (Triaged, CC'd, Read, Noise) | hidden; the default filter state applies (built-in default: all OFF, so triaged, CC-only, read and noise mail are not shown) | shown |
| Definition filter chips | shown | shown |
| Triage box / Triage ▸ menu, noise row | hidden | shown |
| ⚙ section menu | Refresh, Rows shown, Choose conversations… | all items |
| Notify me, Keep for offline reading (Show step), Clear cache (⋯ menu) | shown | shown |
| Settings ▸ Connectors editor | list + Add / Edit / Test / Remove; the **Advanced** disclosure (env, verbs, request blocks' raw JSON, pagination, budgets, cache sizes, notify filter, CSS) hidden | everything |

### 7.11 Settings ▸ Connectors (editor)

```
┌ Connectors ───────────────────────────────────────────────────────────────────────────────┐
│ Work types                                                         [＋ Add work type…]     │
│ ┌──┬────────────────┬──────────────┬────────┬─────────┬──────────────────────────────────┐│
│ │⠿ │ Team mail      │ Custom email │ CLI    │ ✓ ok    │ [Edit] [Test] [Duplicate] [⋯]    ││
│ │⠿ │ Web mail       │ Custom email │ Web    │ ✓ ok    │ [Edit] [Test] [Duplicate] [⋯]    ││
│ │⠿ │ Team chat      │ Messaging    │ CLI    │ ! warn  │ [Edit] [Test] [Duplicate] [⋯]    ││
│ │⠿ │ Team tickets   │ List (web)   │ Web    │ ⊘ down  │ [Edit] [Test] [Duplicate] [⋯]    ││
│ │⠿ │ Build queue    │ List (CLI)   │ CLI    │ Needs review │ [Review…]                   ││
│ └──┴────────────────┴──────────────┴────────┴─────────┴──────────────────────────────────┘│
│ ⋯ = Enable/Disable · Export… · Clear cache · Remove…                                      │
│ Git repo roots      [C:\work                         ] [Add folder]                       │
│ My items rows shown [10 ▾]                                                                │
│ Default filters     (per section, §7.12)                    [Reset to built-in defaults]  │
│ Import from a profile…   Export all to a profile…                                         │
└───────────────────────────────────────────────────────────────────────────────────────────┘
```

- The sketch shows content; the exact layout is 02 §3.28 (where Duplicate sits in the ⋯ menu).
- Rows drag (⠿) to reorder (= left-pane order). Status column = last health / read outcome.
- **Edit** opens the same form as Add (§7.16) on the existing definition (id read-only). Saving a change to any
  execution field (§8.4) shows the review summary first and re-approves on **Save**.
- **Test** runs `health` (or a one-page read) and a `list` preview: a panel with the outcome, duration, health message
  and checks, and a preview table of the first 10 normalised rows (title, columns, status, time, unread) plus notices.
  Never writes data, never uses the model.
- **Duplicate** copies the definition with id `<id>-2` (or next free), label "<label> (copy)", disabled until saved;
  secrets are NOT copied (the user is asked to paste them).
- **Remove…** opens the app's modal: "Remove <label>? Its section, watch list, saved filters and cached items go away. Its secrets are
  deleted from Windows Credential Manager. Item folders and sessions stay." **Remove** / **Cancel**; then the 10 s
  **Undo** toast "Removed <label>." (UND list gains this entry).
- **Clear cache** (⋯, email and messaging types; disabled when the type's work cache is empty, tooltip shows its size):
  the confirm modal of §6.8.2, then the toast "Cleared the cache of <label>.".
- Each type's editor shows **Notify me** and **Keep for offline reading** (the Show step fields of §7.16) so the
  defaults can be overridden per type; the master switches live in Settings ▸ General ▸ Notifications (§7.7).
- **Export…** writes a profile JSON containing only that type (no secrets, no trust).
- Settings search finds each type by label and "connector", "work type", "email", "messages", "list".

### 7.12 Default filters

Settings ▸ Connectors ▸ **Default filters**: per section a row with its chips (toggle buttons) = the chips ON when the
app starts; built-in defaults come from each definition's `filters[].default` (email include chips: all off; messages:
**All**). **Reset to built-in defaults** restores all. Chips clicked in the pane last for this run only. Stored in
`global.json filterDefaults` and exported in profiles (`defaultFilters`).

### 7.13 Profiles: import and export

- Export (File ▸ Export profile…, or per type): `workTypes[]` with every field except `trust`; `secrets[]` declarations
  are kept (names, labels, help), values never. Also `triageLabels`, `defaultFilters`, instruction texts per category.
- Import (File ▸ Import profile…, wizard **Connectors** step, Settings ▸ Connectors ▸ Import from a profile…):
  validation (refusals change nothing): schema errors per §2 listed by type; `schemaVersion` too new; more than 50 types.
  The diff dialog lists each type as **New**, **Changed** (field-level diff; execution fields highlighted) or
  **Same**, with per-type choice for collisions: **Replace mine**, **Keep mine**, **Import as a copy** (`<id>-2`).
- Every imported or replaced `cli`/`web` type arrives **disabled** with the status **Needs review** (§8.4); the section
  does not appear until the user approves it.

### 7.14 Connector error cards (inline in the section, compact)

Titles, sentences and button labels are those of the error catalogue in **02 §9.5**; this table maps error codes to
its rows.

| Code(s) | 02 §9.5 card | Buttons |
|---|---|---|
| `timeout` | **The connector did not answer** | **Read again**, **Edit work type…** |
| `unavailable`, `internal`, `too_large`, a non-zero exit without an error envelope | **<label> is unavailable** (exit code shown in Details) | **Read again**, **Edit work type…** |
| `protocol` | **Connector output is not valid JSON** / **Connector output does not match the schema** | **Edit work type…**, **Read again** |
| `secret_missing` | **Connector secret missing** | **Add secret…** (Accounts ▸ Connector secrets, focused on this type), **Read again** |
| `auth` (header / secret) | **Connector secret rejected** | **Add secret…**, **Read again** |
| `auth` with `details.signin` (`auth: browser`) | **Sign-in needed** | **Sign in…** (opens `signInUrl` in the right pane; after the page reaches the origin, the section re-reads), **Read again** |
| `rate_limited` | **Too many requests** | **Read again** (disabled until the retry time; label "Read again at h:mm") |
| `not_installed` (program / folder) | **Connector command not found** | **Edit work type…**, **Open the Doctor** |
| `not_installed` + `pythonPackage` | **Python package missing** | §6.13 |
| `not_approved` | **This connector needs your review** | **Review…** |
| `bad_args`, `unsupported` | **The connector could not do that** | **Edit work type…** |

Each card has **Details ▸** (redacted: code, message, exit code, HTTP status, stderr tail) and **Copy details**; the
section's last-good rows stay below, dimmed.

### 7.15 "Find it for me" (CLI lists)

Available in the Add / Edit form for `list` + `cli` (both **From a skill…** and **Any command…**).

1. The user types a description ("open items assigned to me in the build queue").
2. The harness gathers help text read-only, without the model: for a skill, `python -m <pkg> --help` and the `--help`
   of up to 8 list-like verbs (30 s each); for a command, `<command> --help` (then `-h`, then `/?` if the previous printed
   nothing), 30 s, stdout + stderr, ANSI codes stripped. Each help ≤ 24,000 chars (cut with "…(cut)").
3. ONE Copilot turn: `copilot -p <prompt> --output-format json --no-color --deny-tool=write --deny-tool=shell
   --no-ask-user [--model <Terminal Chat default>]`, cwd `<home>`, session name "Simple Harness list helper" (hidden
   from session lists by `sessionHideNames`), `SH_ASK_*`, `SH_SESSION_ID`, `COPILOT_AGENT_SESSION_ID`,
   `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` removed from its environment, budget **180 s**. The prompt states: the user's
   description, that the harness will run the command and read the JSON it prints, "Using ONLY the help text below …
   Do NOT use any tools and do not run anything. Reply with ONLY a JSON object", and the shape
   `{"verb":"…","args":["…"],"rowsPath":"","title":"…","id":"…","cols":["…"],"why":"one short sentence"}` (`verb` empty
   for a plain command).
4. The first `{…}` of the assistant text is parsed: `args` normalised (string → split with these rules: quotes group
   words, backslash is a plain character), `--json` removed for skills (the harness adds it), `cols` ≤ 3.
5. The proposal is filled into the form with a dim line "Suggested by Copilot: <why>" and **Preview runs at once**
   (a plain read, no model). Nothing is saved until the user presses **Save**. Errors: "describe the list you want
   first", "the --help is empty; pick the verb by hand", "no reply from Copilot", "no JSON in the reply".
6. Reads of the saved connector never use the model.

### 7.16 Add work type dialog (step by step)

A modal (≤ 860 × 640 px, resizable), opened from Settings ▸ Connectors ▸ **＋ Add work type…**, the setup wizard's
Connectors step, Work mode's empty state ("＋ Add work type…") and the palette (**Add work type…**). Steps in a left
rail; **Back** / **Next** / **Cancel**; Esc asks "Discard this work type?" when anything was typed.

**Step 1: Kind**

```
┌ Add work type ─────────────────────────────────────────────────────────────────────── × ┐
│ 1 Kind        │ What should this work type bring in?                                     │
│ 2 Source      │ ┌──────────────────┐ ┌──────────────────┐ ┌──────────────────┐ ┌──────────┐│
│ 3 Secrets     │ │ ✉ Custom email   │ │ 💬 Custom text   │ │ 🌐 Custom list   │ │ >_ Custom││
│ 4 Test        │ │ A program or web │ │ messaging        │ │ via web URL      │ │ list via ││
│ 5 Show        │ │ service that     │ │ A program or web │ │ JSON, CSV or an  │ │ CLI: a   ││
│ 6 Review      │ │ lists your mail  │ │ service: chats   │ │ HTML table       │ │ command  ││
│               │ └──────────────────┘ └──────────────────┘ └──────────────────┘ └──────────┘│
│               │ Label [                    ]  Id [auto from label   ] (mono, editable once)│
│                                                              [Cancel]          [Next ▸]   │
└───────────────────────────────────────────────────────────────────────────────────────────┘
```

**Step 2: Source**

- **Where does it read from?** radios, offered for every kind: **A program on this computer** (`cli`) / **A web
  address** (`web`). The two list kinds preselect their own source (Custom list via web URL = web, Custom list via CLI =
  program) and switching the radio switches the kind card; email and messaging default to **A program on this computer**.
- Program (email / messaging / CLI list): **Program** (path + Browse…, or a name on PATH; resolved path shown under it),
  **Arguments** (one per line), **Working folder**, and for CLI lists the tabs **From a skill…** / **Any command…** with
  **Find it for me** (§7.15). Messaging adds **Read all chats in one call** (batch). Email adds **Days** and
  **Folders**.
- Web list: **Address** (URL with token buttons `{since}` `{page}` …), **Method**, **Headers** (name / value rows; a
  **Use a secret** button inserts `{secret:NAME}` and adds the declaration), **Sign-in**: radios **None** /
  **Secret in a header** / **My browser sign-in** (with the note "Reads the page the way the right pane sees it, after
  you sign in there."), **Format** (JSON / CSV / HTML table / Links on the page), **Pages** (None / Next link /
  Page number / Offset / Cursor).
- Web email / web messaging: **Base address** (`baseUrl`), **Sign-in** (the same three radios), **Common headers**
  (with **Use a secret**), then the **Requests** editor: a list of the kind's verbs on the left (email: **List mail**,
  **Open a message**, **Download an attachment**, **Check connection**; messaging: **Conversations**, **Messages**,
  **Directory**, **Photo**, **Check connection**; required ones marked, optional ones with an **Add** toggle) and, for
  the selected verb, its request block (§3.2.8): **Address** (token buttons for that verb's tokens), **Method**, **Extra
  headers**, **Body** (POST), **Response** (JSON / File / JSON with a base64 file), **Rows** or **Object** path,
  **Pages**, **Time format** for `{since}`, and the **Field mapping** table (one row per payload key of the verb:
  required keys first, each with a path picker filled from the last test response). Each verb has its own **Test**
  button: it runs that one request with sample inputs (`get`: the first id of the last **List mail** test; `attachment`:
  the first attachment of the last **Open a message** test; `messages`: the first conversation of the last
  **Conversations** test; `photo`: that conversation's first member), shows status, duration, a redacted raw sample and
  the mapped payload, and proposes `rowsPath` and the mapping (confirmed with **Use these**). Email adds **Days** and
  **Folders**.
- Advanced disclosure **[Power]**: environment variables, verb argument templates, raw request-block JSON, budget, cache, rows cap.

**Step 3: Secrets** (skipped when none are declared): one row per secret: label, help, **Paste** (password box; never
echoed), fingerprint after paste `len=N sha256:xxxx` (first 4 bytes hex of SHA-256), **Remove**. Stored on **Next**
directly in Credential Manager (§8.2).

**Step 4: Test and preview**

```
│ 4 Test   │ [Run test]   ✓ health ok: "Connected (read-only)" · 0.8 s                         │
│          │ Rows: [$.data[*] (37) ▾]   Title [summary ▾]  Id [number ▾]                        │
│          │ More columns [state ▾] [owner.display ▾] [ - ▾]   Time [updated ▾]  Unread [ - ▾]  │
│          │ URL [links.self ▾]  or template [                                           ]      │
│          │ ┌ Preview (first 10 of 37) ─────────────────────────────────────────────────────┐ │
│          │ │ Printer on floor 3 jams          Open    Alex Doe    2h                        │ │
│          │ │ VPN drops every hour             New     Sam Roe     1d                        │ │
│          │ └───────────────────────────────────────────────────────────────────────────────┘ │
│          │ Raw sample (first row, flattened) ▸                                                │
```

Email and messaging show their renderers' row preview instead of the mapping pickers (and the messaging step lists the
first 10 conversations; **Watch** ticks here pre-fill the watch list). For web email / messaging, **Run test** runs the
required verbs' requests in order (List mail then Open a message; Conversations then Messages) and the step passes only
when each required key is mapped. Next is enabled only after a successful test
(or with **Save without testing** under ⋯, which saves the type disabled).

**Step 5: Show**: icon picker (Fluent icon search), refresh (Off / 1 / 5 / 15 / 30 / 60 min), budget seconds, filters
(pick a field → auto chips or fixed values, defaults), item folder template (with a live example), instruction
category, startup prompt (with token buttons), **Show in the Simple layout**, **Open items in** (Automatic / Details /
Web page), **Lock the pane to the item's page**, **Hide site navigation (CSS)** [Power], **Notify me** (**Off** / **New
unread items** / **All new items**; preselected by kind, §2.3) with **Only when** [Power] (field + "matches" pattern or
"is one of" values = `notifyFilter`), and for email / messaging **Keep for offline reading** (days, 0 = off; default 30)
with **Cache size limit** [Power] (MB, default 200).

**Step 6: Review**: a read-only summary: kind, source, the exact program + arguments (templates) or URL + method +
header names (web email / messaging: the base address and, per verb, method + URL template + extra header names;
values shown as templates; secret placeholders as `{secret:NAME}`), working folder, environment variable
names, secrets declared (names only), budget, refresh, notify, offline cache. Checkbox **"I trust this program to run on my
computer."** (required for `cli`; for `web` with `auth` other than `none` it reads **"I trust this address to be read
with my sign-in."**).
**Save** writes the definition with `trust` (§8.4), enables it, opens the Work mode section and runs its first read.

### 7.17 Accounts, Doctor, setup wizard

- **Settings ▸ Accounts ▸ Connector secrets**: one row per declared secret of every type: `<type label> · <secret
  label>`, state (**Set** `len=N sha256:xxxx` / **Not set** / **Not needed**), **Paste…** / **Replace…** / **Remove** /
  **Test** (runs the type's `health`, else a one-page read). Values are never displayed.
- **Doctor**: one row per work type (02 §3.8): `✓` ok / `!` warning / `✕` failing / `○` disabled or needs review, the
  health message, and the fixes of 02 §3.8 (**Test**, **Add secret…**, **Sign in…**, **Edit work type…**), plus
  **Review…** for a type that needs review and **Copy install command** for a missing Python package.
- **Setup wizard ▸ Connectors** (skippable): **Import a profile…** (§7.13) or **Add work type…** (§7.16); lists what was
  added; "You can add or change these later in Settings ▸ Connectors."

### 7.18 Add to My items dialog

Tabs **Path, URL or note** · **Paste text / table** · **Command list** (was "Skill list"): the last tab embeds
§7.16 steps 2-4 for a CLI list (From a skill… / Any command… / Find it for me / Preview / Save) and saves a `kind: list`,
`source: cli`, `placement: myItems`, `refreshMinutes: 0` definition (approved by the Save itself, since the user just
reviewed it). A URL that holds tables or links becomes a `placement: myItems` web list (§4.3). Folders, files, pasted text
and pinned single items keep their My items behaviour (MYI-01/02/04-07).

---------------------------------------------------------------------------------------------------------------------

## 8. Security model

### 8.1 Principles

1. **Least privilege**: a connector gets only what its call needs: its own secrets (as env vars of that one process),
   its own state and temp folders, its budget. It never receives the harness's tokens, the Copilot CLI's credentials,
   other types' secrets, session ids or the ask bridge.
2. **Read-only by contract**: the verbs only read. The harness never calls a connector to change data (no mark-read,
   send, delete, move). Triage and noise are local.
3. **No shell**: argv arrays, no command-line strings evaluated by a shell (batch-file exception guarded, §3.1.2).
4. **Explicit trust**: nothing runs, and no URL is read with credentials, before the user approved the exact
   definition (§8.4).
5. **Content stays out of logs and out of the model** unless the user starts a session on an item (then the item
   snapshot / startup prompt is the deliberate hand-over).

### 8.2 Secrets

- Stored ONLY in Windows Credential Manager (generic credential, target `SimpleHarness:<typeId>:<name>`, user name
  `SimpleHarness`, blob UTF-16LE as written by `CredWriteW`; ≤ 2,560 bytes). Read with `CredReadW` only (no `cmdkey`
  parsing). Never written to `global.json`, profiles, backups, logs, temp files, crash reports or the clipboard.
- **Paste** UI: a password input; on save the value is trimmed of surrounding whitespace and CR/LF; the input is cleared
  immediately; the UI never receives the value back. Displayed only as a **fingerprint** `len=N sha256:xxxx` (length
  in characters, first 4 bytes of SHA-256 in lower-case hex), computed by the backend.
- Delivery: `cli` → env `SH_SECRET_<NAME>` set on that child only (never inherited by other children: the backend builds
  each child's env explicitly); `web` → substituted into headers / body / URL in the backend just before sending. The
  UI and the model never receive secret values; IPC commands never return them; error texts are redacted with the exact
  values (§6.9).
- A connector MUST NOT print a secret. If a secret value (or its base64 / URL-encoded form) appears in stdout, the
  backend replaces it with `***` before parsing and logs the notice "The connector printed a secret; it was hidden."
- Removing a type deletes its credentials (§6.11). Backups (Settings ▸ Backup) list the secret NAMES needed so a restore
  can prompt for them; values are never backed up.

### 8.3 Process execution

- argv only; `.cmd`/`.bat` guarded (§3.1.2); `.ps1`, `.py`, `.lnk`, `.vbs`, `.js`, `.hta`, `.scr`, `.msi` refused as
  `command`.
- Job object per call (tree kill at budget and at app exit); `CREATE_NO_WINDOW`; stdin null; below-normal priority.
- Environment built explicitly (§3.1.3); `cli.env` cannot override `SH_*`, `PATH`, `PATHEXT`, `SystemRoot`, `ComSpec`,
  `TEMP`, `TMP`.
- The harness never runs connectors elevated: if the app itself runs elevated, connector reads are refused with
  "Connectors do not run while Simple Harness runs as administrator." (prevents a user-editable definition from running
  with admin rights).
- Templated values cannot introduce new arguments (one value = one argument) and cannot contain NUL; values containing
  CR/LF are refused for batch files and headers.

### 8.4 Approval (trust) and profile import

- **Execution fields**: `source`, `cli.command`, `cli.args`, `cli.cwd`, `cli.env`, `cli.verbStyle`, every
  `verbs.*.args`, `verbs.*.url`, every `verbs.*.request` (`url`, `method`, `headers`, `body`, `contentType`), `web.url`,
  `web.baseUrl`, `web.method`, `web.headers` (names and templates), `web.body`, `web.auth`,
  `web.signInUrl`, `lockAllow`, `hideSiteChromeCss`, `secrets[].name`. (`notify`, `notifyFilter`, `cacheDays`,
  `cacheMaxMB` and the request blocks' mappings are not execution fields.)
- `trust = {"approvedAt": "<time>", "fingerprint": "sha256:<hex of the canonical JSON of the execution fields>",
  "by": "<Windows user name>"}`, written only by the backend when the user ticks the trust checkbox and saves (§7.16
  step 6), or approves in **Review…**.
- At load and before every call the backend recomputes the fingerprint. Missing or mismatching `trust` → the type is
  **Needs review**: no call runs (`not_approved`), the section is hidden in Simple and shows a review card in Power.
  This covers profile import, hand edits of `global.json`, and backups restored from another machine (the `by` user
  must match too).
- **Review…** shows the Step 6 summary (§7.16), with a diff against the previously approved values when known, and the
  buttons **Approve and enable** / **Keep disabled** / **Remove**.
- Profile import never carries secrets or `trust`; imported `cli` / `web` types always start disabled and Needs review.
  The import dialog additionally shows, per type, the program path or URL origin in mono text, so the user sees what
  would run before any approval.

### 8.5 Web and browser reads

- TLS validation always on (Windows store); no `http:` except loopback; https → http redirects refused; secret headers
  dropped on cross-origin redirects; cookies not kept between `auth: none/header` calls.
- `auth: browser`: origin-restricted hidden WebView2 (§3.2.4 rule 5), no new windows, downloads cancelled, permission
  prompts denied, extraction script injected only on the definition's origin, window destroyed after each call. The
  embedded pane's lock (`lockPaneToItemUrl`) is a UX boundary, not a security boundary (links elsewhere open in the
  user's browser after the link offer).
- Size caps: 10 MB per response, 50 pages max, 500 rows max; binary downloads 50 MB (attachments) and 2 MB (photos).
- **Web email / messaging**: every request of a type stays on the origin of `web.baseUrl` (checked after template
  expansion and on every redirect hop, §3.2.1). The only exceptions are `{attUrl}` / `{photoUrl}` downloads (URLs the
  source returned): on another origin they must be `https` and are fetched by the backend with **no credentials** (no
  secret headers, no cookies, never through the hidden browser). Each verb is its own call with its own budget,
  single-flight key, log line and redaction; secrets reach only the headers / body / URL of that type's own requests.
- Binary responses are streamed to the type's temp folder with the cap enforced while streaming, never parsed as
  markup or executed; photos must carry an image signature; attachments follow §8.7.

### 8.6 HTML sanitisation (email bodies, message HTML)

- Sanitiser: **DOMPurify** with `WHOLE_DOCUMENT: true`, `RETURN_DOM: true`, `FORBID_TAGS: [script, iframe, frame,
  frameset, object, embed, applet, form, input, button, select, textarea, base, meta, link, svg, math, template]`,
  `FORBID_ATTR: [target, srcset, ping, formaction]`, all `on*` attributes removed (DOMPurify default), allowed URI schemes
  `http`, `https`, `mailto`, `cid` (before inlining), `data:` only for `img` with the image types of §5.3.
- Rendered into a **shadow root** (mode open) inside the right pane so mail CSS cannot reach the app; `<style>` content
  is kept but `@import` rules are removed, `position: fixed` → `position: absolute`, and `url(` values pointing to remote
  hosts are removed unless images are loaded.
- **Remote images blocked by default**: every `img` whose `src` is http(s) is replaced by a placeholder; the bar
  "Remote images are blocked." with **Load images** re-renders that message with remote images allowed (for this view
  only; `email.allowRemoteImages: true` makes it the default for the type). Loaded images are fetched by the WebView with
  no app credentials and `referrerpolicy="no-referrer"`.
- Links: clicks are intercepted in the shadow root; `http`/`https`/`mailto` go through the link offer ("Open this link
  outside Simple Harness?"); anything else toasts "Not opened (unsupported link): …". No navigation of the app window
  ever happens.
- Caps: HTML 4,000,000 chars, inline images 1.5 MB, text 500,000 chars (email); message HTML 200,000 chars.

### 8.7 Files from connectors (attachments, photos)

- The connector may write only to the `{dest}` path the harness passed, inside its own `SH_TEMP_DIR`. The harness
  canonicalises the returned `path` and refuses (`protocol` "The connector wrote outside its folder.") any path that is
  not exactly `{dest}`, any reparse point / hard link / junction, any file larger than the cap (attachments 50 MB, photos
  2 MB).
- `source: "web"`: the harness itself writes the downloaded bytes to the same temp path (§3.2.8); the size cap, the
  regular-file check, the name sanitising, the no-overwrite save and the preview rules below apply unchanged.
- File **names** from connectors (attachment `name`) are sanitised before use: path separators, `:` and control
  characters removed, Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`) prefixed with `_`, trailing
  dots and spaces trimmed, ≤ 120 chars keeping the extension, empty → `attachment`. Saved without overwriting (` (1)`).
- Previews follow FVW-01 (programs and scripts never run; "… is a program/script. Opening it outside Simple Harness may
  run it. Open it anyway?").
- Item folders are created only under `<ws>` (§2.10); `item.json` is written with the harness's own serializer.

### 8.8 Data at rest

- Item content is written to disk only in: the **work cache** of email and messaging types (§6.8.2: DPAPI-encrypted for
  the current Windows user, hashed file names, age and size capped, cleared on removal, excluded from backups unless
  **Include work caches** is ticked); `item.json` in item folders (deliberate, on ▶); avatars; files the user saves; and
  the connector's own `SH_STATE_DIR` (connector's responsibility). List-kind items, last-good data and the memory caches
  stay in RAM.
- The work cache's `index.json` holds hashed names, sizes and times only; no ids, titles or content.
- The triage ledger holds ids, labels and references only (no subjects).
- Logs follow §6.9.
- **Notifications** (§7.7) carry only the item title / subject, the sender and the type label; never body text,
  previews, message text, attachment names or other field values. Windows keeps shown toasts in its notification centre
  like any other app's.

---------------------------------------------------------------------------------------------------------------------

## 9. Conformance tests, reference stubs, checklist

### 9.1 Test harness setup

- Tests run with `SH_HOME` pointing to a temp folder and a sandboxed Credential Manager prefix (`SimpleHarness-test:`)
  so real credentials are untouched.
- Stub connectors are tiny scripts or executables in the test tree. They take their behaviour from **fixture files**
  selected by the non-secret env var `STUB_FIXTURES` (set through `cli.env`) and a **mode** chosen by `STUB_MODE`
  (default `ok`). They never contact a network.
- The web stub is a local HTTP server on `127.0.0.1:<random port>` serving fixtures (http on loopback is allowed).
- Every test asserts on: the normalised result (§5.12) or error (§5.11), the provider log line (§6.9), and that no
  secret value appears in any log, result, UI state or temp file left behind.

### 9.2 Reference stub: generic cli echo (all kinds)

Pseudo-code, language-neutral (a Python, Node or Go rendering of this is ~60 lines):

```
program stub
  verb     = first argv element that is a known verb, else "list"        # verbStyle none -> "list"
  args     = parse remaining argv as --name value pairs and positionals
  fixtures = env STUB_FIXTURES                                           # folder
  mode     = env STUB_MODE or "ok"
  write to stderr: "stub: verb=" + verb                                   # diagnostics never on stdout

  if env SH_PROTOCOL != "1":            exit 2
  if mode == "slow":                    sleep(env SH_BUDGET_S + 30); exit 0          # must be killed at the budget
  if mode == "spawn-child":             start child process "stub --sleep-forever"; sleep forever   # tree kill test
  if mode == "envelope":                print {"error":{"code":"unavailable","message":"Source offline.","retryable":true}}; exit 3
  if mode == "legacy-unavailable":      print {"error":"unavailable: source offline"}; exit 1
  if mode == "exit-only":               exit 4                                       # auth via exit code, empty stdout
  if mode == "garbage":                 print "hello, not json"; exit 0
  if mode == "noise-then-json":         print "warming up..."; print fixture(verb); exit 0   # lenient lists only
  if mode == "jsonl":                   for row in fixture(verb).rows: print json(row) on one line; exit 0
  if mode == "huge":                    print a JSON array of 9 MB; exit 0
  if mode == "not-utf8":                write bytes 0xFF 0xFE 0x41 then fixture; exit 0
  if mode == "secret-check":            print {"items":[{"id":"1","title": sha256(env SH_SECRET_TOKEN)[0..8]}]}; exit 0
  if mode == "secret-leak":             print {"items":[{"id":"1","title": env SH_SECRET_TOKEN}]}; exit 0   # must be redacted
  if mode == "env-dump":                print {"items":[ {"id":k,"title":k} for k in env names ]}; exit 0  # names only
  if mode == "partial":                 doc = fixture(verb); doc.partial = true; print doc; exit 0
  if mode == "deadline":                sleep until env SH_DEADLINE_MS - 5000; print fixture(verb) with partial=true; exit 0

  match verb
    "health":        print {"status":"ok","message":"stub ready","version":"0.0.1","protocol":1}
    "list":          print read(fixtures/list.json)                 # email: §5.2 shape; list: any JSON
    "get":           print read(fixtures/get-<id>.json) or envelope not_found (exit 5)
    "attachment":    copy fixtures/att-<attId>.bin to args.dest; print {"path":args.dest,"name":"a.txt","size":filesize}
    "conversations": print read(fixtures/conversations.json)
    "messages":      if args has --convs-file: build {"convs":{id: read(fixtures/messages-<id>.json)}} for each listed id
                     else print read(fixtures/messages-<convId>.json)
    "directory":     print filter(read(fixtures/directory.json), args.query)
    "photo":         if exists fixtures/photo-<userId>.png: copy to args.dest; print {"path":args.dest,"contentType":"image/png"}
                     else print {"none":true}
    otherwise:       print {"error":{"code":"unsupported","message":"unknown verb"}}; exit 6
  exit 0
```

Fixture sets shipped with the tests (neutral data, "example.test" addresses): `email-basic` (12 messages over 3 days,
2 unread, 1 with attachments, 1 inline image, 1 auto-reply for noise, 1 CC-only, 1 draft), `messages-basic`
(4 conversations: one-on-one, group, meeting, channel; 10 messages each, 2 own), `list-nested` (rows at
`$.data.items`, nested objects, numbers, booleans, a missing id), `list-scalars` (array of strings).

### 9.3 Reference stub: web server

```
server stub-web on 127.0.0.1:<port>
  GET /json?page=N            -> 200 {"data":[25 rows of page N]}  (pages 1..3, page 3 has 10 rows)
  GET /json-next              -> 200 {"items":[...], "next":"/json-next?c=2"} ... last page without "next"
  GET /json-next-offsite      -> 200 {"items":[...], "next":"http://other.invalid/x"}
  GET /cursor?cursor=C        -> 200 {"rows":[...], "cursor":"C+1"} until C=4 -> no cursor
  GET /csv                    -> 200 text/csv; semicolon-delimited, quoted fields, BOM
  GET /table                  -> 200 text/html with two <table>s; the second has headers Id, Title, Status, Link(<a>)
  GET /links                  -> 200 text/html with <main> holding 6 links (2 offsite, 1 javascript:, 1 duplicate)
  GET /auth                   -> 401 unless header Authorization == "Bearer " + EXPECTED; never echoes the header
  GET /ratelimit              -> 429 Retry-After: 2 the first time, then 200
  GET /ratelimit-long         -> 429 Retry-After: 120
  GET /slow                   -> responds after 600 s
  GET /big                    -> 12 MB JSON
  GET /redirect-insecure      -> 302 to http://127.0.0.2/ (non-loopback-equivalent insecure target in the test resolver)
  GET /redirect-cross         -> 302 to http://localhost:<port>/echo-headers (different origin: must arrive without Authorization)
  GET /login, /app            -> cookie-based sign-in page for the browser-auth tests (password box visible)
  # web email (fixture set email-basic in a foreign JSON shape)
  GET /mail/messages?since=S&cursor=C   -> 200 {"messages":[...6 rows...], "next":"C+1"}; 2 pages; echoes S in a debug header
  GET /mail/messages/{id}               -> 200 {"id", "body":{"type":"html"|"text","content"}, "to":[...], "files":[...]}; unknown id -> 404
  GET /mail/messages/{id}/files/{a}/content -> 200 application/octet-stream, Content-Disposition: attachment; filename="../a?.txt"
  GET /mail/messages/{id}/files/{a}/b64     -> 200 {"contentBytes":"<base64>","name":"a.txt"}
  GET /mail/messages/m-big/files/x/content  -> 200 streams 60 MB
  GET /mail/offsite-file                -> the URL of a file on a second loopback origin (must be fetched without credentials)
  # web messaging (fixture set messages-basic)
  GET /chat/conversations?page=N        -> 200 {"value":[4 conversations], "me":{"id":"u-1","name":"Me Myself"}}
  GET /chat/conversations/{id}/messages?top=N&since=S -> 200 {"value":[...]}; c-44 -> 404; c-45 -> responds after 600 s
  GET /chat/directory?q=Q               -> 200 {"value":[...]}
  GET /chat/users/{u}/photo             -> u-2: 200 image/png; u-3: 404; u-4: 200 text/html "not an image"
  POST /fixtures/add?set=S              -> test control: appends new items / messages to a fixture set (new-item tests)
```

### 9.4 Conformance tests

Each test id is referenced from 01's HOOK- features. "Expect" lists the observable outcome.

**Common (all kinds)**

| Id | Test | Expect |
|---|---|---|
| CT-01 | Definition validation: each rule of §2.2-§2.10 violated once | save refused with the stated message; nothing written |
| CT-02 | `schemaVersion: 2` in global.json | type disabled, message "This connector was made for a newer Simple Harness (schema 2)…" |
| CT-03 | Budget: stub `slow`, `budgetSeconds: 10` | error `timeout` "timed out after 10 s (ended by Simple Harness)" at 10 s ± 1 s; UI shows it (not a UI-side timeout); log outcome `timeout` |
| CT-04 | Tree kill: stub `spawn-child`, budget 10 | after the call, neither stub nor its child is running |
| CT-05 | Single-flight: 3 refreshes within 100 ms | one process spawned; 2 results with `joined: true`; button tooltip "still reading…" |
| CT-06 | Cache: timer read within `cacheSeconds` | no spawn, `cached: true`; ⟳ and F5 spawn |
| CT-07 | Backoff: stub `envelope` then `ok` | retries at +1, +2, +5, +15 min (fake clock); recovers, announced once each way |
| CT-08 | `retryable: false` (exit-only auth) | no automatic retry; card **Sign-in needed** |
| CT-09 | Last-good: ok, then `envelope` | rows still shown, dimmed; **⊘ Unavailable**; status bar "1 sources down" |
| CT-10 | `refreshMinutes: 0` | no timer registered (assert timer table), reads on open / ⟳ / F5 only |
| CT-11 | Minimise 20 min with a 5 min timer | no reads while minimised; one read on restore |
| CT-12 | Protocol: `garbage` (strict) | `protocol` error with redacted sample in Details |
| CT-13 | `huge` | `too_large`; process ended at once |
| CT-14 | `not-utf8` | parsed; notice about non-UTF-8 |
| CT-15 | Legacy `unavailable:` string | code `unavailable` |
| CT-16 | Exit code mapping 2/3/4/5/6/7/9 with empty stdout | codes per §3.1.5 |
| CT-17 | `_log` | removed from result; appended to providers-notes.jsonl redacted; strings > 200 chars dropped |
| CT-18 | Env: `env-dump` | contains `SH_PROTOCOL, SH_TYPE_ID, SH_KIND, SH_VERB, SH_BUDGET_S, SH_DEADLINE_MS, SH_WORKSPACE, SH_STATE_DIR, SH_TEMP_DIR`; does NOT contain `SH_HOME`, `SH_ASK_DIR`, `SH_SESSION_ID`, `GH_TOKEN`, `GITHUB_TOKEN`, `COPILOT_GITHUB_TOKEN`, `COPILOT_AGENT_SESSION_ID`, `COPILOT_CUSTOM_INSTRUCTIONS_DIRS`, another type's `SH_SECRET_*` |
| CT-19 | Secret delivery: `secret-check` | title = first 8 hex of SHA-256 of the stored value |
| CT-20 | Secret leak: `secret-leak` | title shows `***`; notice "The connector printed a secret; it was hidden."; value absent from logs |
| CT-21 | `{secret:X}` in a cli arg | save refused |
| CT-22 | Templating: optional and repeat groups, empty tokens, `{{`/`}}`, a value with spaces and quotes | exact argv observed by the stub (stub echoes argv as JSON in a debug mode) |
| CT-23 | Batch-file guard: `.cmd` with a value containing `&` | `bad_args`, not run |
| CT-24 | Not installed: missing program; missing cwd | `not_installed` cards |
| CT-25 | Python module missing (`No module named 'abc'` on stderr) | card "Python package missing" with Copy install command; nothing installed |
| CT-26 | Approval: edit `cli.args` in global.json by hand | type Needs review; no spawn; **Review…** shows the diff; approve → runs |
| CT-27 | Profile import with a cli type | imported disabled, Needs review; no secrets; program path shown in the import dialog |
| CT-28 | Elevated app | reads refused with the stated message |
| CT-29 | Logs | one line per call with the §6.9 fields; no titles, argv values, query strings, header values; files > 14 days pruned |
| CT-30 | Temp | `SH_TEMP_DIR` removed after each call; orphans > 15 min removed at start |
| CT-31 | Concurrency | 6 types refreshing at once → max 4 processes; queued ones start as slots free |
| CT-32 | Item link | `[x](item:tickets/T-77)` opens the item; unknown type message; removed item message |
| CT-33 | Remove with Undo | Undo within 10 s restores everything incl. secrets; after 10 s secrets gone from Credential Manager |
| CT-34 | Instruction tokens | `{field.owner}`, `{link}`, unknown token reported in preview |
| CT-35 | Item folder | template expansion, slug rules, reuse by marker, `-2` on clash, never outside `<ws>` |

**Custom email**

| Id | Test | Expect |
|---|---|---|
| EM-01 | list `email-basic` | 12 rows by day groups; 2 bold unread; count = unread non-noise non-triaged |
| EM-02 | Include chips (Power) default | read, CC-only, noise, triaged rows hidden; toggling shows them |
| EM-03 | Noise rule `^(automatic reply)` on subject | auto-reply classified; **Not noise** override wins; **Apply noise rules** restores |
| EM-04 | get with inline `cid:` image | image shown inline; > 1.5 MB inline → placeholder |
| EM-05 | Remote image in html | blocked + "Load images"; after click shown |
| EM-06 | Sanitiser | `<script>`, `onclick`, `<form>`, `<iframe>`, `javascript:` href, `target` removed; CSS `@import` removed; app styles unaffected |
| EM-07 | attachment | lazy call on click; file verified; saved without overwriting; stub writing outside `{dest}` → refused |
| EM-08 | Never marks read | no verb other than list/get/attachment/health is ever called (spy) |
| EM-09 | Triage | ledger entry `team-mail/m-1`; row 55 %; Clear removes |
| EM-10 | ▶ | session in `<ws>\team-mail-<slug>`; `item.json` with text body; header ✉ button; startup prompt resolved |
| EM-11 | `truncated` (600 items) | 500 shown, notice "Showing the newest 500 messages." |
| EM-12 | get `not_found` | "This message is no longer available from Team mail." with Read again |
| EM-13 | Web list (`source: web`, stub `/mail/messages`) | cursor pages merged; `{since}` sent in `sinceFormat`; rows mapped to §5.2 (unread inverted with `truth: ["false"]`); same rows, groups and count as EM-01 |
| EM-14 | Web get | object mapped (`html` / `text` via `when`, `to[]` via `items`); unmapped keys taken from the list row; unknown id → `not_found` message |
| EM-15 | Web attachment, `binary` | saved under the sanitised `Content-Disposition` name without overwriting; 60 MB → `too_large` "The file is larger than 50 MB.", partial file deleted |
| EM-16 | Web attachment, `json-base64` | decoded and saved with the same checks |
| EM-17 | Web auth header | the secret header reaches every verb's request; never in logs or results; missing secret → "Sign-in needed" without a request |
| EM-18 | Request origin | a request URL whose expansion leaves `baseUrl`'s origin is refused at save (literal) or at run time (token); an offsite `{attUrl}` is fetched without the secret header |
| EM-19 | Editor per-verb Test | each verb's Test shows status, raw sample and mapped payload and proposes a mapping; Save refused while a required key is unmapped ("get: map html or text to a field of the response.") |
| EM-20 | Runtime parity | for a web email type: budget timeout, single-flight join, 500-row cap notice and 429 handling give the same results as CT-03, CT-05, EM-11 and WB-11 |

**Custom text messaging**

| Id | Test | Expect |
|---|---|---|
| MS-01 | Picker | conversations listed with types; watch 2, favourite 1; Done reads at once |
| MS-02 | Unread watermark | first read: unread 0; stub adds 3 messages (1 own) → unread 2; open transcript → 0 |
| MS-03 | Batch partial | one conversation `timedOut` → keeps previous messages, amber partial line, failure counter unchanged |
| MS-04 | Unreadable after 3 | 3 consecutive errors → "⚠ unreadable" + Stop watching (Undo works); a success in between resets |
| MS-05 | Per-conversation mode | ≤ `concurrency` processes at once; per-conversation budget enforced |
| MS-06 | "n new" chip | bound session shows "2 new"; click fills the composer with the stated text (not sent); after send, watermark and `itemSentAt` advance |
| MS-07 | Photos | `photo` called ≤ 8 per cycle, 2 parallel; `none` cached 7 d; failure cached 1 d; initials fallback |
| MS-08 | Directory | used only for queries ≥ 2 chars when `complete: false` |
| MS-09 | Read-only | no send verb exists; transcript has no input |
| MS-10 | Web conversations (`source: web`) | rows mapped incl. `type` translation; `docMap` gives `me.id`; own messages excluded from unread |
| MS-11 | Web messages per conversation | `{convId}`, `{last}`, `{since}` expanded (`since` omitted on a first read); ≤ `concurrency` requests in flight, `minIntervalMs` apart; `messages.batch: true` ignored |
| MS-12 | Web 404 / slow conversation | c-44 counts a failure (unreadable after 3); c-45 is `timedOut` at the budget, keeps its previous messages, amber partial line |
| MS-13 | Web directory | `{query}` sent only for ≥ 2 characters |
| MS-14 | Web photo | u-2 stored as png; u-3 (404) → `none`, initials, 7 d; u-4 (not an image) → `.fail`, retried after 1 d |

**Notifications and new items (email, messages, list)**

| Id | Test | Expect |
|---|---|---|
| NT-01 | Baseline | first read after start (and after adding / enabling / editing the type): no toast, no Attention row |
| NT-02 | One new unread email, app not in front | one toast: subject + sender, **Open**; the toast XML (`SH_NOTIFY_LOG`) has no preview, body or attachment text |
| NT-03 | Three new items in one read | one toast "3 new items in Team mail" / "Latest: <title>" |
| NT-04 | App in front | no toast; Attention Center **Work** pill and row "Team mail · 3 new items" with **Open** |
| NT-05 | Rate limit | a second batch within 5 min: no toast; at the end of the window one coalesced toast for the still-unseen items; none if the section was opened meanwhile |
| NT-06 | Rules | triaged, noise and own messages never notify; a `notifyFilter` mismatch does not notify; `notify: "off"`: no toast and no row; master switch off: no toast, row still shown |
| NT-07 | Open | window to front, Work mode, section open, item (newest) in the right pane; the type's unseen count cleared; a transcript advances the watermark |
| NT-08 | Minimised / closed | a notifying type keeps its timer while minimised and while its section is closed; a `notify: "off"` type pauses as §6.3 |
| NT-09 | Messaging | only watched conversations notify; a newly watched conversation's first read is a baseline; the bound session's "n new" chip behaves as MS-06 |

**Work cache (email, messages)**

| Id | Test | Expect |
|---|---|---|
| WC-01 | Write | after `get`, `cache\work\team-mail\<32 hex>.json.enc` exists; no file under `cache\work\` contains an id, subject or body in plain bytes |
| WC-02 | DPAPI | entries decrypt only with `CryptUnprotectData` as the same user; a corrupted or foreign file is deleted and treated as a miss |
| WC-03 | Offline open | stub `envelope` after a successful get: the viewer shows the cached copy with "Cached <M/D h:mm>" |
| WC-04 | Instant reopen | the cached copy renders before the background `get` returns, then updates in place |
| WC-05 | Restart with the source down | the email section shows its cached rows dimmed (tooltip "Cached <M/D h:mm>"); a watched conversation's transcript is readable |
| WC-06 | Limits | `cacheDays` expiry (fake clock); `cacheMaxMB` evicts least recently opened entries to < 90 %; `cacheDays: 0` writes nothing and deletes existing files |
| WC-07 | Clearing | per-type **Clear cache**, Settings ▸ Advanced **Clear work caches**, and removal after the Undo window delete the folder; Undo within 10 s keeps it; an execution-field change clears it |
| WC-08 | Backup | the default backup has no `cache\work\` entries; with **Include work caches** it has them, still encrypted |
| WC-09 | Attachments | bytes cached only after the attachment was opened or saved; the second open works with the source down |
| WC-10 | Web parity | WC-01, WC-03 and WC-05 pass with the web email and web messaging stubs |

**Custom list via web URL**

| Id | Test | Expect |
|---|---|---|
| WB-01 | json + page pagination | 60 rows (25 + 25 + 10), stops at the short page |
| WB-02 | nextLink, offsite next | stops with notice "Stopped at a link to another site." |
| WB-03 | cursor | follows until no cursor; repeated cursor stops |
| WB-04 | maxRows 500 with 50 pages of 25 | 500 rows, `truncated`, notice |
| WB-05 | csv (semicolon, BOM, quotes) | columns detected; mapping by header name |
| WB-06 | html-table second table by `auto` match; `.href` field | correct rows; URLs absolute |
| WB-07 | html-links | 3 rows (offsite, javascript:, duplicate removed) |
| WB-08 | auth header | `Authorization` sent; missing secret → "Sign-in needed" without a request |
| WB-09 | Cross-origin redirect | secret header not received by the other origin |
| WB-10 | https → http redirect | refused |
| WB-11 | 429 Retry-After 2 | waits, retries once, succeeds |
| WB-12 | 429 Retry-After 120 | `rate_limited`; backoff waits ≥ 120 s; card "Read again at h:mm" |
| WB-13 | 12 MB body | `too_large` |
| WB-14 | Browser auth sign-in page | ends with `auth` + `signin` after 12 s visible password box; extraction script never injected on the login origin; **Sign in in the pane** then re-read succeeds |
| WB-15 | Browser origin restriction | navigation to another origin cancelled in the hidden view |
| WB-16 | lockPaneToItemUrl | in-pane navigation to another path is cancelled and offered outside |
| WB-17 | hideSiteChromeCss | injected only on the item origin; Site navigation toggle removes it; `@import` refused at save |
| WB-18 | Rows path auto-detect | proposes the biggest array; alternatives listed; frozen on Save |

**Custom list via CLI**

| Id | Test | Expect |
|---|---|---|
| CL-01 | Lenient: `noise-then-json`, `jsonl` | parsed |
| CL-02 | Empty stdout, exit 0 | zero rows + hint "(does it need a --json flag?)" |
| CL-03 | From a skill | package and venv Python detected; `--json` appended once; verbs list-like first |
| CL-04 | Find it for me | one `copilot -p` with the deny flags and 180 s budget; proposal filled; preview runs; nothing saved until Save; no model use on later reads |
| CL-05 | Id / title guess, ≤ 3 columns | per §4.4.4 |
| CL-06 | Missing id rows | skipped with notice |
| CL-07 | `nextCursor` paging | concatenated; stops on repeat |
| CL-08 | My items placement | the list shows inside My items with no timer |

### 9.5 Rebuild checklist (must all be true)

- [ ] Definitions validate exactly per §2 (ids, reserved ids, enums, ranges, templates, CSS, regexes) with the stated
      messages; unknown keys preserved.
- [ ] Every kind accepts `cli` and `web`; web email / messaging declare one request block per verb (§3.2.8) with
      origin lock, binary caps, per-verb Test and the same runtime rules as every other call.
- [ ] One budget value per call, enforced by the backend, mirrored by the UI (+5 s grace); timeout text exact.
- [ ] Job-object tree kill; `CREATE_NO_WINDOW`; stdin null; UTF-8; stderr only for diagnostics.
- [ ] Environment stripped / injected exactly per §3.1.3; secrets only as `SH_SECRET_<NAME>` of that process.
- [ ] Strict vs lenient parsing; exit-code and envelope mapping; legacy `unavailable:` accepted; `_log` side channel.
- [ ] Web adapter: TLS via Windows store, redirect rules, size caps, formats json/csv/html-table/html-links, JSONPath
      subset, pagination modes and stop rules, rate-limit handling, browser auth with origin restriction and sign-in
      detection (40 s / 12 s).
- [ ] Single-flight with joins and "still reading…"; memory caches with ⟳/F5 bypass; concurrency limits.
- [ ] Work cache for email and messaging: DPAPI (CurrentUser) files under `cache\work\<typeId>\`, hashed names,
      `cacheDays` / `cacheMaxMB` eviction, instant reopen, "Cached <time>" offline, Clear cache per type and globally,
      excluded from backups unless ticked.
- [ ] New-item detection with baseline; one Windows toast per type per read (title / sender only, **Open**), 5 min
      rate limit with coalescing, master switch and per-type `notify` / `notifyFilter`; Attention Center **New work
      items** rows; notifying types keep their timers while minimised.
- [ ] Timers: `0` = none; pause while minimised (except notifying types); `refreshWhileClosed`; staggered start; F5 refreshes all.
- [ ] Backoff 1 → 2 → 5 → 15 min honouring `retryAfterSeconds`; last-good dimmed; ⊘ tags; status-bar count.
- [ ] Provider log fields and redaction; 14-day retention; no content, argv values, query strings or secrets.
- [ ] Email: list/get/attachment, unread from the connector only, never marks read, day groups, include chips, noise
      rules + overrides, triage ledger, sanitised shadow-root viewer, remote images blocked, attachment path checks.
- [ ] Messaging: picker with watch / favourite, seen watermark, own messages excluded, partial with `timedOut`,
      unreadable after 3 failures, "n new" chip, transcript, avatar cache.
- [ ] Lists: field mapping with types, filters (auto / fixed / defaults), details and browser renderers, pane lock,
      site-chrome CSS, From a skill, Any command, Find it for me (one read-only turn), preview before save.
- [ ] Item links `item:<typeId>/<itemId>` resolve in the stated order; artifacts chips; link menu.
- [ ] ▶ creates / reuses item folders with markers, writes `item.json`, binds the session; ＋ and drag attach.
- [ ] Instruction categories per type with `{field.<name>}` and `{link}` tokens; defaults from the definition.
- [ ] Simple / Power matrix of §7.10.
- [ ] Settings ▸ Connectors editor (reorder, add, edit, test, duplicate, remove with Undo, export) and the six-step Add
      work type dialog with test / preview and the trust checkbox.
- [ ] Approval fingerprints; imported or hand-edited execution fields → Needs review; profiles never carry secrets.
- [ ] Accounts ▸ Connector secrets (fingerprint only), Doctor row per type, setup wizard Connectors step.
- [ ] All conformance tests of §9.4 pass with the stub connectors of §9.2 / §9.3.

---------------------------------------------------------------------------------------------------------------------

## Appendix A. Formal JSON Schema (condensed)

Draft 2020-12; descriptions omitted (see §2). The rebuild SHOULD ship this file as `schemas\work-type.schema.json` and
validate with it in the backend before the rule checks that JSON Schema cannot express (template tokens, regex
compilation, CSS rules, kind/source combinations beyond those encoded here).

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://simple-harness.invalid/schemas/work-type-1.json",
  "type": "object",
  "required": ["schemaVersion", "id", "label", "kind", "source"],
  "properties": {
    "schemaVersion": { "const": 1 },
    "id": { "type": "string", "pattern": "^[a-z](?:[a-z0-9]|-(?!-)){0,30}[a-z0-9]$" },
    "label": { "type": "string", "minLength": 1, "maxLength": 40 },
    "kind": { "enum": ["email", "messages", "list"] },
    "source": { "enum": ["cli", "web"] },
    "enabled": { "type": "boolean" },
    "placement": { "enum": ["section", "myItems"], "default": "section" },
    "icon": { "type": "string", "maxLength": 64 },
    "description": { "type": "string", "maxLength": 200 },
    "cli": { "$ref": "#/$defs/cli" },
    "web": { "$ref": "#/$defs/web" },
    "verbs": { "type": "object", "propertyNames": { "enum": ["list", "get", "attachment", "conversations", "messages", "directory", "photo", "health"] },
               "additionalProperties": { "$ref": "#/$defs/verb" } },
    "fields": { "type": "object", "required": [], "additionalProperties": { "$ref": "#/$defs/selector" } },
    "columns": { "type": "array", "maxItems": 3, "items": { "type": "string" } },
    "filters": { "type": "array", "maxItems": 4, "items": { "$ref": "#/$defs/filter" } },
    "groupBy": { "type": "string" },
    "sort": { "type": "object", "properties": { "field": { "type": "string" }, "order": { "enum": ["asc", "desc"] } } },
    "refreshMinutes": { "type": "integer", "minimum": 0, "maximum": 1440 },
    "refreshWhileClosed": { "type": "boolean" },
    "budgetSeconds": { "type": "integer", "minimum": 10, "maximum": 600, "default": 90 },
    "cacheSeconds": { "type": "integer", "minimum": 0, "maximum": 3600, "default": 60 },
    "cacheDays": { "type": "integer", "minimum": 0, "maximum": 365 },
    "cacheMaxMB": { "type": "integer", "minimum": 10, "maximum": 2000, "default": 200 },
    "notify": { "enum": ["off", "unread", "all"] },
    "notifyFilter": { "type": "object", "required": ["field"], "properties": { "field": { "type": "string" },
      "pattern": { "type": "string", "maxLength": 500 }, "values": { "type": "array", "maxItems": 20, "items": { "type": "string" } },
      "caseSensitive": { "type": "boolean" } }, "oneOf": [ { "required": ["pattern"] }, { "required": ["values"] } ] },
    "maxRows": { "type": "integer", "minimum": 1, "maximum": 500, "default": 500 },
    "rowsShown": { "enum": [5, 10, 15, 20, 30, 50] },
    "visibleInSimple": { "type": "boolean", "default": true },
    "openItemIn": { "enum": ["auto", "details", "browser"] },
    "itemUrl": { "type": "string", "maxLength": 4096 },
    "lockPaneToItemUrl": { "type": "boolean" },
    "lockAllow": { "type": "array", "maxItems": 10, "items": { "type": "string", "pattern": "^https://" } },
    "hideSiteChromeCss": { "type": "string", "maxLength": 8192 },
    "itemFolder": { "type": "string", "maxLength": 200 },
    "writeItemSnapshot": { "type": "boolean" },
    "instructionCategory": { "type": "string" },
    "startupPrompt": { "type": "string", "maxLength": 20000 },
    "standingInstructions": { "type": "string", "maxLength": 20000 },
    "autoSend": { "type": "boolean" },
    "secrets": { "type": "array", "maxItems": 8, "items": { "type": "object", "required": ["name", "label"],
      "properties": { "name": { "type": "string", "pattern": "^[A-Z][A-Z0-9_]{0,31}$" }, "label": { "type": "string", "maxLength": 60 },
                      "help": { "type": "string", "maxLength": 300 }, "required": { "type": "boolean" } } } },
    "triage": { "type": "object", "properties": { "enabled": { "type": "boolean" }, "labels": { "type": "object" },
                "askRef": { "type": "array", "items": { "type": "string" } } } },
    "noise": { "type": "object", "properties": { "rules": { "type": "array", "items": { "type": "object",
      "required": ["id", "field", "pattern"], "properties": { "id": { "type": "string", "pattern": "^[a-z0-9-]{1,32}$" },
      "label": { "type": "string", "maxLength": 40 },
      "field": { "enum": ["sender", "senderAddress", "subject", "to", "cc", "preview", "any"] },
      "pattern": { "type": "string", "maxLength": 500 }, "caseSensitive": { "type": "boolean" } } } } } },
    "email": { "type": "object", "properties": { "sinceDays": { "type": "integer", "minimum": 1, "maximum": 90 },
      "folders": { "type": "array", "maxItems": 10, "items": { "type": "string", "maxLength": 200 } },
      "me": { "type": "array", "maxItems": 10, "items": { "type": "string" } }, "allowRemoteImages": { "type": "boolean" } } },
    "messages": { "type": "object", "properties": { "lastN": { "type": "integer", "minimum": 1, "maximum": 50 },
      "batch": { "type": "boolean" }, "concurrency": { "type": "integer", "minimum": 1, "maximum": 6 },
      "perConversationSeconds": { "type": "integer", "minimum": 5, "maximum": 120 },
      "maxWatched": { "type": "integer", "minimum": 1, "maximum": 200 }, "openUrlLabel": { "type": "string", "maxLength": 24 },
      "me": { "type": "object", "properties": { "id": { "type": "string", "maxLength": 256 }, "name": { "type": "string", "maxLength": 256 } } } } },
    "trust": { "type": "object", "properties": { "approvedAt": { "type": "string" }, "fingerprint": { "type": "string" }, "by": { "type": "string" } } }
  },
  "allOf": [
    { "if": { "properties": { "source": { "const": "cli" } } }, "then": { "required": ["cli"] } },
    { "if": { "properties": { "source": { "const": "web" } } }, "then": { "required": ["web"] } },
    { "if": { "properties": { "kind": { "const": "list" }, "source": { "const": "web" } } },
      "then": { "properties": { "web": { "required": ["url", "format"] } } } },
    { "if": { "properties": { "kind": { "const": "list" } } }, "then": { "properties": { "cacheDays": { "const": 0 } } } },
    { "if": { "properties": { "kind": { "const": "email" }, "source": { "const": "web" } } },
      "then": { "required": ["verbs"], "properties": { "web": { "required": ["baseUrl"] },
        "verbs": { "required": ["list", "get"], "properties": {
          "list": { "required": ["request"] }, "get": { "required": ["request"] } } } } } },
    { "if": { "properties": { "kind": { "const": "messages" }, "source": { "const": "web" } } },
      "then": { "required": ["verbs"], "properties": { "web": { "required": ["baseUrl"] },
        "verbs": { "required": ["conversations", "messages"], "properties": {
          "conversations": { "required": ["request"] }, "messages": { "required": ["request"] } } } } } }
  ],
  "$defs": {
    "argElem": { "oneOf": [ { "type": "string", "maxLength": 4096 }, { "type": "array", "minItems": 1, "items": { "type": "string", "maxLength": 4096 } } ] },
    "cli": { "type": "object", "required": ["command"], "properties": {
      "command": { "type": "string", "minLength": 1, "maxLength": 1024 },
      "args": { "type": "array", "maxItems": 64, "items": { "$ref": "#/$defs/argElem" } },
      "cwd": { "type": "string" }, "env": { "type": "object", "maxProperties": 32, "additionalProperties": { "type": "string", "maxLength": 4096 } },
      "verbStyle": { "enum": ["subcommand", "none"] }, "output": { "enum": ["strict", "lenient"] },
      "rowsPath": { "type": "string" }, "skill": { "type": "string" } } },
    "web": { "type": "object", "properties": {
      "url": { "type": "string", "pattern": "^https?://", "maxLength": 4096 },
      "baseUrl": { "type": "string", "pattern": "^https?://.*/$", "maxLength": 4096 }, "method": { "enum": ["GET", "POST"] },
      "headers": { "type": "object", "maxProperties": 32, "additionalProperties": { "type": "string" } },
      "body": { "type": "string", "maxLength": 65536 }, "contentType": { "type": "string" },
      "auth": { "enum": ["none", "header", "browser"] }, "signInUrl": { "type": "string" },
      "format": { "enum": ["json", "csv", "html-table", "html-links"] }, "rowsPath": { "type": "string" },
      "csv": { "type": "object" }, "table": { "type": "object" }, "links": { "type": "object" },
      "pagination": { "type": "object", "properties": { "mode": { "enum": ["none", "nextLink", "page", "offset", "cursor"] },
        "nextPath": { "type": "string" }, "start": { "type": "integer" }, "pageSize": { "type": "integer", "minimum": 1, "maximum": 500 },
        "cursorPath": { "type": "string" }, "maxPages": { "type": "integer", "minimum": 1, "maximum": 50 } } },
      "minIntervalMs": { "type": "integer", "minimum": 0, "maximum": 10000 } } },
    "verb": { "type": "object", "properties": { "args": { "type": "array", "items": { "$ref": "#/$defs/argElem" } },
      "url": { "type": "string" }, "request": { "$ref": "#/$defs/request" },
      "budgetSeconds": { "type": "integer", "minimum": 5, "maximum": 600 },
      "cacheSeconds": { "type": "integer", "minimum": 0, "maximum": 86400 }, "maxPages": { "type": "integer", "minimum": 1, "maximum": 50 },
      "serverQuery": { "type": "boolean" } } },
    "request": { "type": "object", "required": ["url"], "properties": {
      "url": { "type": "string", "minLength": 1, "maxLength": 4096 }, "method": { "enum": ["GET", "POST"] },
      "headers": { "type": "object", "maxProperties": 32, "additionalProperties": { "type": "string" } },
      "body": { "type": "string", "maxLength": 65536 }, "contentType": { "type": "string" },
      "response": { "enum": ["json", "binary", "json-base64"] },
      "rowsPath": { "type": "string" }, "objectPath": { "type": "string" }, "dataPath": { "type": "string" },
      "docMap": { "type": "object", "additionalProperties": { "$ref": "#/$defs/selector" } },
      "map": { "type": "object", "additionalProperties": { "$ref": "#/$defs/selector" } },
      "pagination": { "$ref": "#/$defs/web/properties/pagination" },
      "sinceFormat": { "enum": ["iso", "iso-date", "epoch-s", "epoch-ms"] },
      "maxBytes": { "type": "integer", "minimum": 1, "maximum": 52428800 } } },
    "selector": { "oneOf": [ { "type": "string" }, { "type": "object", "required": ["path"], "properties": {
      "path": { "type": "string" }, "type": { "enum": ["string", "number", "boolean", "time", "url"] }, "format": { "type": "string" },
      "map": { "type": "object" }, "default": {}, "join": { "type": "string" }, "truth": { "type": "array", "items": { "type": "string" } },
      "items": { "type": "object", "additionalProperties": { "$ref": "#/$defs/selector" } },
      "when": { "type": "object", "required": ["path", "equals"], "properties": { "path": { "type": "string" },
        "equals": { "type": "array", "minItems": 1, "items": { "type": "string" } } } } } } ] },
    "filter": { "type": "object", "required": ["field"], "properties": { "field": { "type": "string" }, "label": { "type": "string", "maxLength": 24 },
      "values": { "type": "array", "maxItems": 20, "items": { "type": "string" } }, "labels": { "type": "object" },
      "mode": { "enum": ["include", "exclude"] }, "default": { "type": "array", "items": { "type": "string" } }, "match": { "enum": ["exact", "prefix"] } } }
  }
}
```

## Appendix B. Changes from the CCMC 2.5.1 reference behaviour

| CCMC 2.5.1 | Simple Harness |
|---|---|
| Fixed connectors (Outlook email via COM, Teams via Power Automate, Jira, memory tasks / plans) with vendor code in `providers\*.py` | Generic hooks: email / messages / list (web, cli). Only Git repos and My items stay built-in. |
| Provider protocol `"<python>" providers\<name>.py <verb>` with `CCMC_*` env (mail folders, noise, internal domains, Jira projects) | Any executable, argv templates, `SH_*` env (§3.1.3), secrets as `SH_SECRET_<NAME>` |
| Budgets: backend 85 / 120 / 600 s, UI 90 / 240 s | One `budgetSeconds` (default 90, ≤ 600) for backend and UI (+5 s transport grace) |
| `taskkill /T /F` at the budget | Job object (kill-on-close) per call |
| Skill-list connector (`python -m <pkg> <verb> --json`, ≤ 1000 rows) | §4.4 CLI list (skills are one way to build it), ≤ 500 rows |
| Web page connector (hidden WebView2 + extract) | §4.3 with `auth: browser`, `html-table` / `html-links` |
| Email "Processed" derived from Jira / memory, manual triage with Jira key, DL "via" logic, `internalDomains`, built-in noise classes | Local triage ledger with neutral labels; CC'd from `me` addresses; noise = user regex rules |
| Teams photos / directory from the teams skill | `photo` / `directory` verbs |
| `[✉ subject](mail:EntryID)` citations | `[<title>](item:<typeId>/<itemId>)` |
| Tracked badge / work-item tracking instruction (memory) | Removed |
| Missing package → "Install missing packages" (kit deps.py) | Copy install command / Open a terminal (never auto-installs) |
| No approval step for providers (shipped with the app) | Trust fingerprint; imported or edited execution fields need review |
| My items: no timer, Other budget 240 s UI | My items lists: `refreshMinutes: 0`, same single budget |

## Appendix C. Open questions

Decided 2026-12-08 (former C1-C4; the body of this document states the decided behaviour):

1. ~~Should `email` / `messages` also accept `source: web`?~~ **Decided: yes.** Every kind accepts `web`; web email and
   web messaging declare one HTTP request per verb (§3.2.8), with the same auth options and runtime rules.
2. ~~Should a per-type "notify on new items" be added?~~ **Decided: yes.** `notify` (`off` / `unread` / `all`, default
   `unread` for email and messages, `off` for lists) and `notifyFilter`; one Windows toast per type per read, a 5 min
   rate limit, a master switch in Settings ▸ General ▸ Notifications and an Attention Center **New work items** group
   (§6.14, §7.7).
3. ~~Should `get` results for email be cached on disk?~~ **Decided: yes**, for email bodies and conversation messages:
   the DPAPI-encrypted work cache (§6.8.2), `cacheDays` 30 / `cacheMaxMB` 200 by default.
4. ~~Is a 50-conversation default watch cap right?~~ **Decided: yes**, `maxWatched` 50 (range 1-200).

Still open:

5. `auth: browser` for `json` / `csv` uses an in-page `fetch`; some sites block cross-path fetches by CSP or need a
   specific landing page. `signInUrl` covers the landing page; a per-type "fetch from page" URL may be needed.
