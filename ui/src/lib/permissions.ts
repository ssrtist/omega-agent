/**
 * Permissions & `omega-ask` helpers (`PRM-01..12`, `ASK-04..09`).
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
  /** Optional plain-language description / context shown beneath the question headline. */
  description?: string;
  choices: string[];
  from: string;
  pid: number;
  created: number;
  timeout: number;
  recommend?: number | null;
  parkedUntil?: number | null;
  slices?: number;
  /** Optional progress badge such as `1/14` extracted from `[1/14] …`. */
  progress?: string | null;
  /** True for read-only fenced `harness-question` or auto-detected plain-text fallback cards (`PRM-12`). */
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

/** Extract optional leading `[1/14]` progress badge from a question title. */
export function extractQuestionProgress(raw: string): { progress: string | null; text: string } {
  const m = raw.trim().match(/^\[(\d+\s*\/\s*\d+)\]\s*(.+)$/s);
  if (!m) return { progress: null, text: raw.trim() };
  return {
    progress: m[1].replace(/\s+/g, ''),
    text: m[2].trim(),
  };
}

/** Detect and strip leading or trailing `(Recommended)` (plain or bold) from a choice label. */
export function stripRecommendedTag(choice: string): { label: string; isRecommended: boolean } {
  const raw = choice.trim();
  const lead = raw.match(/^(?:\*\*)?\(recommended\)(?:\*\*)?\s*[-\u2014:]?\s*(.+)$/i);
  if (lead) {
    return { label: lead[1].trim(), isRecommended: true };
  }
  const trail = raw.match(/^(.+?)\s*[-\u2014:]?\s*(?:\*\*)?\(recommended\)(?:\*\*)?$/i);
  if (trail) {
    return { label: trail[1].trim(), isRecommended: true };
  }
  return { label: raw, isRecommended: false };
}

/**
 * Split a question + optional explicit description into a crisp headline Question,
 * optional `[N/M]` progress badge, and a plain Description body.
 * Also cleanly separates legacy single-line `Context… Question?` prompts so long
 * context paragraphs never render as giant bold headings.
 */
export function splitQuestionAndDescription(
  rawQuestion: string,
  explicitDescription?: string,
  explicitProgress?: string | null,
): { progress: string | null; title: string; description: string } {
  const lines = (rawQuestion || '').split(/\r?\n/);
  const firstLine = lines[0]?.trim() || 'Question';
  const parsed = extractQuestionProgress(firstLine);
  const progress = explicitProgress || parsed.progress;
  const lineRest = lines.slice(1).join('\n').trim();
  const expDesc = (explicitDescription || '').trim();

  if (expDesc) {
    const combinedDesc = lineRest ? `${expDesc}\n\n${lineRest}` : expDesc;
    return {
      progress,
      title: parsed.text || 'Question',
      description: formatInlineMarkers(combinedDesc),
    };
  }
  if (lineRest) {
    return {
      progress,
      title: parsed.text || 'Question',
      description: formatInlineMarkers(lineRest),
    };
  }

  // Legacy single-line heuristic: if long and multi-sentence ending in `?`,
  // promote the final question sentence to `title` and keep preceding context as plain `description`.
  const single = parsed.text || 'Question';
  if (single.length > 90 && single.endsWith('?')) {
    const bodyWithoutEndQ = single.slice(0, -1);
    const lastSepIdx = Math.max(
      bodyWithoutEndQ.lastIndexOf('. '),
      bodyWithoutEndQ.lastIndexOf('! '),
    );
    if (lastSepIdx > 15) {
      const ctx = single.slice(0, lastSepIdx + 1).trim();
      const qSentence = single.slice(lastSepIdx + 2).trim();
      if (qSentence.length >= 12 && qSentence.length <= 200) {
        return {
          progress,
          title: qSentence,
          description: formatInlineMarkers(ctx),
        };
      }
    }
    const colonIdx = single.indexOf(': ');
    if (colonIdx > 3 && colonIdx <= 65) {
      const topic = single.slice(0, colonIdx).trim();
      const after = single.slice(colonIdx + 2).trim();
      if (after.length >= 15) {
        return {
          progress,
          title: after,
          description: topic,
        };
      }
    }
  }

  return { progress, title: single, description: '' };
}

