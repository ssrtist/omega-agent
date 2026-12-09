/**
 * Permissions & `harness-ask` helpers (`PRM-01..12`, `ASK-04..09`).
 * `GET_READ_ONLY` is pinned 1-to-1 to `shellperm::CLASSIC_READ_ONLY` (34 names) by unit tests.
 */

export const GET_READ_ONLY: readonly string[] = [
  'Get-ChildItem',
  'Get-Content',
  'Get-Item',
  'Get-ItemProperty',
  'Get-Location',
  'Get-Date',
  'Get-Process',
  'Get-Service',
  'Get-Command',
  'Get-Help',
  'Get-Member',
  'Get-Module',
  'Get-FileHash',
  'Get-Acl',
  'Get-CimInstance',
  'Get-ComputerInfo',
  'Get-HotFix',
  'Get-WinEvent',
  'Get-PSDrive',
  'Get-Variable',
  'Get-Alias',
  'Get-Culture',
  'Get-TimeZone',
  'Get-Volume',
  'Get-NetIPAddress',
  'Get-NetAdapter',
  'Test-Path',
  'Select-String',
  'cd',
  'Set-Location',
  'ls',
  'dir',
  'cat',
  'type',
] as const;

export interface OpenPermission {
  id: string;
  requestId: string;
  toolCallId: string;
  command: string;
  cwd: string;
  at: number;
  unattended: boolean;
  attended: boolean;
  timeoutSec: number;
  options: string[];
  toolKind: string;
  title: string;
  suggest?: string | null;
  why: string;
}

export interface OpenAsk {
  rid: string;
  sid: string;
  question: string;
  choices: string[];
  from: string;
  pid: number;
  created: number;
  timeout: number;
  recommend?: number | null;
  parkedUntil?: number | null;
  slices?: number;
  /** True for read-only fenced `harness-question` fallback cards (`PRM-12`). */
  fallback?: boolean;
}

export type ChoiceStyle = '1.' | '1)' | 'a.' | 'a)' | 'none';

const DESTRUCTIVE_RE = /\b(delete|send|remove|force|overwrite)\b/i;

/** ASK-06: Destructive choices are never picked by Alt+R or a typed number key. */
export function isDestructiveChoice(choice: string): boolean {
  return DESTRUCTIVE_RE.test(choice);
}

/** ASK-05: Format choice prefix label (`1.`, `1)`, `a.`, `a)`, or none). */
export function formatChoicePrefix(index: number, style: ChoiceStyle): string {
  if (style === 'none') return '';
  if (style === '1.') return `${index + 1}.`;
  if (style === '1)') return `${index + 1})`;
  const letter = String.fromCharCode(97 + (index % 26));
  if (style === 'a.') return `${letter}.`;
  return `${letter})`;
}

/** ASK-05: Match a bare typed choice key (`2`, `b`) to a 0-based choice index. */
export function matchTypedChoice(input: string, count: number, style: ChoiceStyle): number | null {
  const t = input.trim();
  if (!t || count <= 0) return null;
  if (/^\d+$/.test(t)) {
    const n = Number(t);
    if (n >= 1 && n <= count) return n - 1;
  }
  if ((style === 'a.' || style === 'a)') && /^[a-zA-Z]$/.test(t)) {
    const idx = t.toLowerCase().charCodeAt(0) - 97;
    if (idx >= 0 && idx < count) return idx;
  }
  return null;
}

