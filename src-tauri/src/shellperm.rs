//! Fail-closed PowerShell command permissions parser & decision engine (`03-ARCHITECTURE.md §5`, `PRM-01..11`).
//!
//! Splits commands outside quotes on `;`, `\n`, `\r`, `&&`, `||`, `|`, checks deny rules,
//! hidden-command patterns, PowerShell provider/location/writer/native-arg holds, git global
//! options & builtins, package-runner subcommands, and `NEVER_ALWAYS` (~160 entries).

use serde_json::Value;
use std::collections::HashSet;

/// Exact 34 read-only command names (`03 §5.4`, verbatim, pinned by tests).
pub const CLASSIC_READ_ONLY: &[&str] = &[
    "Get-ChildItem",
    "Get-Content",
    "Get-Item",
    "Get-ItemProperty",
    "Get-Location",
    "Get-Date",
    "Get-Process",
    "Get-Service",
    "Get-Command",
    "Get-Help",
    "Get-Member",
    "Get-Module",
    "Get-FileHash",
    "Get-Acl",
    "Get-CimInstance",
    "Get-ComputerInfo",
    "Get-HotFix",
    "Get-WinEvent",
    "Get-PSDrive",
    "Get-Variable",
    "Get-Alias",
    "Get-Culture",
    "Get-TimeZone",
    "Get-Volume",
    "Get-NetIPAddress",
    "Get-NetAdapter",
    "Test-Path",
    "Select-String",
    "cd",
    "Set-Location",
    "ls",
    "dir",
    "cat",
    "type",
];

pub const CLASSIC_GIT_DENY: &[&str] = &[
    "git -c",
    "git config",
    "git --exec-path",
    "git --attr-source",
    "git --config-env",
];

pub const CLASSIC_GIT_GLOBAL_DENY: &[&str] = &[
    "git -C",
    "git -P",
    "git -p",
    "git --git-dir",
    "git --work-tree",
    "git --namespace",
    "git --bare",
    "git --no-pager",
    "git --paginate",
    "git --no-replace-objects",
    "git --no-lazy-fetch",
    "git --no-optional-locks",
    "git --no-advice",
    "git --literal-pathspecs",
    "git --glob-pathspecs",
    "git --noglob-pathspecs",
    "git --icase-pathspecs",
    "git --super-prefix",
    "git --list-cmds",
    "git -",
];

const PROVIDER_DRIVES: &[&str] = &["function", "alias", "env", "variable"];

const PROVIDER_WRITERS: &[&str] = &[
    "set-content",
    "sc",
    "add-content",
    "ac",
    "new-item",
    "ni",
    "copy-item",
    "cp",
    "cpi",
    "copy",
    "move-item",
    "mv",
    "mi",
    "move",
    "remove-item",
    "rm",
    "ri",
    "del",
    "erase",
    "rd",
    "rmdir",
    "out-file",
    "set-item",
    "si",
    "set-itemproperty",
    "sp",
    "new-itemproperty",
    "clear-content",
    "clc",
    "clear-item",
    "cli",
    "rename-item",
    "rni",
    "ren",
    "tee-object",
    "tee",
];

const LOCATION_CHANGERS: &[&str] = &[
    "cd",
    "chdir",
    "sl",
    "set-location",
    "pushd",
    "push-location",
    "popd",
    "pop-location",
];

const CMDLET_ALIASES: &[&str] = &[
    "cd", "ls", "dir", "cat", "type", "sl", "chdir", "pushd", "popd", "gc", "gci", "sls", "gi",
    "gl",
];

const RUN_EXTENSIONS: &[&str] = &[
    ".com", ".exe", ".bat", ".cmd", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".msc", ".ps1",
    ".py", ".pyw", ".cpl",
];

/// Complete git builtin subcommands permitted under `git_read` (excludes `config`, `filter-branch`, aliases).
pub const GIT_BUILTINS: &[&str] = &[
    "add",
    "am",
    "annotate",
    "apply",
    "archive",
    "backfill",
    "bisect",
    "blame",
    "branch",
    "bugreport",
    "bundle",
    "cat-file",
    "check-attr",
    "check-ignore",
    "check-mailmap",
    "check-ref-format",
    "checkout",
    "checkout-index",
    "cherry",
    "cherry-pick",
    "clean",
    "clone",
    "column",
    "commit",
    "commit-graph",
    "commit-tree",
    "count-objects",
    "describe",
    "diagnose",
    "diff",
    "diff-files",
    "diff-index",
    "diff-tree",
    "difftool",
    "fast-export",
    "fast-import",
    "fetch",
    "fmt-merge-msg",
    "for-each-ref",
    "for-each-repo",
    "format-patch",
    "fsck",
    "gc",
    "grep",
    "hash-object",
    "help",
    "hook",
    "index-pack",
    "init",
    "interpret-trailers",
    "log",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "mailinfo",
    "mailsplit",
    "maintenance",
    "merge",
    "merge-base",
    "merge-file",
    "merge-index",
    "merge-one-file",
    "merge-tree",
    "mergetool",
    "mktag",
    "mktree",
    "multi-pack-index",
    "mv",
    "name-rev",
    "notes",
    "pack-objects",
    "pack-redundant",
    "pack-refs",
    "patch-id",
    "prune",
    "prune-packed",
    "pull",
    "push",
    "range-diff",
    "read-tree",
    "rebase",
    "reflog",
    "remote",
    "repack",
    "replace",
    "replay",
    "request-pull",
    "rerere",
    "reset",
    "restore",
    "rev-list",
    "rev-parse",
    "revert",
    "rm",
    "shortlog",
    "show",
    "show-branch",
    "show-index",
    "show-ref",
    "sparse-checkout",
    "stage",
    "stash",
    "status",
    "stripspace",
    "submodule",
    "switch",
    "symbolic-ref",
    "tag",
    "unpack-file",
    "unpack-objects",
    "update-index",
    "update-ref",
    "update-server-info",
    "var",
    "verify-commit",
    "verify-pack",
    "verify-tag",
    "version",
    "whatchanged",
    "worktree",
    "write-tree",
];

