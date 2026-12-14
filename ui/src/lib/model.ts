export const STEER_PREFIX = 'Correction to my previous request';
export const CLI_CUTOFF_MS = 600_000;

export interface SessionInfo {
  id: string;
  name: string;
  cwd: string;
  createdAt: number;
  updatedAt: number;
  size: number;
  live: boolean;
  livePids: number[];
  running: boolean;
  queued: number;
  source: string;
  client: string;
}

export interface ModelOption {
  id: string;
  label: string;
  group: 'top' | 'more';
  price: string;
  efforts?: string[];
  defaultEffort?: string;
}

const EFFORT_SUFFIX_RE = /^(.+?)-(xhigh|minimal|medium|high|low|max|none)$/i;

/**
 * Normalize legacy suffixed model IDs (e.g. `gemini-4-neon-low`) into base model + effort.
 */
export function normalizeModelAndEffort(
  modelId: string,
  effort: string,
  models: ModelOption[],
): { model: string; effort: string } {
  const raw = (modelId || 'auto').trim() || 'auto';
  const eff = (effort || '').trim().toLowerCase();
  const direct = models.find((m) => m.id === raw);
  if (direct) {
    if (direct.efforts && direct.efforts.length === 0) {
      return { model: direct.id, effort: '' };
    }
    return { model: direct.id, effort: eff };
  }
  const m = raw.match(EFFORT_SUFFIX_RE);
  if (m) {
    const base = m[1];
    const implied = m[2].toLowerCase();
    const baseOpt = models.find((x) => x.id === base);
    if (baseOpt) {
      return { model: baseOpt.id, effort: eff || implied };
    }
  }
  return { model: raw, effort: eff };
}

export interface QuotaBucketInfo {
  family: string;
  window: string;
  remaining_pct: number;
  resets_at?: string | null;
}

export interface AccountLastQuota {
  summary?: string | null;
  minPercentRemaining?: number;
  low?: boolean;
  entries?: QuotaBucketInfo[];
  fetchedAt?: number;
}

export interface AccountProfile {
  id: string;
  label: string;
  email: string;
  authMethod: string;
  fingerprint: string;
  createdAt: number;
  lastUsedAt: number;
  lastQuota?: AccountLastQuota | null;
  active: boolean;
  hasCredential: boolean;
}

export interface AccountStatus {
  signedIn: boolean;
  activeId: string | null;
  activeEmail: string | null;
  activeLabel: string | null;
  activeAuthMethod: string | null;
  profiles: AccountProfile[];
}

export interface ContextChip {
  id: string;
  kind: 'file' | 'url' | 'item' | 'text' | 'skill' | 'agent';
  label: string;
  value: string;
}

export interface QueueItem {
  prompt: string;
  policy: string;
  model: string;
  cwd: string;
  name: string;
  is_new: boolean;
  engine: boolean;
  now: boolean;
  ask: string;
  askTimeout: number;
  acp: boolean;
  agent: string;
  effort: string;
  context: string;
  conversation_id?: string | null;
}

export interface QueueSnapshot {
  id: string;
  items: QueueItem[];
  version: number;
  running: boolean;
  held: boolean;
}

export interface ShellBlock {
  run: string;
  cmd: string;
  cwd: string;
  output: string;
  code: number | null;
  ms: number | null;
  running: boolean;
  at: number;
  truncated?: boolean;
}

export interface ConvEvent {
  id: string;
  type: string;
  timestamp?: string;
  ephemeral?: boolean;
  data?: Record<string, unknown>;
}

export interface ToolCallItem {
  id: string;
  name: string;
  arguments: string;
  output: string;
  pending: boolean;
  ok: boolean;
}

export interface StepGroup {
  kind: 'steps';
  id: string;
  tools: ToolCallItem[];
  notes: string[];
  errorCount: number;
  latestPreview: string;
  running: boolean;
}

export type ConvRenderItem =
  | {
      kind: 'user';
      id: string;
      content: string;
      time: string;
      isSteer: boolean;
    }
  | {
      kind: 'assistant';
      id: string;
      content: string;
      thinking?: string;
      model?: string;
      time: string;
      streaming?: boolean;
    }
  | StepGroup
  | {
      kind: 'note';
      id: string;
      text: string;
      error?: boolean;
    };

const ATTACHED_HEADER = 'Context items attached by the user:\n';

export function formatPromptWithChips(prompt: string, chips: ContextChip[]): string {
  if (chips.length === 0) return prompt;
  const lines = chips.map((c, idx) => `#${idx + 1} [${c.kind}] ${c.value}`);
  return `${ATTACHED_HEADER}${lines.join('\n')}\n\n${prompt}`;
}

export function stripAttachedHeaderForDisplay(raw: string): string {
  if (!raw.startsWith(ATTACHED_HEADER)) return raw;
  const sep = raw.indexOf('\n\n');
  if (sep < 0) return raw;
  return raw.slice(sep + 2);
}

export function formatTimeShort(ts?: string): string {
  if (!ts) return '';
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
}