/** ASK-04: Convert inline run of >= 3 markers ("(a) … (b) … (c) …", "1) … 2) …", "A. … B. …") into bullets. */
export function formatInlineMarkers(text: string): string {
  const lines = text.split('\n');
  const out: string[] = [];
  const patterns = [
    /(?:^|\s)\(([a-z])\)\s+/gi,
    /(?:^|\s)(\d+)\)\s+/g,
    /(?:^|\s)([A-Z])\.\s+/g,
  ];
  for (const line of lines) {
    let transformed = line;
    for (const pat of patterns) {
      const matches = [...line.matchAll(pat)];
      if (matches.length >= 3) {
        const firstIdx = matches[0].index ?? 0;
        const lead = line.slice(0, firstIdx).trim();
        const items: string[] = [];
        for (let i = 0; i < matches.length; i++) {
          const start = (matches[i].index ?? 0) + matches[i][0].length;
          const end = i + 1 < matches.length ? (matches[i + 1].index ?? line.length) : line.length;
          items.push(`- ${line.slice(start, end).trim()}`);
        }
        transformed = lead ? `${lead}\n${items.join('\n')}` : items.join('\n');
        break;
      }
    }
    out.push(transformed);
  }
  return out.join('\n');
}

/**
 * PRM-12 / 03 §6.5: Parse a fenced ```harness-question``` (or bare `harness-question`) block
 * from the last assistant message when shell is denied.
 */
export function parseReadOnlyFallbackQuestion(markdown: string, sid: string): OpenAsk | null {
  if (!markdown) return null;
  let body = '';
  const fenced = markdown.match(/```harness-question\s*\r?\n([\s\S]*?)```/i);
  if (fenced) {
    body = fenced[1].trim();
  } else {
    const bare = markdown.match(/(?:^|\n)harness-question\s*\r?\n([\s\S]+)$/i);
    if (bare) {
      body = bare[1].trim();
    }
  }
  if (!body) return null;

  const lines = body.split(/\r?\n/);
  const qLines: string[] = [];
  const choices: string[] = [];
  for (const ln of lines) {
    const m = ln.match(/^\s*[-*]\s+(.+)$/);
    if (m) {
      choices.push(m[1].trim());
    } else if (choices.length === 0) {
      qLines.push(ln);
    }
  }
  const question = qLines.join('\n').trim();
  if (!question) return null;

  let recommend: number | null = null;
  for (let i = 0; i < choices.length; i++) {
    if (/\(recommended\)\s*$/i.test(choices[i])) {
      recommend = i + 1;
      break;
    }
  }

  return {
    rid: `fallback-${sid}`,
    sid,
    question,
    choices,
    from: '',
    pid: 0,
    created: Date.now(),
    timeout: 0,
    recommend,
    fallback: true,
  };
}

/**
 * ASK-09: Detect whether a PowerShell command actually invokes `harness-ask` in command position
 * (respecting PowerShell single/double quoting; backslash is NOT an escape).
 */
export function commandStartsWithHarnessAsk(command: string): boolean {
  let inSingle = false;
  let inDouble = false;
  let cur = '';
  const parts: string[] = [];

  for (let i = 0; i < command.length; i++) {
    const ch = command[i];
    if (inSingle) {
      cur += ch;
      if (ch === "'") {
        if (command[i + 1] === "'") {
          cur += "'";
          i += 1;
        } else {
          inSingle = false;
        }
      }
      continue;
    }
    if (inDouble) {
      cur += ch;
      if (ch === '`' && i + 1 < command.length) {
        cur += command[i + 1];
        i += 1;
        continue;
      }
      if (ch === '"') {
        inDouble = false;
      }
      continue;
    }
    if (ch === "'") {
      inSingle = true;
      cur += ch;
    } else if (ch === '"') {
      inDouble = true;
      cur += ch;
    } else if (ch === ';' || ch === '\n' || ch === '\r') {
      if (cur.trim()) parts.push(cur.trim());
      cur = '';
    } else if ((ch === '&' && command[i + 1] === '&') || (ch === '|' && command[i + 1] === '|')) {
      if (cur.trim()) parts.push(cur.trim());
      cur = '';
      i += 1;
    } else {
      cur += ch;
    }
  }
  if (cur.trim()) parts.push(cur.trim());

  for (const p of parts) {
    const first = p.split(/\s+/)[0]?.toLowerCase() ?? '';
    const cleaned = first.replace(/\.exe$/, '');
    if (cleaned === 'harness-ask' || cleaned.endsWith('\\harness-ask') || cleaned.endsWith('/harness-ask')) {
      return true;
    }
  }
  return false;
}
