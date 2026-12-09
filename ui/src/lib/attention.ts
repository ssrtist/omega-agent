/**
 * Attention Center aggregator & Ctrl+J jump order (`ATT-01..03`, `03 §4.7`).
 */

import type { OpenAsk, OpenPermission } from './permissions.ts';
import type { RelayInfo } from './subagents.ts';
import type { WorkspaceTab } from './tabs.ts';

export type AttentionGroup = 'needs_you' | 'running' | 'automations' | 'work';
export type AttentionFilter = 'all' | 'needs_you' | 'running' | 'automations' | 'work';

export interface AttentionRow {
  id: string;
  group: AttentionGroup;
  chip: string;
  severity: 'warn' | 'err' | 'ok' | 'info';
  title: string;
  detail: string;
  ageMs: number;
  actionLabel: string;
  actionKind: 'answer' | 'review' | 'retry' | 'stop' | 'open' | 'open_relay' | 'open_work';
  targetId: string;
  /** ATT-02: New work items are never included in Ctrl+J jump order. */
  jumpable: boolean;
}

export interface AttentionInput {
  tabs: WorkspaceTab[];
  asks: OpenAsk[];
  permissions: OpenPermission[];
  relays: RelayInfo[];
  stalledIds: Set<string>;
  failedRetryable: Set<string>;
  newWorkTypes: { typeId: string; label: string; count: number; latestTitle: string; latestAt: number }[];
  nowMs?: number;
}

export const STALL_ATTENTION_MS = 10 * 60 * 1000;

export function buildAttentionRows(input: AttentionInput): AttentionRow[] {
  const now = input.nowMs ?? Date.now();
  const rows: AttentionRow[] = [];
  const inNeedsYou = new Set<string>();

  // 1. NEEDS YOU: Questions (highest priority)
  for (const ask of input.asks) {
    inNeedsYou.add(ask.sid);
    const tab = input.tabs.find((t) => t.id === ask.sid);
    rows.push({
      id: `ask-${ask.rid}`,
      group: 'needs_you',
      chip: '? Question',
      severity: 'warn',
      title: tab?.title || ask.sid.slice(0, 8),
      detail: ask.question.split('\n')[0].slice(0, 120),
      ageMs: Math.max(0, now - ask.created),
      actionLabel: 'Answer',
      actionKind: 'answer',
      targetId: ask.sid,
      jumpable: true,
    });
  }

  // 2. NEEDS YOU: Permissions
  for (const perm of input.permissions) {
    inNeedsYou.add(perm.id);
    const tab = input.tabs.find((t) => t.id === perm.id);
    rows.push({
      id: `perm-${perm.id}-${perm.requestId}`,
      group: 'needs_you',
      chip: '⛨ Permission',
      severity: 'warn',
      title: tab?.title || perm.id.slice(0, 8),
      detail: perm.command.slice(0, 120),
      ageMs: Math.max(0, now - perm.at),
      actionLabel: 'Review',
      actionKind: 'review',
      targetId: perm.id,
      jumpable: true,
    });
  }

  // 3. NEEDS YOU: Failed / Stalled / Unread finished tabs
  for (const tab of input.tabs) {
    if (tab.kind !== 'session') continue;
    if (tab.failed) {
      inNeedsYou.add(tab.id);
      const retryable = input.failedRetryable.has(tab.id);
      rows.push({
        id: `fail-${tab.id}`,
        group: 'needs_you',
        chip: '✕ Failed',
        severity: 'err',
        title: tab.title,
        detail: retryable ? 'Transient error; ready to retry.' : 'The last turn failed.',
        ageMs: 0,
        actionLabel: retryable ? 'Retry' : 'Open',
        actionKind: retryable ? 'retry' : 'open',
        targetId: tab.id,
        jumpable: true,
      });
    } else if (tab.running && input.stalledIds.has(tab.id)) {
      inNeedsYou.add(tab.id);
      rows.push({
        id: `stall-${tab.id}`,
        group: 'needs_you',
        chip: '⏸ Stalled',
        severity: 'warn',
        title: tab.title,
        detail: 'No activity for over 10 minutes.',
        ageMs: STALL_ATTENTION_MS,
        actionLabel: 'Stop',
        actionKind: 'stop',
        targetId: tab.id,
        jumpable: true,
      });
    } else if (!tab.running && tab.unread && !inNeedsYou.has(tab.id)) {
      inNeedsYou.add(tab.id);
      rows.push({
        id: `done-${tab.id}`,
        group: 'needs_you',
        chip: '✓ Finished',
        severity: 'ok',
        title: tab.title,
        detail: 'Turn finished while you were in another tab.',
        ageMs: 0,
        actionLabel: 'Open',
        actionKind: 'open',
        targetId: tab.id,
        jumpable: true,
      });
    }
  }

  // 4. RUNNING (sessions already in Needs you are not repeated per ATT-02)
  for (const tab of input.tabs) {
    if (tab.kind !== 'session' || !tab.running || inNeedsYou.has(tab.id)) continue;
    rows.push({
      id: `run-${tab.id}`,
      group: 'running',
      chip: '◐ Turn',
      severity: 'info',
      title: tab.title,
      detail: 'Working…',
      ageMs: 0,
      actionLabel: 'Stop',
      actionKind: 'stop',
      targetId: tab.id,
      jumpable: true,
    });
  }

  // 5. RUNNING / STALLED RELAYS
  for (const rel of input.relays) {
    if (rel.state === 'running' || rel.state === 'stalled') {
      rows.push({
        id: `rel-${rel.relay}`,
        group: 'running',
        chip: rel.state === 'stalled' ? '⏸ Relay' : '→ Relay',
        severity: rel.state === 'stalled' ? 'warn' : 'info',
        title: rel.name,
        detail: rel.statusLine || `Relay ${rel.state}`,
        ageMs: Math.max(0, now - rel.startedAt),
        actionLabel: 'Open relay',
        actionKind: 'open_relay',
        targetId: rel.relay,
        jumpable: true,
      });
    }
  }

  // 6. NEW WORK ITEMS (ATT-02: jumpable = false so Ctrl+J skips them)
  for (const wt of input.newWorkTypes) {
    if (wt.count <= 0) continue;
    rows.push({
      id: `work-${wt.typeId}`,
      group: 'work',
      chip: '● New',
      severity: 'info',
      title: wt.label,
      detail: wt.count === 1 ? wt.latestTitle : `${wt.count} new items`,
      ageMs: Math.max(0, now - wt.latestAt),
      actionLabel: 'Open',
      actionKind: 'open_work',
      targetId: wt.typeId,
      jumpable: false,
    });
  }

  return rows;
}

export function filterAttentionRows(rows: AttentionRow[], filter: AttentionFilter): AttentionRow[] {
  if (filter === 'all') return rows;
  return rows.filter((r) => r.group === filter);
}

export function nextJumpableIndex(rows: AttentionRow[], currentIdx: number, reverse = false): number {
  const jumpable = rows
    .map((r, i) => ({ r, i }))
    .filter(({ r }) => r.jumpable);
  if (jumpable.length === 0) return -1;
  const pos = jumpable.findIndex(({ i }) => i === currentIdx);
  if (pos < 0) return reverse ? jumpable[jumpable.length - 1].i : jumpable[0].i;
  const nextPos = (pos + (reverse ? -1 : 1) + jumpable.length) % jumpable.length;
  return jumpable[nextPos].i;
}