/// Never-saveable prefixes (~165 names across shells/hosts, PS runners/definers,
/// interpreters/script hosts, system/download tools).
pub const NEVER_ALWAYS: &[&str] = &[
    // Shells & command hosts
    "pwsh",
    "powershell",
    "powershell_ise",
    "cmd",
    "command",
    "bash",
    "sh",
    "dash",
    "zsh",
    "fish",
    "ksh",
    "csh",
    "tcsh",
    "ash",
    "wsl",
    "wslg",
    "ssh",
    "scp",
    "sftp",
    "plink",
    "putty",
    "env",
    "start",
    "runas",
    "psexec",
    "psexec64",
    "sudo",
    "gsudo",
    "su",
    "doas",
    "nohup",
    "xargs",
    "timeout",
    "wt",
    "conhost",
    "openconsole",
    "explorer",
    "wmic",
    "forfiles",
    "pcalua",
    "syncappvpublishingserver",
    "mavinject",
    // PowerShell runners, script-block evaluators & command definers
    "iex",
    "invoke-expression",
    "icm",
    "invoke-command",
    "saps",
    "start-process",
    "sajb",
    "start-job",
    "start-threadjob",
    "ii",
    "invoke-item",
    "foreach-object",
    "foreach",
    "%",
    "where-object",
    "where",
    "?",
    "invoke-wmimethod",
    "iwmi",
    "invoke-cimmethod",
    "icim",
    "enter-pssession",
    "etsn",
    "new-pssession",
    "nsn",
    "invoke-webrequest",
    "iwr",
    "invoke-restmethod",
    "irm",
    "import-module",
    "ipmo",
    "import-alias",
    "ipal",
    "set-alias",
    "sal",
    "new-alias",
    "nal",
    "set-item",
    "si",
    "new-item",
    "ni",
    "set-content",
    "sc",
    "add-content",
    "ac",
    "out-file",
    "set-variable",
    "sv",
    "new-variable",
    "nv",
    "add-type",
    "update-formatdata",
    "update-typedata",
    "register-engineevent",
    "register-objectevent",
    "register-wmievent",
    "register-scheduledjob",
    "register-scheduledtask",
    "set-executionpolicy",
    "enable-psremoting",
    "new-object",
    "new-module",
    // Interpreters, script hosts & build executors
    "python",
    "pythonw",
    "py",
    "ipython",
    "node",
    "nodejs",
    "deno",
    "bun",
    "npx",
    "pnpx",
    "bunx",
    "perl",
    "ruby",
    "irb",
    "php",
    "lua",
    "luajit",
    "awk",
    "gawk",
    "sed",
    "tclsh",
    "wish",
    "rscript",
    "julia",
    "java",
    "javaw",
    "jshell",
    "groovy",
    "scala",
    "kotlin",
    "csi",
    "fsi",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "regsvr32",
    "msiexec",
    "msbuild",
    "installutil",
    "regasm",
    "regsvcs",
    "csc",
    "vbc",
    "jsc",
    "ilasm",
    "cmstp",
    "odbcconf",
    "control",
    "hh",
    "infdefaultinstall",
    // System admin, scheduled tasks, registry, credential & download tools
    "schtasks",
    "at",
    "reg",
    "regedit",
    "regedt32",
    "sc.exe",
    "net",
    "net1",
    "netsh",
    "icacls",
    "cacls",
    "takeown",
    "bcdedit",
    "vssadmin",
    "wbadmin",
    "diskpart",
    "format",
    "cipher",
    "certutil",
    "certreq",
    "bitsadmin",
    "curl",
    "wget",
    "aria2c",
    "ftp",
    "tftp",
    "winget",
    "choco",
    "chocolatey",
    "scoop",
    "pipx",
    "uvx",
    "docker",
    "podman",
    "kubectl",
    "helm",
    "terraform",
    "ansible",
    "agy",
    "copilot",
    "claude",
    "codex",
    "gh",
];

const RUNNER_NAMES: &[&str] = &[
    "npm", "pnpm", "yarn", "cargo", "go", "dotnet", "gradle", "gradlew", "mvn", "mvnw", "make",
    "nmake", "cmake", "pip", "pip3", "uv", "poetry", "conda", "mamba", "pipenv", "hatch", "bundle",
    "composer",
];

const RUNS_HIDDEN_TOKENS: &[&str] = &[
    "iex",
    "invoke-expression",
    "invoke-command",
    "icm",
    "start-process",
    "saps",
    "start-job",
    "start-threadjob",
    "frombase64string",
    "-join",
    "invokescript",
    "newscriptblock",
    "scriptblock",
    "invokecommand",
    "[char]",
    "[scriptblock]",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellRule {
    pub words: Vec<String>,
    pub wildcard: bool,
}

impl ShellRule {
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (body, wildcard) = if let Some(prefix) = trimmed.strip_suffix(":*") {
            (prefix.trim(), true)
        } else {
            (trimmed, false)
        };
        let words: Vec<String> = body.split_whitespace().map(|w| w.to_string()).collect();
        if words.is_empty() {
            return None;
        }
        Some(Self { words, wildcard })
    }
}

#[derive(Debug, Clone, Default)]
pub struct ShellRules {
    pub allow: Vec<ShellRule>,
    pub deny: Vec<ShellRule>,
    pub deny_all: bool,
    pub asks: bool,
}