export function formatAge(epochMs: number, nowMs = Date.now()): string {
  if (!epochMs) return '';
  const diffS = Math.max(0, Math.floor((nowMs - epochMs) / 1000));
  if (diffS < 15) return 'now';
  if (diffS < 60) return `${diffS}s`;
  const diffM = Math.floor(diffS / 60);
  if (diffM < 60) return `${diffM}m`;
  const diffH = Math.floor(diffM / 60);
  if (diffH < 24) return `${diffH}h`;
  return `${Math.floor(diffH / 24)}d`;
}

/**
 * Fold normalized conversation events into display items with collapsed working-step roll-ups (CNV-05, CNV-06).
 */
export function foldEvents(events: ConvEvent[], streamingDelta = '', isRunning = false): ConvRenderItem[] {
  const out: ConvRenderItem[] = [];
  const seen = new Set<string>();
  let curSteps: StepGroup | null = null;

  const flushSteps = () => {
    if (curSteps && (curSteps.tools.length > 0 || curSteps.notes.length > 0)) {
      curSteps.running = false;
      for (const tc of curSteps.tools) {
        tc.pending = false;
      }
      out.push(curSteps);
    }
    curSteps = null;
  };

  for (const ev of events) {
    if (ev.ephemeral) continue;
    if (ev.id && seen.has(ev.id)) continue;
    if (ev.id) seen.add(ev.id);

    const data = ev.data ?? {};
    switch (ev.type) {
      case 'user.message': {
        flushSteps();
        const raw = String(data.content ?? '');
        const clean = stripAttachedHeaderForDisplay(raw);
        out.push({
          kind: 'user',
          id: ev.id,
          content: clean,
          time: formatTimeShort(ev.timestamp),
          isSteer: clean.startsWith(STEER_PREFIX),
        });
        break;
      }
      case 'tool.execution_start': {
        if (!curSteps) {
          curSteps = {
            kind: 'steps',
            id: `steps-${ev.id}`,
            tools: [],
            notes: [],
            errorCount: 0,
            latestPreview: '',
            running: isRunning,
          };
        }
        const name = String(data.toolName ?? 'tool');
        const args = String(data.arguments ?? '');
        curSteps.tools.push({
          id: String(data.toolCallId ?? ev.id),
          name,
          arguments: args,
          output: '',
          pending: true,
          ok: true,
        });
        curSteps.latestPreview = name;
        break;
      }
      case 'tool.execution_complete': {
        if (!curSteps) {
          curSteps = {
            kind: 'steps',
            id: `steps-${ev.id}`,
            tools: [],
            notes: [],
            errorCount: 0,
            latestPreview: '',
            running: isRunning,
          };
        }
        const cid = String(data.toolCallId ?? '');
        const output = String(data.output ?? '');
        const ok = data.ok !== false;
        const match =
          curSteps.tools.find((t) => t.id === cid) ??
          [...curSteps.tools].reverse().find((t) => t.pending);
        if (match) {
          match.output = output;
          match.pending = false;
          match.ok = ok;
        } else {
          curSteps.tools.push({
            id: cid || ev.id,
            name: String(data.toolName ?? 'tool'),
            arguments: '',
            output,
            pending: false,
            ok,
          });
        }
        if (!ok) curSteps.errorCount += 1;
        break;
      }
      case 'assistant.message': {
        flushSteps();
        const content = String(data.content ?? '').trim();
        const thinking = String(data.thinking ?? '').trim();
        const model = String(data.model ?? '');
        if (content) {
          out.push({
            kind: 'assistant',
            id: ev.id,
            content,
            thinking: thinking || undefined,
            model: model || undefined,
            time: formatTimeShort(ev.timestamp),
          });
        }
        break;
      }
      case 'session.error': {
        flushSteps();
        out.push({
          kind: 'note',
          id: ev.id,
          text: String(data.message ?? 'Turn failed'),
          error: true,
        });
        break;
      }
      case 'system.notification': {
        const text = String(data.content ?? '');
        if (text) {
          if (curSteps) curSteps.notes.push(text);
          else out.push({ kind: 'note', id: ev.id, text });
        }
        break;
      }
      default:
        break;
    }
  }

  if (curSteps) {
    curSteps.running = isRunning;
    if (!isRunning) {
      for (const tc of curSteps.tools) {
        tc.pending = false;
      }
    }
    out.push(curSteps);
  }

  if (isRunning && streamingDelta) {
    out.push({
      kind: 'assistant',
      id: 'streaming-delta',
      content: streamingDelta,
      time: 'now',
      streaming: true,
    });
  }

  return out;
}

/**
 * CNV-14: Export conversation items as clean Markdown.
 */
export function exportConversationMarkdown(title: string, items: ConvRenderItem[]): string {
  const lines = [`# ${title}`, ''];
  for (const it of items) {
    if (it.kind === 'user') {
      lines.push(`## You${it.time ? ` (${it.time})` : ''}`, '', it.content, '');
    } else if (it.kind === 'assistant') {
      const m = it.model ? ` · ${it.model}` : '';
      lines.push(`## Antigravity${it.time ? ` (${it.time}${m})` : ''}`, '', it.content, '');
    } else if (it.kind === 'note' && it.error) {
      lines.push(`> Error: ${it.text}`, '');
    }
  }
  return lines.join('\n');
}
