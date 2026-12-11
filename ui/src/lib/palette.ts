/**
 * Command Palette (`PAL-01..05`), Settings Search Index (`SET-01..11`),
 * and Keyboard Shortcuts Table (`KEY-01`, `KEY-02`).
 */

import { APP_COMMANDS, type AppCommand, type CommandContext } from './commands.ts';
import type { SessionInfo } from './model.ts';

export type SettingsPageId =
  | 'general'
  | 'appearance'
  | 'sessions'
  | 'agents'
  | 'connectors'
  | 'skills'
  | 'instructions'
  | 'project'
  | 'accounts'
  | 'advanced';

export interface SettingsPageMeta {
  id: SettingsPageId;
  label: string;
  description: string;
}

export const SETTINGS_PAGES: readonly SettingsPageMeta[] = [
  { id: 'general', label: 'General', description: 'Layout mode, default folder, startup, notifications and hints.' },
  { id: 'appearance', label: 'Appearance', description: 'Theme, zoom, density, motion, ribbon and Terminal Chat.' },
  { id: 'sessions', label: 'Sessions & models', description: 'Permissions defaults, engine rules, warm ACP pool and context window.' },
  { id: 'agents', label: 'Agents & automation', description: 'Sub-agent models, ask questions, unattended permissions, automations and relays.' },
  { id: 'connectors', label: 'Connectors', description: 'Custom work types, secrets, offline cache, Git repo roots and My items.' },
  { id: 'skills', label: 'Skills', description: 'Installed Antigravity skills and backups.' },
  { id: 'instructions', label: 'Instructions', description: 'Standing and startup instructions per work category with token preview.' },
  { id: 'project', label: 'Project folder', description: 'Current workspace folder and recent project list.' },
  { id: 'accounts', label: 'Accounts', description: 'Antigravity CLI sign-in, quota usage and connector secrets.' },
  { id: 'advanced', label: 'Advanced', description: 'Configuration files, history chunk size, work caches and diagnostics.' },
];

export interface SettingIndexItem {
  id: string;
  page: SettingsPageId;
  pageLabel: string;
  label: string;
  keywords: string;
  powerOnly?: boolean;
  configRestart?: boolean;
}

export const SETTINGS_INDEX: readonly SettingIndexItem[] = [
  { id: 'general.layout', page: 'general', pageLabel: 'General', label: 'Layout (Simple / Power)', keywords: 'simple power ui mode layout' },
  { id: 'general.default_cwd', page: 'general', pageLabel: 'General', label: 'Default folder for new sessions', keywords: 'folder directory cwd workspace' },
  { id: 'general.notifications', page: 'general', pageLabel: 'General', label: 'Notifications & New work items', keywords: 'toast alert notify work items' },
  { id: 'general.hints', page: 'general', pageLabel: 'General', label: 'Show hints at startup', keywords: 'tips hints startup onboarding' },
  { id: 'appearance.theme', page: 'appearance', pageLabel: 'Appearance', label: 'Theme', keywords: 'classic light dark high contrast color swatch' },
  { id: 'appearance.zoom', page: 'appearance', pageLabel: 'Appearance', label: 'Zoom', keywords: 'scale font size zoom' },
  { id: 'appearance.density', page: 'appearance', pageLabel: 'Appearance', label: 'Density', keywords: 'comfortable compact spacing' },
  { id: 'appearance.animations', page: 'appearance', pageLabel: 'Appearance', label: 'Animations', keywords: 'motion reduce animations' },
  { id: 'appearance.ribbon', page: 'appearance', pageLabel: 'Appearance', label: 'Ribbon style & collapse', keywords: 'ribbon simplified full toolbar' },
  { id: 'appearance.termchat', page: 'appearance', pageLabel: 'Appearance', label: 'Terminal Chat: last lines', keywords: 'terminal chat lines buffer' },
  { id: 'sessions.policy', page: 'sessions', pageLabel: 'Sessions & models', label: 'Default permissions policy', keywords: 'permissions allow-all scoped read-only', configRestart: true },
  { id: 'sessions.engine_rule', page: 'sessions', pageLabel: 'Sessions & models', label: 'Engine rules & network recovery', keywords: 'rule system prompt append network retry', powerOnly: true },
  { id: 'sessions.acp_cap', page: 'sessions', pageLabel: 'Sessions & models', label: 'Warm ACP processes cap', keywords: 'acp pool warm engine processes', powerOnly: true },
  { id: 'sessions.models', page: 'sessions', pageLabel: 'Sessions & models', label: 'Discovered Antigravity models', keywords: 'models gemini claude refresh' },
  { id: 'agents.ask', page: 'agents', pageLabel: 'Agents & automation', label: 'Allow agents to ask questions', keywords: 'harness-ask question timeout choices' },
  { id: 'agents.relays', page: 'agents', pageLabel: 'Agents & automation', label: 'Relay completion notifications', keywords: 'relay inbox prompt subagent' },
  { id: 'agents.automations', page: 'agents', pageLabel: 'Agents & automation', label: 'Automations & chains', keywords: 'schedule chain automation trigger' },
  { id: 'connectors.manage', page: 'connectors', pageLabel: 'Connectors', label: 'Custom work types & secrets', keywords: 'connectors hooks cli web email messages' },
  { id: 'connectors.repo_roots', page: 'connectors', pageLabel: 'Connectors', label: 'Git repo roots', keywords: 'git repos roots scan', configRestart: true },
  { id: 'skills.hub', page: 'skills', pageLabel: 'Skills', label: 'Open the Skills hub', keywords: 'skills gemini install backup' },
  { id: 'instructions.editor', page: 'instructions', pageLabel: 'Instructions', label: 'Standing & startup instructions', keywords: 'instructions standing startup prompt tokens' },
  { id: 'project.folder', page: 'project', pageLabel: 'Project folder', label: 'Current project folder', keywords: 'workspace folder reveal open' },
  { id: 'accounts.agy', page: 'accounts', pageLabel: 'Accounts', label: 'Antigravity CLI account & quota', keywords: 'account sign in usage quota' },
  { id: 'accounts.profiles', page: 'accounts', pageLabel: 'Accounts', label: 'Account profiles & switching', keywords: 'account profiles switch multi login sign out' },
  { id: 'advanced.config', page: 'advanced', pageLabel: 'Advanced', label: 'Configuration & update URL', keywords: 'config.json update url home folder', configRestart: true },
  { id: 'advanced.history', page: 'advanced', pageLabel: 'Advanced', label: 'Conversation history chunk size', keywords: 'large session history mb chunk' },
  { id: 'advanced.work_cache', page: 'advanced', pageLabel: 'Advanced', label: 'Work caches (DPAPI encrypted)', keywords: 'cache offline email clear work caches' },
  { id: 'advanced.doctor', page: 'advanced', pageLabel: 'Advanced', label: 'Diagnostics (Doctor)', keywords: 'doctor check agy health diagnostics' },
];