/**
 * Split a long choice string (`"Short option - explanation…"` or spaced dash)
 * into a concise bold `title` and an optional plain `detail` line underneath.
 */
export function splitChoiceLabelAndDetail(label: string): { title: string; detail: string } {
  const s = label.trim();
  for (const sep of [' \u2014 ', ' \u2013 ', ' - ']) {
    const idx = s.indexOf(sep);
    if (idx >= 4 && idx <= 95) {
      const left = s.slice(0, idx).trim();
      const right = s.slice(idx + sep.length).trim();
      if (right.length >= 8) {
        return { title: left, detail: right };
      }
    }
  }
  return { title: s, detail: '' };
}

interface ParsedOptionLine {
  family: 'bracket-num' | 'paren-num' | 'dot-num' | 'bracket-alpha' | 'paren-alpha';
  ordinal: number;
  text: string;
}

function parseOptionLine(line: string): ParsedOptionLine | null {
  const bracketNum = line.match(/^\s*\[(\d+)\]\s+(.+)$/);
  if (bracketNum) {
    return { family: 'bracket-num', ordinal: Number(bracketNum[1]), text: bracketNum[2].trim() };
  }
  const parenNum = line.match(/^\s*(?:\((\d+)\)|(\d+)\))\s+(.+)$/);
  if (parenNum) {
    const n = Number(parenNum[1] ?? parenNum[2]);
    return { family: 'paren-num', ordinal: n, text: parenNum[3].trim() };
  }
  const dotNum = line.match(/^\s*(\d+)\.\s+(.+)$/);
  if (dotNum) {
    return { family: 'dot-num', ordinal: Number(dotNum[1]), text: dotNum[2].trim() };
  }
  const bracketAlpha = line.match(/^\s*\[([A-Za-z])\]\s+(.+)$/);
  if (bracketAlpha) {
    return {
      family: 'bracket-alpha',
      ordinal: bracketAlpha[1].toLowerCase().charCodeAt(0) - 96,
      text: bracketAlpha[2].trim(),
    };
  }
  const parenAlpha = line.match(/^\s*(?:\(([A-Za-z])\)|([A-Za-z])\))\s+(.+)$/);
  if (parenAlpha) {
    const ch = (parenAlpha[1] ?? parenAlpha[2]).toLowerCase();
    return {
      family: 'paren-alpha',
      ordinal: ch.charCodeAt(0) - 96,
      text: parenAlpha[3].trim(),
    };
  }
  return null;
}

/**
 * Auto-detect a trailing plain-text multiple-choice question (e.g. `[1/14] …?\n\n[1] (Recommended) …\n[2] …`)
 * from the last assistant message, with strict guards against fenced code blocks and ordinary numbered lists.
 */
