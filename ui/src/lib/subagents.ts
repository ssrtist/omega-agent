/**
 * Sub-agent & detached relay tracking derived from session events (`SUB-01..04`, `RLY-01..05`).
 */

import type { ConvEvent } from './model.ts';

export type SubagentStatus = 'running' | 'done' | 'cancelled' | 'stopped' | 'failed';

export interface SubagentInfo {
  id: string;
  name: string;
  status: SubagentStatus;
  startedAt: number;
  endedAt?: number;
  latestStep: string;
  steps: string[];
  error?: string;
  retriedNetwork?: boolean;
  objective?: string;
}

export interface RelayInfo {
  relay: string;
  sid: string;
  name: string;
  state: 'running' | 'stalled' | 'finished' | 'exited';
  error?: string | null;
  startedAt: number;
  lastEventAt: number;
  registeredAt: number;
  statusFile: string;
  statusLine?: string | null;
  notify: boolean;
}

function redactCredentials(text: string): string {
  return text
    .replace(/\b(ghp|gho|ghu|ghs|ghr|AIza|sk|Bearer)[A-Za-z0-9_\-.]{8,}\b/g, '[redacted]')
    .replace(/(password|token|secret|apikey|api_key)\s*[=:]\s*\S+/gi, '$1=[redacted]');
}

/**
 * SUB-01 / SUB-04: Derive sub-agent status list purely from conversation events.
 * A failed sub-agent is counted once as `failed` (never as running or cancelled).
 */
export function deriveSubagents(events: ConvEvent[], sessionRunning = true): SubagentInfo[] {
  const byId = new Map<string, SubagentInfo>();

  for (const ev of events) {
    const d = ev.data ?? {};
    const ts = ev.timestamp ? Date.parse(ev.timestamp) || Date.now() : Date.now();
    switch (ev.type) {
      case 'subagent.started': {
        const id = String(d.agentId ?? d.toolCallId ?? ev.id);
        const name = String(d.agentDisplayName ?? d.agentName ?? d.role ?? 'Sub-agent');
        const obj = String(d.description ?? d.prompt ?? '');
        byId.set(id, {
          id,
          name,
          status: 'running',
          startedAt: ts,
          latestStep: 'Started',
          steps: ['Started'],
          objective: obj || undefined,
        });
        break;
      }
      case 'subagent.completed': {
        const id = String(d.agentId ?? d.toolCallId ?? '');
        const existing = byId.get(id);
        const cancelled = Boolean(d.cancelled);
        const nextStatus: SubagentStatus = cancelled ? 'cancelled' : 'done';
        if (existing) {
          if (existing.status !== 'failed') {
            existing.status = nextStatus;
            existing.endedAt = ts;
            existing.latestStep = cancelled ? 'Cancelled' : 'Finished';
          }
        } else if (id) {
          byId.set(id, {
            id,
            name: String(d.agentDisplayName ?? d.agentName ?? 'Sub-agent'),
            status: nextStatus,
            startedAt: ts,
            endedAt: ts,
            latestStep: cancelled ? 'Cancelled' : 'Finished',
            steps: [],
          });
        }
        break;
      }
      case 'subagent.failed': {
        const id = String(d.agentId ?? d.toolCallId ?? ev.id);
        const rawErr = String(d.error ?? 'Sub-agent failed');
        const safeErr = redactCredentials(rawErr).slice(0, 240);
        const retriedNetwork = /\b(429|502|503|504|timeout|econnreset|network|tls)\b/i.test(rawErr);
        const existing = byId.get(id);
        if (existing) {
          existing.status = 'failed';
          existing.endedAt = ts;
          existing.error = safeErr;
          existing.retriedNetwork = retriedNetwork;
          existing.latestStep = 'Failed';
        } else {
          byId.set(id, {
            id,
            name: String(d.agentDisplayName ?? d.agentName ?? 'Sub-agent'),
            status: 'failed',
            startedAt: ts,
            endedAt: ts,
            latestStep: 'Failed',
            steps: [],
            error: safeErr,
            retriedNetwork,
          });
        }
        break;
      }
      case 'tool.execution_start': {
        const toolName = String(d.toolName ?? '');
        const tcId = String(d.toolCallId ?? ev.id);
        if (toolName === 'invoke_subagent' || toolName === 'task') {
          let role = 'Sub-agent';
          let objective = '';
          try {
            const parsed = JSON.parse(String(d.arguments ?? '{}'));
            role = String(parsed.Role ?? parsed.role ?? parsed.description ?? parsed.TypeName ?? 'Sub-agent');
            objective = String(parsed.Prompt ?? parsed.prompt ?? '');
          } catch {
            // keep default
          }
          if (!byId.has(tcId)) {
            byId.set(tcId, {
              id: tcId,
              name: role,
              status: 'running',
              startedAt: ts,
              latestStep: 'Running',
              steps: ['Launched'],
              objective: objective || undefined,
            });
          }
        }
        break;
      }
      case 'tool.execution_complete': {
        const tcId = String(d.toolCallId ?? '');
        const existing = byId.get(tcId);
        if (existing && existing.status === 'running') {
          const ok = d.ok !== false;
          existing.status = ok ? 'done' : 'failed';
          existing.endedAt = ts;
          existing.latestStep = ok ? 'Finished' : 'Failed';
          if (!ok) {
            existing.error = redactCredentials(String(d.output ?? 'Failed')).slice(0, 240);
          }
        }
        break;
      }
      default:
        break;
    }
  }

  const list = [...byId.values()];
  if (!sessionRunning) {
    for (const s of list) {
      if (s.status === 'running') {
        s.status = 'stopped';
        s.latestStep = 'Ended';
      }
    }
  }
  return list;
}

/**
 * SUB-04: Build the "Resume work…" hand-off prompt placed into the composer (never auto-sent).
 */
export function buildResumeWorkPrompt(sub: SubagentInfo): string {
  const lines = [
    `Sub-agent "${sub.name}" (${sub.id}) failed with: ${sub.error || 'an unexpected error'}.`,
    sub.objective ? `Original objective: ${sub.objective}` : '',
    'Launch a fresh background sub-agent to resume and finish this work:',
    '1. First inspect what files or edits are already on disk from the failed run.',
    '2. Do not repeat pushes, tags, releases, tickets, comments, emails, or messages that already happened.',
    '3. Finish the remaining work and re-run the verification checks.',
  ].filter(Boolean);
  return lines.join('\n');
}