export interface ShortcutEntry {
  group: string;
  keys: string;
  action: string;
}

export const KEYBOARD_SHORTCUTS: readonly ShortcutEntry[] = [
  { group: 'Navigation & Palette', keys: 'Ctrl+K', action: 'Open Go to… command palette' },
  { group: 'Navigation & Palette', keys: 'Ctrl+J', action: 'Open Attention Center / next item needing you' },
  { group: 'Navigation & Palette', keys: 'Ctrl+,', action: 'Open Settings' },
  { group: 'Navigation & Palette', keys: 'Ctrl+/', action: 'Open Keyboard shortcuts' },
  { group: 'Navigation & Palette', keys: 'F6 / Shift+F6', action: 'Cycle focus between Left, Centre and Right panes' },
  { group: 'Navigation & Palette', keys: 'F1', action: 'Open Help guide in the right pane' },
  { group: 'Navigation & Palette', keys: 'F5', action: 'Refresh active lists and session state' },
  { group: 'Layout & Panes', keys: 'Ctrl+B', action: 'Collapse or expand left pane to rail' },
  { group: 'Layout & Panes', keys: 'Ctrl+Alt+B', action: 'Show or hide right pane' },
  { group: 'Layout & Panes', keys: 'Ctrl+Shift+M', action: 'Maximize conversation (toggle side panes)' },
  { group: 'Layout & Panes', keys: 'Alt+1 / 2 / 3 / 4', action: 'Apply layout preset (C / LCR / LC / CR); repeat within 5 s to restore' },
  { group: 'Layout & Panes', keys: 'Alt+` / Alt+Shift+`', action: 'Cycle layout presets forward or backward' },
  { group: 'Layout & Panes', keys: 'Ctrl+F1', action: 'Collapse or expand ribbon body' },
  { group: 'Tabs & Sessions', keys: 'Ctrl+N', action: 'New session tab' },
  { group: 'Tabs & Sessions', keys: 'Ctrl+Q', action: 'Close active tab' },
  { group: 'Tabs & Sessions', keys: 'Ctrl+Shift+T', action: 'Reopen last closed tab' },
  { group: 'Tabs & Sessions', keys: 'Ctrl+Tab / Ctrl+Shift+Tab', action: 'Next / previous open tab' },
  { group: 'Tabs & Sessions', keys: 'Ctrl+Shift+PgUp / PgDn', action: 'Move active tab left or right' },
  { group: 'Conversation & Composer', keys: 'Ctrl+L', action: 'Focus the prompt box' },
  { group: 'Conversation & Composer', keys: 'Ctrl+F', action: 'Find in active conversation' },
  { group: 'Conversation & Composer', keys: 'Enter / Shift+Enter', action: 'Send prompt / insert newline' },
  { group: 'Conversation & Composer', keys: 'Ctrl+Enter', action: 'Steer running turn' },
  { group: 'Conversation & Composer', keys: 'Esc Esc', action: 'Stop active turn (within 1 s when prompt box is empty)' },
  { group: 'Permissions & Questions', keys: 'Ctrl+Shift+P', action: 'Cycle permissions policy for this session' },
  { group: 'Permissions & Questions', keys: 'Alt+O / Alt+S / Alt+D', action: 'Allow once / Allow this session (or Skip ask) / Deny' },
  { group: 'Permissions & Questions', keys: 'Alt+R', action: 'Pick recommended choice on open question' },
];

