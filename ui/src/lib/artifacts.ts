/**
 * Artifact extraction, link classification, and built-in 5-part Help Guide (`RPN-01..08`, `LNK-01..05`).
 */

import { GLOSSARY_TERMS } from './guidance.ts';
import type { ConvEvent } from './model.ts';

export type ArtifactKind = 'file' | 'folder' | 'url' | 'repo' | 'email' | 'messages' | 'item' | 'text';

export interface ArtifactEntry {
  id: string;
  kind: ArtifactKind;
  label: string;
  value: string;
  origin: string;
  cwd?: string;
  sessionId?: string;
  data?: Record<string, unknown>;
}

export interface ClassifiedLink {
  kind: 'url' | 'file' | 'item' | 'session' | 'external';
  target: string;
  typeId?: string;
  itemId?: string;
}

const WIN_PATH_RE = /(?<![A-Za-z0-9_])([A-Za-z]:\\(?:[^\\/:*?"<>|\r\n`\s]+\\)*[^\\/:*?"<>|\r\n`\s]+)/g;
const FILE_LINK_RE = /\[([^\]]+)\]\((file:\/\/\/(?=[^\s)])[^()\s]*(?:\([^()\s]*\)[^()\s]*)*)\)/gi;
const HTTP_URL_RE = /https?:\/\/[^\s<>"')\]`]+/g;
const ITEM_LINK_RE = /\[([^\]]+)\]\(item:([^/\s)]+)\/([^)\s]+)\)/g;

const PROGRAM_OR_SCRIPT_RE = /\.(exe|msi|com|scr|lnk|dll|ps1|bat|cmd|vbs|vbe|js|jse|wsf|py|sh)$/i;

export function isProgramOrScriptPath(path: string): boolean {
  return PROGRAM_OR_SCRIPT_RE.test(path.trim());
}

/**
 * LNK-01..05: Classify a clicked href from conversation Markdown or cards.
 */