impl ShellRules {
    pub fn is_empty(&self) -> bool {
        self.allow.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Denied(String),
    Ask {
        suggest: Option<String>,
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow(String),
    Reject(String),
    Ask {
        suggest: Option<String>,
        why: String,
    },
}

#[derive(Debug, Clone)]
pub struct AcpArgSplit {
    pub passthrough: Vec<String>,
    pub rules: ShellRules,
    pub allow_all: bool,
    pub shell_denied: bool,
}

/// Split policy flags for ACP (`03 §5.2`): strips `--allow-tool=shell(...)` into Simple Harness
/// allow rules so `;` compounds cannot slip past the CLI. Keeps `--deny-tool=shell(...)` both
/// on the command line and in `rules.deny`.
pub fn acp_args(flags: &[String], saved_prefixes: &[String], with_ask_bridge: bool) -> AcpArgSplit {
    let mut allow_all = false;
    let mut shell_denied = false;
    let mut passthrough = Vec::new();
    let mut rules = ShellRules::default();

    for f in flags {
        if f == "--allow-all" || f == "--yolo" || f == "--dangerously-skip-permissions" {
            allow_all = true;
            passthrough.push(f.clone());
            continue;
        }
        if f == "--deny-tool=shell" || f == "--deny-tool=powershell" {
            shell_denied = true;
            rules.deny_all = true;
            passthrough.push(f.clone());
            continue;
        }
        if let Some(inner) = f
            .strip_prefix("--allow-tool=shell(")
            .and_then(|s| s.strip_suffix(')'))
        {
            if let Some(r) = ShellRule::parse(inner) {
                rules.allow.push(r);
            }
            continue;
        }
        if let Some(inner) = f
            .strip_prefix("--deny-tool=shell(")
            .and_then(|s| s.strip_suffix(')'))
        {
            if let Some(r) = ShellRule::parse(inner) {
                rules.deny.push(r);
            }
            passthrough.push(f.clone());
            continue;
        }
        passthrough.push(f.clone());
    }

    if allow_all {
        if with_ask_bridge {
            passthrough.push("--allow-tool=shell(harness-ask:*)".to_string());
        }
        return AcpArgSplit {
            passthrough,
            rules: ShellRules::default(),
            allow_all: true,
            shell_denied: false,
        };
    }

    if shell_denied {
        return AcpArgSplit {
            passthrough,
            rules: ShellRules {
                allow: Vec::new(),
                deny: rules.deny,
                deny_all: true,
                asks: false,
            },
            allow_all: false,
            shell_denied: true,
        };
    }

    // Scoped policy on ACP: asks enabled, saved prefixes + harness-ask always allowed.
    rules.asks = true;
    for p in saved_prefixes {
        if let Ok(canon) = parse_prefix(p) {
            if let Some(r) = ShellRule::parse(&format!("{canon}:*")) {
                rules.allow.push(r);
            }
        }
    }
    if with_ask_bridge {
        if let Some(r) = ShellRule::parse("harness-ask:*") {
            rules.allow.push(r);
        }
    }

    AcpArgSplit {
        passthrough,
        rules,
        allow_all: false,
        shell_denied: false,
    }
}

/// Build Classic `-p` Scoped flags (`PRM-10`): adds read-only + saved prefixes and all git denies.
pub fn classic_scoped_flags(base: &[String], saved_prefixes: &[String]) -> Vec<String> {
    let mut out = base.to_vec();
    for ro in CLASSIC_READ_ONLY {
        out.push(format!("--allow-tool=shell({ro}:*)"));
    }
    for p in saved_prefixes {
        if let Ok(canon) = parse_prefix(p) {
            let first = canon.split_whitespace().next().unwrap_or("").to_lowercase();
            if !PROVIDER_WRITERS.contains(&first.as_str())
                && !RUNNER_NAMES.contains(&first.as_str())
            {
                out.push(format!("--allow-tool=shell({canon}:*)"));
            }
        }
    }
    for gd in CLASSIC_GIT_DENY {
        out.push(format!("--deny-tool=shell({gd})"));
    }
    for ggd in CLASSIC_GIT_GLOBAL_DENY {
        out.push(format!("--deny-tool=shell({ggd})"));
    }
    out
}

/// Normalize a command name by stripping repeated Windows run extensions.
pub fn base_name(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    loop {
        let mut stripped = false;
        for ext in RUN_EXTENSIONS {
            if s.ends_with(ext) && s.len() > ext.len() {
                s.truncate(s.len() - ext.len());
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    s
}

/// Check if a command name matches `NEVER_ALWAYS` (tolerating extensions & version suffixes like `python3.13`, `npx.cmd`).
pub fn is_never_always(raw: &str) -> bool {
    let b = base_name(raw);
    if b.is_empty() {
        return true;
    }
    if NEVER_ALWAYS.iter().any(|n| *n == b || base_name(n) == b) {
        return true;
    }
    // Strip trailing digits/dots version suffix (e.g. python3.13 -> python, node20 -> node)
    let stripped = b.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if !stripped.is_empty() && stripped != b {
        if NEVER_ALWAYS.iter().any(|n| *n == stripped) {
            return true;
        }
    }
    false
}

/// Validate a savable always-allow prefix (`03 §5.4`).
pub fn parse_prefix(raw: &str) -> Result<String, String> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    if words.is_empty() || words.len() > 4 {
        return Err("Prefix must be 1 to 4 words.".to_string());
    }
    for (idx, w) in words.iter().enumerate() {
        if !w
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(format!("Unsupported character in prefix word '{w}'."));
        }
        if idx == 0 {
            if !w.chars().next().map(|c| c.is_ascii_alphanumeric()).unwrap_or(false) {
                return Err("First word must start with a letter or digit.".to_string());
            }
            if is_never_always(w) {
                return Err(format!("'{w}' cannot be saved as always-allowed."));
            }
            // No file/version dot other than `.exe`
            let low = w.to_ascii_lowercase();
            let without_exe = low.strip_suffix(".exe").unwrap_or(&low);
            if without_exe.contains('.') {
                return Err(format!("'{w}' contains a file or version dot."));
            }
        }
    }
    let first_low = base_name(words[0]);
    if RUNNER_NAMES.contains(&first_low.as_str()) {
        if words.len() < 2 {
            return Err(format!(
                "Runner '{first_low}' prefix must name a subcommand or script."
            ));
        }
        if matches!(words[1].to_ascii_lowercase().as_str(), "run" | "exec" | "x") && words.len() < 3
        {
            return Err(format!(
                "'{first_low} {}' must name the specific script or program.",
                words[1]
            ));
        }
    }
    Ok(words.join(" "))
}

/// Validate a prefix against both `parse_prefix` and active deny rules.
pub fn check_prefix(raw: &str, deny_rules: &[ShellRule]) -> Result<String, String> {
    let canon = parse_prefix(raw)?;
    let parts: Vec<(String, bool)> = canon
        .split_whitespace()
        .map(|w| (w.to_string(), false))
        .collect();
    if denied_by(&parts, deny_rules).is_some() {
        return Err(format!("'{canon}' is always denied."));
    }
    Ok(canon)
}

/// Fail-closed command splitter (`03 §5.3`).
pub fn split_command(cmd: &str) -> Result<Vec<String>, String> {
    // Reject forbidden Unicode / control / stop-parsing characters upfront
    for ch in cmd.chars() {
        if matches!(
            ch,
            '\u{2018}'..='\u{201E}' | '\u{0085}' | '\u{2028}' | '\u{2029}'
        ) {
            return Err("Typographic quote or Unicode line separator cannot be checked safely.".to_string());
        }
        if ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t' {
            return Err("Control character in command cannot be checked safely.".to_string());
        }
    }

    let chars: Vec<char> = cmd.chars().collect();
    let len = chars.len();
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;

    while i < len {
        let ch = chars[i];
        if in_single {
            cur.push(ch);
            if ch == '\'' {
                if i + 1 < len && chars[i + 1] == '\'' {
                    cur.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if ch == '`' {
                if i + 1 >= len {
                    return Err("Trailing backtick inside double quotes.".to_string());
                }
                let next = chars[i + 1];
                if !matches!(next, 'n' | 'r' | 't' | '"' | '`' | '$' | '\'') {
                    return Err(format!("Unsupported backtick escape '`{next}' inside quotes."));
                }
                cur.push(ch);
                cur.push(next);
                i += 2;
                continue;
            }
            if ch == '$' && i + 1 < len && chars[i + 1] == '(' {
                return Err("Subexpression '$(' inside quotes cannot be checked safely.".to_string());
            }
            cur.push(ch);
            if ch == '"' {
                if i + 1 < len && chars[i + 1] == '"' {
                    cur.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                in_double = false;
            }
            i += 1;
            continue;
        }

        // Outside quotes
        match ch {
            '\'' => {
                in_single = true;
                cur.push(ch);
                i += 1;
            }
            '"' => {
                in_double = true;
                cur.push(ch);
                i += 1;
            }
            '`' => return Err("Backtick outside quotes cannot be checked safely.".to_string()),
            '(' | ')' => return Err("Parentheses/subexpression cannot be checked safely.".to_string()),
            '{' | '}' => return Err("Script block braces cannot be checked safely.".to_string()),
            '<' => return Err("Input redirection '<' cannot be checked safely.".to_string()),
            '#' => return Err("Unquoted comment '#' cannot be checked safely.".to_string()),
            ';' | '\n' | '\r' => {
                let t = cur.trim();
                if !t.is_empty() {
                    parts.push(t.to_string());
                }
                cur.clear();
                i += 1;
            }
            '|' => {
                let t = cur.trim();
                if !t.is_empty() {
                    parts.push(t.to_string());
                }
                cur.clear();
                if i + 1 < len && chars[i + 1] == '|' {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            '&' => {
                if i + 1 < len && chars[i + 1] == '&' {
                    let t = cur.trim();
                    if !t.is_empty() {
                        parts.push(t.to_string());
                    }
                    cur.clear();
                    i += 2;
                } else if i > 0
                    && chars[i - 1] == '>'
                    && i + 1 < len
                    && chars[i + 1].is_ascii_digit()
                {
                    // Stream merge like 2>&1
                    cur.push(ch);
                    i += 1;
                } else {
                    return Err("Call/background operator '&' cannot be checked safely.".to_string());
                }
            }
            '-' | '\u{2013}' | '\u{2014}' => {
                // Stop-parsing `--%` (also en/em dash variants)
                if i + 2 < len
                    && matches!(chars[i + 1], '-' | '\u{2013}' | '\u{2014}')
                    && chars[i + 2] == '%'
                {
                    return Err("Stop-parsing token '--%' cannot be checked safely.".to_string());
                }
                cur.push(ch);
                i += 1;
            }
            _ => {
                cur.push(ch);
                i += 1;
            }
        }
    }

    if in_single || in_double {
        return Err("Unclosed quote in command.".to_string());
    }
    let t = cur.trim();
    if !t.is_empty() {
        parts.push(t.to_string());
    }
    Ok(parts)
}

/// Tokenize a single command part into `(unquoted_word, was_quoted)` pairs using PowerShell quoting.
pub fn words(part: &str) -> Result<Vec<(String, bool)>, String> {
    let chars: Vec<char> = part.chars().collect();
    let len = chars.len();
    let mut out = Vec::new();
    let mut i = 0;

    while i < len {
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let mut word = String::new();
        let mut quoted = false;
        while i < len && !chars[i].is_whitespace() {
            let ch = chars[i];
            if ch == '\'' {
                quoted = true;
                i += 1;
                while i < len {
                    if chars[i] == '\'' {
                        if i + 1 < len && chars[i + 1] == '\'' {
                            word.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        word.push(chars[i]);
                        i += 1;
                    }
                }
            } else if ch == '"' {
                quoted = true;
                i += 1;
                while i < len {
                    if chars[i] == '`' && i + 1 < len {
                        let next = chars[i + 1];
                        match next {
                            'n' => word.push('\n'),
                            'r' => word.push('\r'),
                            't' => word.push('\t'),
                            '"' => word.push('"'),
                            '`' => word.push('`'),
                            '$' => word.push('$'),
                            '\'' => word.push('\''),
                            _ => return Err(format!("Unsupported backtick escape '`{next}'.")),
                        }
                        i += 2;
                    } else if chars[i] == '"' {
                        if i + 1 < len && chars[i + 1] == '"' {
                            word.push('"');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        word.push(chars[i]);
                        i += 1;
                    }
                }
            } else {
                word.push(ch);
                i += 1;
            }
        }
        out.push((word, quoted));
    }
    Ok(out)
}

/// Extract plain lower-cased command name without `.exe` (`None` if quoted/empty/non-plain).
pub fn command_name(ws: &[(String, bool)]) -> Option<String> {
    let (w, quoted) = ws.first()?;
    if *quoted || w.is_empty() {
        return None;
    }
    if !w
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return None;
    }
    let low = w.to_ascii_lowercase();
    Some(low.strip_suffix(".exe").unwrap_or(&low).to_string())
}

/// Detect variable / splat expansion outside single quotes (`$null`, `$true`, `$false` excepted).
pub fn expands(part: &str) -> bool {
    let chars: Vec<char> = part.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;

    while i < len {
        let ch = chars[i];
        if in_single {
            if ch == '\'' {
                if i + 1 < len && chars[i + 1] == '\'' {
                    i += 2;
                    continue;
                }
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double && ch == '`' && i + 1 < len {
            i += 2;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = true;
            i += 1;
            continue;
        }
        if ch == '"' {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if ch == '$' && i + 1 < len {
            let next = chars[i + 1];
            if next == '{' || next == '?' || next == '$' || next == '^' {
                return true;
            }
            if next.is_ascii_alphabetic() || next == '_' {
                let mut j = i + 1;
                while j < len
                    && (chars[j].is_ascii_alphanumeric() || chars[j] == '_' || chars[j] == ':')
                {
                    j += 1;
                }
                let name: String = chars[i + 1..j].iter().collect();
                let low = name.to_ascii_lowercase();
                if low != "null" && low != "true" && low != "false" {
                    return true;
                }
            }
        }
        if !in_double && ch == '@' && i + 1 < len && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            // Splatting `@args`
            if i == 0 || chars[i - 1].is_whitespace() {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Detect unquoted output redirection `>` (except stream merges `>&N` and `> $null`).
pub fn redirects(part: &str) -> bool {
    let chars: Vec<char> = part.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;

    while i < len {
        let ch = chars[i];
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if ch == '`' && i + 1 < len {
                i += 2;
                continue;
            }
            if ch == '"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        if ch == '\'' {
            in_single = true;
        } else if ch == '"' {
            in_double = true;
        } else if ch == '>' {
            // Allow `>&1` / `2>&1`
            if i + 2 < len && chars[i + 1] == '&' && chars[i + 2].is_ascii_digit() {
                i += 3;
                continue;
            }
            // Skip `>>`
            let mut j = i + 1;
            if j < len && chars[j] == '>' {
                j += 1;
            }
            while j < len && chars[j].is_whitespace() {
                j += 1;
            }
            let rest: String = chars[j..].iter().collect();
            let first_tok = rest.split_whitespace().next().unwrap_or("");
            if first_tok.eq_ignore_ascii_case("$null") {
                i = j + first_tok.len();
                continue;
            }
            return true;
        }
        i += 1;
    }
    false
}

/// Normalize tokens for hidden-deny matching (`03 §5.3`).
fn deny_tokens(raw: &str) -> Vec<String> {
    let cleaned: String = raw
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !matches!(c, '`' | '\'' | '"' | '+' | '^'))
        .collect();
    cleaned
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'))
        .filter(|t| !t.is_empty())
        .map(|t| t.strip_suffix(".exe").unwrap_or(t).to_string())
        .collect()
}

/// Detect hidden command invocation or obfuscation (`03 §5.3`).
pub fn hides_deny(raw: &str, deny_rules: &[ShellRule]) -> bool {
    if deny_rules.is_empty() {
        return false;
    }
    let low = raw.to_ascii_lowercase();
    if low.contains(" -f ") && low.contains('{') {
        return true;
    }
    // Call operator or dot-sourcing
    let trimmed = low.trim_start();
    if trimmed.starts_with('&')
        || trimmed.starts_with(". $")
        || trimmed.starts_with(". (")
        || trimmed.starts_with(". \"")
        || trimmed.starts_with(". '")
        || trimmed.starts_with(". {")
    {
        return true;
    }
    for tok in RUNS_HIDDEN_TOKENS {
        if low.contains(tok) {
            return true;
        }
    }
    // Any >=2-char prefix of `-encodedcommand` (e.g. `-ec`, `-enc`, `-encoded`)
    for w in low.split_whitespace() {
        if w.len() >= 3 && "-encodedcommand".starts_with(w) {
            return true;
        }
        if w == "-ec" {
            return true;
        }
    }
    // Check if any deny rule's words appear in order in `deny_tokens(raw)`
    let toks = deny_tokens(raw);
    for rule in deny_rules {
        let mut pos = 0usize;
        let mut matched = true;
        for rw in &rule.words {
            let target = rw.to_ascii_lowercase();
            let target = target.strip_suffix(".exe").unwrap_or(&target);
            if let Some(found) = toks[pos..].iter().position(|t| t == target || base_name(t) == target) {
                pos += found + 1;
            } else {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

/// Check if a parsed part matches any deny rule (`03 §5.4`).
pub fn denied_by<'a>(ws: &[(String, bool)], deny_rules: &'a [ShellRule]) -> Option<&'a ShellRule> {
    let first = ws.first()?.0.as_str();
    let first_low = first.to_ascii_lowercase();
    let first_base = base_name(first);

    for rule in deny_rules {
        let r0 = rule.words.first()?.to_ascii_lowercase();
        let r0_base = base_name(&r0);
        if first_low != r0 && first_base != r0_base {
            continue;
        }
        let mut pos = 1usize;
        let mut ok = true;
        for rw in &rule.words[1..] {
            if let Some(found) = ws[pos..]
                .iter()
                .position(|(w, _)| w.eq_ignore_ascii_case(rw))
            {
                pos += found + 1;
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return Some(rule);
        }
    }
    None
}

/// Check if a parsed part matches an allow rule (longest matching rule).
fn allowed_by<'a>(ws: &[(String, bool)], allow_rules: &'a [ShellRule]) -> Option<&'a ShellRule> {
    let cmd = command_name(ws)?;
    let mut best: Option<&ShellRule> = None;
    for rule in allow_rules {
        let r0 = rule.words.first()?.to_ascii_lowercase();
        let r0_no_exe = r0.strip_suffix(".exe").unwrap_or(&r0);
        if cmd != r0_no_exe {
            continue;
        }
        if !rule.wildcard && ws.len() != rule.words.len() {
            continue;
        }
        if ws.len() < rule.words.len() {
            continue;
        }
        let rest_match = rule.words[1..]
            .iter()
            .zip(ws[1..].iter())
            .all(|(rw, (w, _))| w == rw);
        if rest_match {
            if best.map(|b| rule.words.len() > b.words.len()).unwrap_or(true) {
                best = Some(rule);
            }
        }
    }
    best
}

fn is_cmdlet_exempt(cmd: &str) -> bool {
    let low = cmd.to_ascii_lowercase();
    CMDLET_ALIASES.contains(&low.as_str())
        || CLASSIC_READ_ONLY
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&low))
        || PROVIDER_WRITERS.contains(&low.as_str())
        || LOCATION_CHANGERS.contains(&low.as_str())
}

/// Check if a part is built-in read-only (`03 §5.4`).
pub fn read_only_part(part: &str, ws: &[(String, bool)]) -> bool {
    if redirects(part) {
        return false;
    }
    let Some(cmd) = command_name(ws) else {
        return false;
    };
    if CLASSIC_READ_ONLY
        .iter()
        .any(|c| c.eq_ignore_ascii_case(&cmd))
    {
        return true;
    }
    if cmd == "git" && ws.len() >= 2 {
        let (sub, q) = &ws[1];
        if !*q
            && matches!(sub.as_str(), "status" | "log" | "diff" | "show")
            && !ws[2..]
                .iter()
                .any(|(w, _)| w.starts_with("--output"))
        {
            return true;
        }
    }
    if cmd == "python"
        && ws.len() == 4
        && !ws[1].1
        && ws[1].0 == "-m"
        && !ws[2].1
        && ws[2]
            .0
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        && !ws[3].1
        && ws[3].0 == "--help"
    {
        return true;
    }
    false
}

/// Check provider drive names (`function:`, `alias:`, `env:`, `variable:`, or wildcard drive).
fn mentions_provider_drive(ws: &[(String, bool)], any_two_letter_drive: bool) -> bool {
    for (w, _) in ws {
        let low = w.to_ascii_lowercase();
        if let Some(colon_idx) = low.find(':') {
            let prefix = &low[..colon_idx];
            if prefix.contains('*') || prefix.contains('?') {
                return true;
            }
            if PROVIDER_DRIVES.iter().any(|d| prefix == *d || prefix.ends_with(&format!("::{d}"))) {
                return true;
            }
            if any_two_letter_drive && prefix.len() >= 2 && prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return true;
            }
        }
    }
    false
}

/// Check git subcommand & options safety (`03 §5.3`).
/// Returns `Ok(non_message_words)` or `Err(hold_reason)`.
fn git_read(ws: &[(String, bool)]) -> Result<Vec<String>, String> {
    let mut i = 1usize;
    let mut non_msg = vec!["git".to_string()];

    // Parse global options before subcommand
    while i < ws.len() {
        let (w, _) = &ws[i];
        if !w.starts_with('-') {
            break;
        }
        match w.as_str() {
            "-C" | "--git-dir" | "--work-tree" | "--namespace" => {
                non_msg.push(w.clone());
                if i + 1 >= ws.len() {
                    return Err(format!("git global option '{w}' missing value."));
                }
                non_msg.push(ws[i + 1].0.clone());
                i += 2;
            }
            "--no-pager"
            | "-P"
            | "-p"
            | "--paginate"
            | "--no-replace-objects"
            | "--bare"
            | "--literal-pathspecs"
            | "--glob-pathspecs"
            | "--noglob-pathspecs"
            | "--icase-pathspecs"
            | "--no-optional-locks"
            | "--version"
            | "-v"
            | "--help"
            | "-h" => {
                non_msg.push(w.clone());
                i += 1;
            }
            _ => {
                return Err(format!("git global option '{w}' requires confirmation."));
            }
        }
    }

    if i >= ws.len() {
        return Ok(non_msg);
    }

    let sub = ws[i].0.as_str();
    if !GIT_BUILTINS.contains(&sub) {
        return Err(format!("git subcommand '{sub}' is not a safe builtin."));
    }
    non_msg.push(sub.to_string());
    i += 1;

    let msg_sub = matches!(sub, "commit" | "tag" | "merge" | "notes" | "stash");
    let dangerous_long = [
        "exec",
        "exec-path",
        "upload-pack",
        "receive-pack",
        "extcmd",
        "tool",
        "config",
        "config-env",
        "open-files-in-pager",
    ];

    while i < ws.len() {
        let (w, _) = &ws[i];
        let low = w.to_ascii_lowercase();

        if low.starts_with("alias.") {
            return Err("git alias reference requires confirmation.".to_string());
        }
        if sub == "submodule" && low == "foreach" {
            return Err("git submodule foreach runs arbitrary shell commands.".to_string());
        }
        if sub == "bisect" && low == "run" {
            return Err("git bisect run executes arbitrary commands.".to_string());
        }
        if matches!(sub, "init" | "clone") && low.starts_with("--template") {
            return Err("git --template can install hooks.".to_string());
        }
        if low.starts_with("--") {
            let opt_name = low.trim_start_matches('-').split('=').next().unwrap_or("");
            if opt_name.len() >= 2
                && dangerous_long
                    .iter()
                    .any(|d| d.starts_with(opt_name) || opt_name == *d)
            {
                return Err(format!("git option '{w}' requires confirmation."));
            }
        }
        // Dangerous short run-letters
        if low.starts_with('-') && !low.starts_with("--") && low.len() >= 2 {
            let flags_str = &low[1..];
            if sub == "rebase" && flags_str.contains('x') {
                return Err("git rebase -x executes shell commands.".to_string());
            }
            if sub == "difftool" && (flags_str.contains('x') || flags_str.contains('t')) {
                return Err("git difftool external tool requires confirmation.".to_string());
            }
            if sub == "mergetool" && flags_str.contains('t') {
                return Err("git mergetool external tool requires confirmation.".to_string());
            }
            if sub == "grep" && w[1..].contains('O') {
                return Err("git grep -O opens files in pager.".to_string());
            }
            if matches!(sub, "clone" | "fetch" | "pull" | "ls-remote" | "archive")
                && (flags_str.contains('u') || flags_str.contains('c'))
            {
                return Err(format!("git {sub} '{w}' requires confirmation."));
            }
            if matches!(sub, "merge" | "rebase" | "cherry-pick" | "pull")
                && (w == "-s" || w == "-X")
            {
                return Err(format!("git {sub} strategy option '{w}' requires confirmation."));
            }
        }

        // Message flags: skip scanning message value for deny words
        if msg_sub {
            if matches!(w.as_str(), "-m" | "-F" | "--message" | "--file") {
                non_msg.push(w.clone());
                if i + 1 >= ws.len() {
                    return Err("Ambiguous message flag without value.".to_string());
                }
                i += 2;
                continue;
            }
            if w.starts_with("-m") || w.starts_with("--message=") || w.starts_with("--file=") {
                non_msg.push("-m".to_string());
                i += 1;
                continue;
            }
        } else if w == "-m" {
            // Ambiguous `-m` on non-message subcommands (e.g. `git branch -m` is fine, only skip value on msg_sub)
            non_msg.push(w.clone());
            i += 1;
            continue;
        }

        non_msg.push(w.clone());
        i += 1;
    }

    Ok(non_msg)
}

/// Check runner subcommand safety (`03 §5.3`).
fn runner_hold(cmd: &str, ws: &[(String, bool)]) -> Option<String> {
    if !RUNNER_NAMES.contains(&cmd) {
        return None;
    }
    if ws.len() < 2 {
        return Some(format!("Runner '{cmd}' without subcommand requires confirmation."));
    }
    let sub = ws[1].0.to_ascii_lowercase();
    match cmd {
        "npm" | "pnpm" | "yarn" => {
            if matches!(sub.as_str(), "install" | "i" | "ci") {
                // Bare install only (no extra package arguments)
                let extra_pos = ws[2..].iter().any(|(w, _)| !w.starts_with('-'));
                if extra_pos || ws[2..].iter().any(|(w, _)| w == "--") {
                    return Some(format!("'{cmd} {sub}' with extra arguments requires confirmation."));
                }
            }
            None
        }
        "make" | "nmake" => {
            if ws[1..].iter().any(|(w, _)| w.starts_with('-')) {
                return Some(format!("'{cmd}' options require confirmation."));
            }
            None
        }
        "mvn" | "mvnw" => {
            let safe = ["-q", "--quiet", "-B", "--batch-mode", "-o", "--offline"];
            for (w, _) in &ws[1..] {
                if w.starts_with('-') && !safe.contains(&w.as_str()) {
                    return Some(format!("Maven option '{w}' requires confirmation."));
                }
            }
            None
        }
        "gradle" | "gradlew" => {
            let safe = [
                "--offline",
                "-q",
                "--quiet",
                "--info",
                "--stacktrace",
                "--no-daemon",
                "--parallel",
                "--build-cache",
                "--continue",
            ];
            for (w, _) in &ws[1..] {
                if w.starts_with('-') && !safe.contains(&w.as_str()) && !w.starts_with("--tests=") {
                    return Some(format!("Gradle option '{w}' requires confirmation."));
                }
            }
            None
        }
        _ => None,
    }
}

/// Evaluate a single shell command string against `ShellRules` (`03 §5.4`).
pub fn verdict(rules: &ShellRules, cmd: &str) -> Verdict {
    if rules.deny_all {
        return Verdict::Denied("Shell execution is denied by the Read only policy.".to_string());
    }
    let parts = match split_command(cmd) {
        Ok(p) => p,
        Err(why) => {
            if hides_deny(cmd, &rules.deny) {
                return Verdict::Denied("Command matches or hides a denied command.".to_string());
            }
            return Verdict::Ask {
                suggest: None,
                why: format!("Simple Harness cannot check this command part by part: {why}"),
            };
        }
    };
    if parts.is_empty() {
        return Verdict::Denied("Empty shell command.".to_string());
    }

    let mut first_ask: Option<(Option<String>, String)> = None;
    let mut saw_location_change = false;

    for part in &parts {
        let ws = match words(part) {
            Ok(w) if !w.is_empty() => w,
            Ok(_) => continue,
            Err(why) => {
                if hides_deny(part, &rules.deny) {
                    return Verdict::Denied("Command hides a denied command.".to_string());
                }
                if first_ask.is_none() {
                    first_ask = Some((None, why));
                }
                continue;
            }
        };

        // 1. Explicit deny rule
        if let Some(dr) = denied_by(&ws, &rules.deny) {
            return Verdict::Denied(format!(
                "Always denied by rule '{}'.",
                dr.words.join(" ")
            ));
        }

        let has_expand = expands(part);
        // 2. Variable expansion while deny rules exist -> Denied (could hide denied subcommand)
        if has_expand && !rules.deny.is_empty() {
            return Verdict::Denied(
                "Variable expansion cannot be auto-allowed while deny rules are active.".to_string(),
            );
        }

        let cmd_opt = command_name(&ws);
        let cmd_str = cmd_opt.as_deref().unwrap_or("");
        let is_ro = read_only_part(part, &ws);
        let allow_rule = allowed_by(&ws, &rules.allow);

        // `harness-ask` is always allowed with no holds
        if cmd_str == "harness-ask" {
            continue;
        }

        let is_candidate = allow_rule.is_some() || is_ro;
        if !is_candidate {
            if hides_deny(part, &rules.deny) {
                return Verdict::Denied("Command hides a denied command.".to_string());
            }
            if first_ask.is_none() {
                let suggest = cmd_opt.as_ref().and_then(|c| {
                    if is_never_always(c) {
                        None
                    } else if RUNNER_NAMES.contains(&c.as_str()) {
                        // Suggest runner + subcommand when plain
                        ws.get(1).and_then(|(s, q)| {
                            if !*q && parse_prefix(&format!("{c} {s}")).is_ok() {
                                Some(format!("{c} {s}"))
                            } else {
                                None
                            }
                        })
                    } else if parse_prefix(c).is_ok() {
                        Some(c.clone())
                    } else {
                        None
                    }
                });
                first_ask = Some((
                    suggest,
                    "Not in your always-allowed commands.".to_string(),
                ));
            }
            continue;
        }

        // Candidate part: apply guards & holds
        if cmd_str == "git" {
            match git_read(&ws) {
                Ok(non_msg) => {
                    let non_msg_ws: Vec<(String, bool)> =
                        non_msg.iter().map(|s| (s.clone(), false)).collect();
                    if let Some(dr) = denied_by(&non_msg_ws, &rules.deny) {
                        return Verdict::Denied(format!(
                            "Always denied by rule '{}'.",
                            dr.words.join(" ")
                        ));
                    }
                }
                Err(why) => {
                    if first_ask.is_none() {
                        first_ask = Some((None, why));
                    }
                }
            }
            continue;
        }

        if cmd_str == "python" {
            if hides_deny(part, &rules.deny) {
                return Verdict::Denied("Python command hides a denied command.".to_string());
            }
            if has_expand && first_ask.is_none() {
                first_ask = Some((None, "Variable expansion in python command.".to_string()));
            }
            continue;
        }

        // Non-read-only allowed parts check hides_deny
        if !is_ro && hides_deny(part, &rules.deny) {
            return Verdict::Denied("Command hides a denied command.".to_string());
        }

        // Provider/expansion holds
        if has_expand {
            if first_ask.is_none() {
                first_ask = Some((None, "Command expands a PowerShell variable.".to_string()));
            }
            continue;
        }
        if mentions_provider_drive(&ws, false) {
            if first_ask.is_none() {
                first_ask = Some((
                    None,
                    "Command accesses a PowerShell provider drive.".to_string(),
                ));
            }
            continue;
        }
        if PROVIDER_WRITERS.contains(&cmd_str) {
            if mentions_provider_drive(&ws, true) || saw_location_change {
                if first_ask.is_none() {
                    first_ask = Some((
                        None,
                        "Provider writer targets a named drive or follows a location change."
                            .to_string(),
                    ));
                }
                continue;
            }
        }
        if LOCATION_CHANGERS.contains(&cmd_str) {
            let bad_target = cmd_str == "popd"
                || cmd_str == "pop-location"
                || ws[1..].iter().any(|(w, _)| {
                    w == "-" || w == "+" || w.contains("::") || mentions_provider_drive(&[(w.clone(), false)], false)
                });
            if bad_target {
                if first_ask.is_none() {
                    first_ask = Some((None, "Location change targets a non-disk path.".to_string()));
                }
                continue;
            }
            saw_location_change = true;
        }

        // Runner hold
        if let Some(why) = runner_hold(cmd_str, &ws) {
            if first_ask.is_none() {
                first_ask = Some((None, why));
            }
            continue;
        }

        // Native argument guard for non-cmdlet executables (PowerShell 5.1 re-splitting)
        if !is_cmdlet_exempt(cmd_str) {
            for (w, q) in &ws[1..] {
                if w.is_empty() || w.ends_with('\\') {
                    if first_ask.is_none() {
                        first_ask = Some((
                            None,
                            "Native command argument ends with backslash or is empty.".to_string(),
                        ));
                    }
                    break;
                }
                if !*q && w.contains(',') {
                    if first_ask.is_none() {
                        first_ask = Some((
                            None,
                            "Unquoted comma in native command argument.".to_string(),
                        ));
                    }
                    break;
                }
                if !*q && w.starts_with('-') && !w.starts_with("--") && (w.contains('.') || w.contains('[')) {
                    if first_ask.is_none() {
                        first_ask = Some((
                            None,
                            "Single-dash native flag with '.' or '[' requires confirmation."
                                .to_string(),
                        ));
                    }
                    break;
                }
            }
        }
    }

    if let Some((suggest, why)) = first_ask {
        Verdict::Ask { suggest, why }
    } else {
        Verdict::Allowed
    }
}

/// Extract command strings from a `session/request_permission` `toolCall` object.
pub fn extract_commands(tool_call: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let raw_input = tool_call.get("rawInput").or_else(|| tool_call.get("input"));
    if let Some(ri) = raw_input {
        for key in ["command", "CommandLine", "cmd", "script"] {
            if let Some(s) = ri.get(key).and_then(|v| v.as_str()) {
                let t = s.trim();
                if !t.is_empty() && seen.insert(t.to_string()) {
                    out.push(t.to_string());
                }
            }
        }
        if let Some(arr) = ri.get("commands").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let t = s.trim();
                    if !t.is_empty() && seen.insert(t.to_string()) {
                        out.push(t.to_string());
                    }
                }
            }
        }
    }
    out
}

/// Find an option id by kind (`allow_once`, `allow_always`, `reject_once`, etc.).
pub fn find_option_id(options: &[Value], preferred_kind: &str) -> Option<String> {
    for opt in options {
        let kind = opt.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if kind == preferred_kind {
            if let Some(id) = opt.get("optionId").and_then(|v| v.as_str()) {
                return Some(id.to_string());
            }
        }
    }
    if preferred_kind == "reject_once" {
        for opt in options {
            let kind = opt.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            if kind.starts_with("reject") {
                if let Some(id) = opt.get("optionId").and_then(|v| v.as_str()) {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

/// Full ACP `session/request_permission` decision algorithm (`03 §5.4`).
pub fn decide_request(
    rules: Option<&ShellRules>,
    tool_call: &Value,
    options: &[Value],
    has_asker: bool,
) -> Decision {
    let Some(r) = rules else {
        return Decision::Reject("no Simple Harness shell rules".to_string());
    };
    if r.deny_all || r.is_empty() {
        return Decision::Reject("no Simple Harness shell rules".to_string());
    }

    let kind = tool_call
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("execute");
    if kind != "execute" {
        if r.asks && has_asker {
            return Decision::Ask {
                suggest: None,
                why: format!("Tool '{kind}' requires confirmation."),
            };
        }
        return Decision::Reject(format!("Tool '{kind}' is not allowed by policy."));
    }

    let cmds = extract_commands(tool_call);
    if cmds.is_empty() {
        return Decision::Reject("Permission request contained no shell command.".to_string());
    }

    let mut first_ask: Option<(Option<String>, String)> = None;
    for cmd in &cmds {
        match verdict(r, cmd) {
            Verdict::Allowed => {}
            Verdict::Denied(why) => return Decision::Reject(why),
            Verdict::Ask { suggest, why } => {
                if first_ask.is_none() {
                    first_ask = Some((suggest, why));
                }
            }
        }
    }

    if let Some((suggest, why)) = first_ask {
        if r.asks && has_asker {
            return Decision::Ask { suggest, why };
        }
        return Decision::Reject(why);
    }

    match find_option_id(options, "allow_once") {
        Some(opt_id) => Decision::Allow(opt_id),
        None => Decision::Reject("No allow_once option offered by agent.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scoped_rules() -> ShellRules {
        let flags: Vec<String> = vec![
            "--allow-tool=write",
            "--allow-tool=shell(git:*)",
            "--allow-tool=shell(python:*)",
            "--deny-tool=shell(git push)",
            "--no-ask-user",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        acp_args(&flags, &[], true).rules
    }

    #[test]
    fn prm_05_06_git_push_and_hidden_git_c_push_always_denied() {
        let r = scoped_rules();
        assert!(matches!(verdict(&r, "git push origin main"), Verdict::Denied(_)));
        assert!(matches!(verdict(&r, "git -C repo push"), Verdict::Denied(_)));
        assert!(matches!(verdict(&r, "git status; git push"), Verdict::Denied(_)));
        assert!(matches!(verdict(&r, "git status && git push"), Verdict::Denied(_)));
        // Message containing "push" is allowed!
        assert_eq!(
            verdict(&r, r#"git commit -m "fix the push button""#),
            Verdict::Allowed
        );
        // Safe global option + status allowed
        assert_eq!(verdict(&r, "git -C repo status"), Verdict::Allowed);
        // Unsafe `-c` config injection asked
        assert!(matches!(
            verdict(&r, "git -c core.sshCommand=evil fetch"),
            Verdict::Ask { suggest: None, .. }
        ));
    }

    #[test]
    fn prm_06_compound_and_unsplittable_fail_closed() {
        let r = scoped_rules();
        // Compound where both parts are allowed -> Allowed
        assert_eq!(verdict(&r, "git status; Get-ChildItem"), Verdict::Allowed);
        // Compound where second part is not allowed -> Ask (never auto-allowed)
        assert!(matches!(
            verdict(&r, "git status; cargo test"),
            Verdict::Ask {
                suggest: Some(ref s),
                ..
            } if s == "cargo test"
        ));
        // Unsplittable subexpression -> Ask with no prefix suggestion
        assert!(matches!(
            verdict(&r, "git status $(whoami)"),
            Verdict::Ask { suggest: None, .. }
        ));
        // Redirect on read-only command -> Ask
        assert!(matches!(
            verdict(&r, "Get-ChildItem > out.txt"),
            Verdict::Ask { .. }
        ));
        // harness-ask is always allowed
        assert_eq!(
            verdict(&r, r#"harness-ask "Proceed?" Yes No"#),
            Verdict::Allowed
        );
    }

    #[test]
    fn prm_06_never_always_and_prefix_validation() {
        assert!(is_never_always("pwsh"));
        assert!(is_never_always("python3.13"));
        assert!(is_never_always("npx.cmd"));
        assert!(is_never_always("iex"));
        assert!(is_never_always("Start-Process"));
        assert!(is_never_always("curl.exe"));
        assert!(NEVER_ALWAYS.len() >= 150);

        assert!(parse_prefix("python").is_err());
        assert!(parse_prefix("pwsh").is_err());
        assert!(parse_prefix("npm").is_err());
        assert!(parse_prefix("npm run").is_err());
        assert_eq!(parse_prefix("npm run build").unwrap(), "npm run build");
        assert_eq!(parse_prefix("cargo test").unwrap(), "cargo test");

        let r = scoped_rules();
        assert!(check_prefix("git push", &r.deny).is_err());
        assert!(check_prefix("cargo clippy", &r.deny).is_ok());
    }

    #[test]
    fn prm_05_read_only_34_exact_and_decide_request() {
        assert_eq!(CLASSIC_READ_ONLY.len(), 34);
        assert!(GIT_BUILTINS.contains(&"status"));
        assert!(!GIT_BUILTINS.contains(&"config"));

        let r = scoped_rules();
        let opts = vec![
            json!({"optionId": "allow-1", "kind": "allow_once"}),
            json!({"optionId": "deny-1", "kind": "reject_once"}),
        ];
        let ok_call = json!({"kind": "execute", "rawInput": {"command": "git status"}});
        assert_eq!(
            decide_request(Some(&r), &ok_call, &opts, true),
            Decision::Allow("allow-1".to_string())
        );

        let deny_call = json!({"kind": "execute", "rawInput": {"command": "git -C sub push"}});
        assert!(matches!(
            decide_request(Some(&r), &deny_call, &opts, true),
            Decision::Reject(_)
        ));

        let ask_call = json!({"kind": "execute", "rawInput": {"command": "cargo test"}});
        assert!(matches!(
            decide_request(Some(&r), &ask_call, &opts, true),
            Decision::Ask {
                suggest: Some(ref s),
                ..
            } if s == "cargo test"
        ));

        // Read-only policy rejects everything
        let ro = acp_args(
            &["--deny-tool=write".into(), "--deny-tool=shell".into()],
            &[],
            false,
        );
        assert!(ro.shell_denied);
        assert!(matches!(
            decide_request(Some(&ro.rules), &ok_call, &opts, true),
            Decision::Reject(_)
        ));
    }
}
