/**
 * ConPTY terminal palettes, OSC 52 parser, multi-line PS wrapper, and Terminal Chat helpers (`TRM-03..08`, `TCH-01..07`).
 */

import type { ITheme } from '@xterm/xterm';

/** TRM-03: Windows Console 16-colour Campbell palette for PowerShell 7 (#0C0C0C). */
export const CAMPBELL_THEME: ITheme = {
  background: '#0C0C0C',
  foreground: '#CCCCCC',
  cursor: '#FFFFFF',
  selectionBackground: '#264F78',
  black: '#0C0C0C',
  red: '#C50F1F',
  green: '#13A10E',
  yellow: '#C19C00',
  blue: '#0037DA',
  magenta: '#881798',
  cyan: '#3A96DD',
  white: '#CCCCCC',
  brightBlack: '#767676',
  brightRed: '#E74856',
  brightGreen: '#16C60C',
  brightYellow: '#F9F1A5',
  brightBlue: '#3B78FF',
  brightMagenta: '#B4009E',
  brightCyan: '#61D6D6',
  brightWhite: '#F2F2F2',
};

/** TRM-03: Classic Windows PowerShell 5.1 blue palette (#012456). */
export const POWERSHELL5_THEME: ITheme = {
  ...CAMPBELL_THEME,
  background: '#012456',
  foreground: '#EEEDF0',
};

/** TRM-03: High-contrast palette. */
export const HC_TERMINAL_THEME: ITheme = {
  ...CAMPBELL_THEME,
  background: '#000000',
  foreground: '#FFFFFF',
  cursor: '#FFFF00',
};

export function pickTerminalTheme(shell: string, appTheme: string): ITheme {
  if (appTheme === 'hc') return HC_TERMINAL_THEME;
  if (shell.toLowerCase() === 'powershell') return POWERSHELL5_THEME;
  return CAMPBELL_THEME;
}

const MAX_OSC52_BYTES = 1024 * 1024;

/**
 * TRM-05: Decode an OSC 52 payload (`c;<base64>`).
 * Refuses clipboard reads (`?`) and ignores payloads > 1 MB.
 */
export function parseOsc52Clipboard(payload: string): string | null {
  const semi = payload.indexOf(';');
  if (semi < 0) return null;
  const data = payload.slice(semi + 1).trim();
  if (!data || data === '?') return null;
  if (data.length > Math.ceil((MAX_OSC52_BYTES * 4) / 3)) return null;
  try {
    const bin = atob(data);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return new TextDecoder('utf-8', { fatal: false }).decode(bytes);
  } catch {
    return null;
  }
}

/**
 * TCH-06: Wrap multi-line PowerShell blocks into `. { line1; … }` using CR-joined form
 * so pasting onto the command line never prematurely executes partial lines.
 */
export function wrapMultilinePowerShell(code: string): string {
  const lines = code
    .replace(/\r\n/g, '\n')
    .split('\n')
    .map((l) => l.trimEnd())
    .filter((l, idx, arr) => !(idx === arr.length - 1 && l === ''));
  if (lines.length <= 1) return lines[0] ?? '';
  return `. {\r${lines.join('\r')}\r}`;
}

export interface ParsedTerminalReply {
  codeBlocks: { lang: string; code: string }[];
  highlightLines: string[];
}

/**
 * TCH-06: Extract executable code blocks and ```hl``` highlight snippets from a Terminal Chat reply.
 */
export function parseTerminalChatReply(markdown: string): ParsedTerminalReply {
  const codeBlocks: { lang: string; code: string }[] = [];
  const highlightLines: string[] = [];
  const re = /```([a-zA-Z0-9_-]*)\r?\n([\s\S]*?)```/g;
  for (const m of markdown.matchAll(re)) {
    const lang = (m[1] || 'powershell').toLowerCase();
    const body = m[2].replace(/\n+$/, '');
    if (lang === 'hl') {
      for (const ln of body.split(/\r?\n/)) {
        const t = ln.trim();
        if (t) highlightLines.push(t);
      }
    } else if (body.trim()) {
      codeBlocks.push({ lang, code: body });
    }
  }
  return { codeBlocks, highlightLines };
}

export interface TerminalContextOptions {
  cwd: string;
  shell: string;
  selection?: string;
  tailText?: string;
  lastCommand?: { cmd: string; exitCode: number };
}

/**
 * TCH-03: Assemble Terminal Chat prompt with Selection (or Last N lines <= 20,000 chars), folder, shell & last command.
 */
export function buildTerminalChatPrompt(question: string, opts: TerminalContextOptions): string {
  const parts: string[] = [
    `Terminal context (folder: ${opts.cwd}, shell: ${opts.shell}):`,
  ];
  if (opts.lastCommand) {
    parts.push(`Last command (exit ${opts.lastCommand.exitCode}): ${opts.lastCommand.cmd}`);
  }
  if (opts.selection && opts.selection.trim()) {
    parts.push(`Selected terminal text:\n\`\`\`\n${opts.selection.slice(-20_000)}\n\`\`\``);
  } else if (opts.tailText && opts.tailText.trim()) {
    parts.push(`Recent terminal output:\n\`\`\`\n${opts.tailText.slice(-20_000)}\n\`\`\``);
  }
  parts.push(
    'Reply concisely. Put suggested commands in ```powershell fenced blocks. Put any terminal output lines to highlight in ```hl fenced blocks.',
    '',
    question.trim(),
  );
  return parts.join('\n');
}