export function parsePlainTextMultipleChoiceQuestion(markdown: string, sid: string): OpenAsk | null {
  if (!markdown || !markdown.trim()) return null;

  const rawLines = markdown.split(/\r?\n/);
  // Track which lines live inside fenced code blocks so we never parse code snippets as choices
  const inCode: boolean[] = new Array(rawLines.length).fill(false);
  let fence = false;
  for (let i = 0; i < rawLines.length; i++) {
    if (/^\s*```/.test(rawLines[i])) {
      fence = !fence;
      inCode[i] = true;
    } else {
      inCode[i] = fence;
    }
  }

  // Find the last non-empty line
  let end = rawLines.length - 1;
  while (end >= 0 && !rawLines[end].trim()) end -= 1;
  if (end < 2 || inCode[end]) return null;

  // Allow at most 1 short trailing footer line (e.g. "Reply with 1-3 or your own answer.")
  let optEnd = end;
  if (!parseOptionLine(rawLines[optEnd])) {
    const footer = rawLines[optEnd].trim();
    if (footer.length > 140) return null;
    optEnd -= 1;
    while (optEnd >= 0 && !rawLines[optEnd].trim()) optEnd -= 1;
    if (optEnd < 1 || inCode[optEnd] || !parseOptionLine(rawLines[optEnd])) return null;
  }

  // Walk upward to collect the contiguous option block (skipping single blank lines between options)
  const collected: { lineIdx: number; parsed: ParsedOptionLine }[] = [];
  let cursor = optEnd;
  while (cursor >= 0) {
    if (inCode[cursor]) break;
    const ln = rawLines[cursor];
    if (!ln.trim()) {
      // Allow a blank line only if the line above it is a matching sequential option
      if (cursor - 1 >= 0 && !inCode[cursor - 1] && parseOptionLine(rawLines[cursor - 1])) {
        cursor -= 1;
        continue;
      }
      break;
    }
    const p = parseOptionLine(ln);
    if (!p) break;
    if (collected.length > 0) {
      const nextOpt = collected[collected.length - 1].parsed;
      if (p.family !== nextOpt.family || p.ordinal !== nextOpt.ordinal - 1) {
        break;
      }
    }
    collected.push({ lineIdx: cursor, parsed: p });
    cursor -= 1;
  }

  collected.reverse();
  if (collected.length < 2 || collected.length > 10) return null;
  if (collected[0].parsed.ordinal !== 1) return null;

  // Find the question prompt line(s) immediately above the first option
  let qEnd = collected[0].lineIdx - 1;
  while (qEnd >= 0 && !rawLines[qEnd].trim()) qEnd -= 1;
  if (qEnd < 0 || inCode[qEnd]) return null;

  // Gather up to 4 lines of the question paragraph above the options
  let qStart = qEnd;
  while (
    qStart > 0 &&
    qEnd - qStart < 3 &&
    rawLines[qStart - 1].trim() &&
    !inCode[qStart - 1] &&
    !/^\s*#{1,6}\s/.test(rawLines[qStart - 1])
  ) {
    qStart -= 1;
  }
  const promptText = rawLines.slice(qStart, qEnd + 1).join('\n').trim();
  if (!promptText) return null;

  const firstFamily = collected[0].parsed.family;
  const hasProgress = /^\[\d+\s*\/\s*\d+\]/.test(promptText);
  const endsWithQuestion = /\?\s*$/.test(promptText);
  const endsWithColon = /:\s*$/.test(promptText);

  // Strict guard: dot-numbered and paren-numbered lists require an explicit question mark
  // (or `[N/M]` progress header) so ordinary "How to fix:\n1. Step A\n2. Step B" lists never trigger.
  if (firstFamily === 'dot-num' || firstFamily === 'paren-num' || firstFamily === 'paren-alpha') {
    if (!endsWithQuestion && !hasProgress) return null;
  } else {
    // Bracketed options `[1] … [2] …` / `[A] … [B] …`
    if (!endsWithQuestion && !endsWithColon && !hasProgress) return null;
  }

  const { progress, text: cleanQuestion } = extractQuestionProgress(promptText);
  const choices = collected.map((c) => c.parsed.text);
  let recommend: number | null = null;
  for (let i = 0; i < choices.length; i++) {
    if (stripRecommendedTag(choices[i]).isRecommended) {
      recommend = i + 1;
      break;
    }
  }

  return {
    rid: `fallback-${sid}`,
    sid,
    question: cleanQuestion,
    choices,
    from: '',
    pid: 0,
    created: Date.now(),
    timeout: 0,
    recommend,
    progress,
    fallback: true,
  };
}

/**
 * PRM-12 / 03 §6.5: Parse a fenced ```harness-question``` (or bare `harness-question`) block,
 * or an auto-detected trailing plain-text multiple-choice question from the last assistant message.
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
  if (!body) {
    return parsePlainTextMultipleChoiceQuestion(markdown, sid);
  }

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
  const rawQuestion = qLines.join('\n').trim();
  if (!rawQuestion) return null;
  const { progress, text: question } = extractQuestionProgress(rawQuestion);

  let recommend: number | null = null;
  for (let i = 0; i < choices.length; i++) {
    if (stripRecommendedTag(choices[i]).isRecommended) {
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
    progress,
    fallback: true,
  };
}

/**
 * ASK-09: Detect whether a PowerShell command actually invokes `omega-ask` in command position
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
    if (cleaned === 'omega-ask' || cleaned.endsWith('\\omega-ask') || cleaned.endsWith('/omega-ask')) {
      return true;
    }
  }
  return false;
}