/** PAL-03: Every whitespace-separated query word must appear in haystack (case-insensitive). */
export function matchAllWords(query: string, haystack: string): boolean {
  const words = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return true;
  const hay = haystack.toLowerCase();
  return words.every((w) => hay.includes(w));
}

export function filterSettingsIndex(query: string): SettingIndexItem[] {
  const q = query.trim();
  if (!q) return [...SETTINGS_INDEX];
  return SETTINGS_INDEX.filter((item) =>
    matchAllWords(q, `${item.pageLabel} ${item.label} ${item.keywords}`),
  );
}

export type PaletteRowKind = 'command' | 'setting' | 'session' | 'transcript' | 'search_action';

export interface PaletteRow {
  id: string;
  group: 'COMMANDS' | 'SETTINGS' | 'SESSIONS' | 'TRANSCRIPTS';
  kind: PaletteRowKind;
  label: string;
  detail?: string;
  keys?: string;
  disabled?: boolean;
  payload: Record<string, unknown>;
}

/**
 * Build the 4 ordered Command Palette groups (`PAL-01..05`).
 */
export function buildPaletteRows(opts: {
  rawQuery: string;
  ctx: CommandContext;
  sessions: SessionInfo[];
  transcriptHits?: { id: string; name: string; snippet: string }[];
}): PaletteRow[] {
  const raw = opts.rawQuery.trim();
  let scope: 'all' | 'commands' | 'settings' | 'sessions' | 'transcripts' = 'all';
  let q = raw;
  if (raw.startsWith('>')) {
    scope = 'commands';
    q = raw.slice(1).trim();
  } else if (raw.startsWith('#')) {
    scope = 'settings';
    q = raw.slice(1).trim();
  } else if (raw.startsWith('@')) {
    scope = 'sessions';
    q = raw.slice(1).trim();
  } else if (raw.startsWith('?')) {
    scope = 'transcripts';
    q = raw.slice(1).trim();
  }

  const out: PaletteRow[] = [];

  // 1. COMMANDS (never includes palette: false such as Sign out…)
  if (scope === 'all' || scope === 'commands') {
    for (const cmd of APP_COMMANDS) {
      if (!cmd.palette) continue;
      if (cmd.visible && !cmd.visible(opts.ctx)) continue;
      const hay = `${cmd.label} ${cmd.group} ${cmd.help} ${cmd.search ?? ''}`;
      if (!matchAllWords(q, hay)) continue;
      const enabled = cmd.enabled ? cmd.enabled(opts.ctx) : true;
      out.push({
        id: `cmd:${cmd.id}`,
        group: 'COMMANDS',
        kind: 'command',
        label: cmd.label,
        detail: cmd.group,
        keys: cmd.keys,
        disabled: !enabled,
        payload: { commandId: cmd.id },
      });
    }
  }

  // 2. SETTINGS (only when user types or uses # prefix, PAL-02)
  if (scope === 'settings' || (scope === 'all' && q.length > 0)) {
    for (const s of filterSettingsIndex(q)) {
      out.push({
        id: `set:${s.id}`,
        group: 'SETTINGS',
        kind: 'setting',
        label: `${s.pageLabel} › ${s.label}`,
        detail: s.configRestart ? 'applies on next launch' : undefined,
        payload: { page: s.page, settingId: s.id },
      });
    }
  }

  // 3. SESSIONS (up to 12 in all, 60 with @)
  if (scope === 'all' || scope === 'sessions') {
    const cap = scope === 'sessions' ? 60 : 12;
    let added = 0;
    for (const s of opts.sessions) {
      if (added >= cap) break;
      if (!matchAllWords(q, `${s.name} ${s.id} ${s.cwd}`)) continue;
      out.push({
        id: `ses:${s.id}`,
        group: 'SESSIONS',
        kind: 'session',
        label: s.name,
        detail: s.running ? 'Running' : s.cwd || s.id.slice(0, 8),
        payload: { session: s },
      });
      added += 1;
    }
  }

  // 4. TRANSCRIPTS (from 3 chars or ? prefix)
  if (scope === 'transcripts' || (scope === 'all' && q.length >= 3)) {
    const cap = scope === 'transcripts' ? 20 : 4;
    for (const hit of (opts.transcriptHits ?? []).slice(0, cap)) {
      out.push({
        id: `tr:${hit.id}`,
        group: 'TRANSCRIPTS',
        kind: 'transcript',
        label: hit.name,
        detail: hit.snippet,
        payload: { sessionId: hit.id, name: hit.name },
      });
    }
    if (q.length > 0) {
      out.push({
        id: 'tr:search',
        group: 'TRANSCRIPTS',
        kind: 'search_action',
        label: `Search conversations: ${q}`,
        payload: { query: q },
      });
    }
  }

  return out;
}

export function getPaletteCommands(): readonly AppCommand[] {
  return APP_COMMANDS.filter((c) => c.palette);
}