export function classifyLink(href: string, cwd = ''): ClassifiedLink {
  const raw = (href || '').trim();
  if (/^https?:\/\//i.test(raw)) {
    return { kind: 'url', target: raw };
  }
  const itemMatch = raw.match(/^item:([^/]+)\/(.+)$/i);
  if (itemMatch) {
    return {
      kind: 'item',
      target: raw,
      typeId: itemMatch[1],
      itemId: itemMatch[2],
    };
  }
  if (/^session:/i.test(raw)) {
    return { kind: 'session', target: raw.slice('session:'.length) };
  }
  if (/^file:\/\//i.test(raw)) {
    let p = raw.replace(/^file:\/{2,3}/i, '');
    try {
      p = decodeURIComponent(p);
    } catch {
      // keep raw
    }
    if (/^[A-Za-z]:/.test(p)) {
      p = p.replace(/\//g, '\\');
    }
    return { kind: 'file', target: p };
  }
  if (/^[A-Za-z]:[\\/]/.test(raw) || raw.startsWith('\\\\')) {
    return { kind: 'file', target: raw.replace(/\//g, '\\') };
  }
  if (cwd && !/^[a-z][a-z0-9+.-]*:/i.test(raw) && !raw.startsWith('#')) {
    let decoded = raw;
    try {
      decoded = decodeURIComponent(raw);
    } catch {
      // keep raw
    }
    const cleanRel = decoded.replace(/^\.\//, '').replace(/\//g, '\\');
    const base = cwd.replace(/[\\/]+$/, '');
    return { kind: 'file', target: `${base}\\${cleanRel}` };
  }
  if (!/^[a-z][a-z0-9+.-]*:/i.test(raw) && !raw.startsWith('#') && /\.[A-Za-z0-9]{1,8}$/.test(raw)) {
    let decoded = raw;
    try {
      decoded = decodeURIComponent(raw);
    } catch {
      // keep raw
    }
    return { kind: 'file', target: decoded.replace(/\//g, '\\') };
  }
  return { kind: 'external', target: raw };
}

/**
 * RPN-04 / LNK-03: Extract file paths, http(s) URLs, and item citations from turn events.
 */
export function extractTurnArtifacts(
  events: ConvEvent[],
  sessionLabel: string,
): ArtifactEntry[] {
  const seen = new Set<string>();
  const out: ArtifactEntry[] = [];

  for (const ev of events) {
    if (ev.type !== 'assistant.message' && ev.type !== 'user.message') continue;
    const text = String(ev.data?.content ?? '');
    if (!text) continue;

    for (const m of text.matchAll(ITEM_LINK_RE)) {
      const val = `item:${m[2]}/${m[3]}`;
      if (seen.has(val)) continue;
      seen.add(val);
      out.push({
        id: `art-${out.length + 1}`,
        kind: 'item',
        label: m[1],
        value: val,
        origin: sessionLabel,
        data: { typeId: m[2], itemId: m[3] },
      });
    }

    for (const m of text.matchAll(HTTP_URL_RE)) {
      const cleaned = m[0].replace(/[.,;!?)]+$/, '');
      if (seen.has(cleaned)) continue;
      seen.add(cleaned);
      let label = cleaned;
      try {
        const u = new URL(cleaned);
        label = `${u.hostname}${u.pathname === '/' ? '' : u.pathname}`.slice(0, 48);
      } catch {
        // keep raw
      }
      out.push({
        id: `art-${out.length + 1}`,
        kind: 'url',
        label,
        value: cleaned,
        origin: sessionLabel,
      });
    }

    for (const m of text.matchAll(FILE_LINK_RE)) {
      const cls = classifyLink(m[2]);
      if (cls.kind !== 'file' || seen.has(cls.target)) continue;
      seen.add(cls.target);
      const base = cls.target.split('\\').filter(Boolean).pop() || m[1];
      out.push({
        id: `art-${out.length + 1}`,
        kind: 'file',
        label: m[1] || base,
        value: cls.target,
        origin: sessionLabel,
      });
    }

    for (const m of text.matchAll(WIN_PATH_RE)) {
      const cleaned = m[1].replace(/[.,;!?)]+$/, '');
      if (seen.has(cleaned)) continue;
      seen.add(cleaned);
      const base = cleaned.split('\\').filter(Boolean).pop() || cleaned;
      out.push({
        id: `art-${out.length + 1}`,
        kind: 'file',
        label: base,
        value: cleaned,
        origin: sessionLabel,
      });
    }
  }

  return out;
}

export interface GuideSection {
  id: string;
  part: number;
  title: string;
  body: string;
}

export const GUIDE_SECTIONS: readonly GuideSection[] = [
  {
    id: 'getting-started',
    part: 1,
    title: '1. Getting started',
    body: 'Open a project folder from File > Open project folder, press Ctrl+N to start a new Antigravity session, choose your model and permissions, and press Enter to run.',
  },
  {
    id: 'concepts',
    part: 2,
    title: '2. Concepts (Sessions, ACP, Scoped permissions)',
    body: 'Omega Agent runs interactive sessions over warm Antigravity ACP processes (agy acp --stdio) for fast follow-ups and interactive Scoped permission cards, and falls back cleanly to agy -p stream-json whenever needed.',
  },
  {
    id: 'everyday-tasks',
    part: 3,
    title: '3. Everyday tasks (Queue, Steer, ! PowerShell, Hand off)',
    body: 'Type while a turn runs to queue follow-up prompts, press Ctrl+Enter to steer mid-turn, prefix a line with ! to run local PowerShell without sending it to the agent, and use Hand off near 85% context to continue cleanly in a fresh session.',
  },
  {
    id: 'reference',
    part: 4,
    title: '4. Reference (Shortcuts, Connectors, Glossary)',
    body: [
      'Key shortcuts: Ctrl+N new session, Ctrl+B left pane, Ctrl+Alt+B right pane, Alt+1..4 layout presets, Ctrl+J Attention Center, Ctrl+F find in conversation, Esc Esc stop turn.',
      '',
      'Glossary:',
      ...Object.entries(GLOSSARY_TERMS).map(([k, v]) => `- ${k}: ${v}`),
    ].join('\n'),
  },
  {
    id: 'troubleshooting',
    part: 5,
    title: '5. Troubleshooting & FAQ',
    body: 'Run Help > Doctor to verify agy.exe (>= 1.5.0), WebView2, authentication, and configured connectors. Check Settings > Sessions & models to manage warm ACP processes or always-allowed command prefixes.',
  },
] as const;

export const FEATURE_HIGHLIGHTS: readonly { area: string; summary: string }[] = [
  { area: 'Engines', summary: 'Warm agy acp --stdio primary engine + agy -p stream-json secondary & fallback.' },
  { area: 'Permissions', summary: 'Allow all, Scoped (fail-closed PowerShell parser + interactive cards + audit JSONL), and Read only.' },
  { area: 'Questions & Inbox', summary: 'Mid-turn omega-ask cards with recommended choices, cooperative inbox, and detached relays.' },
  { area: 'Context & Quota', summary: 'Context ring, prompt cache chip, live agy usage quota readout, and Hand off.' },
  { area: 'Right Pane', summary: 'Artifacts previews (Markdown, code, CSV, images, folder manager, repo, embedded browser), live Steps, and Help.' },
  { area: 'Work & Connectors', summary: 'Built-in Git repos and My items plus generic CLI and Web connector hooks with Credential Manager secrets.' },
] as const;
