/**
 * Email filtering/grouping/noise rules (`EM-01..03`, `EM-09`, `HOOK-EM-*`)
 * and Messaging watch list / unread watermarks / `"n new"` chip (`MS-01..09`, `HOOK-MS-*`).
 */

export const DEFAULT_MAX_WATCHED = 50; // MS-01 / 04 §4.2.1

export interface EmailRow {
  id: string;
  subject: string;
  from?: { name?: string; address?: string };
  received: string;
  unread?: boolean;
  ccOnly?: boolean;
  preview?: string;
  hasAttachments?: boolean;
}

export interface EmailIncludeChips {
  showRead: boolean;
  showCcOnly: boolean;
  showNoise: boolean;
  showTriaged: boolean;
}

export interface NoiseRule {
  field: 'subject' | 'from';
  pattern: string;
}

export function matchesNoiseRules(
  row: EmailRow,
  rules: NoiseRule[],
  notNoiseOverrides: Set<string>,
): boolean {
  if (notNoiseOverrides.has(row.id)) return false;
  for (const r of rules) {
    try {
      const re = new RegExp(r.pattern, 'i');
      const target =
        r.field === 'from'
          ? `${row.from?.name ?? ''} ${row.from?.address ?? ''}`
          : row.subject ?? '';
      if (re.test(target)) return true;
    } catch {
      // Ignore invalid regex patterns safely
    }
  }
  return false;
}

/**
 * Filter email rows per EM-01 / EM-02 / EM-03 and compute active unread non-noise non-triaged count.
 */
export function filterAndCountEmails(
  rows: EmailRow[],
  opts: {
    typeId: string;
    include: EmailIncludeChips;
    triageEntries: Record<string, { state: string }>;
    noiseRules: NoiseRule[];
    notNoiseIds: Set<string>;
  },
): { visible: (EmailRow & { isNoise: boolean; triageState: string | null })[]; badgeCount: number } {
  let badgeCount = 0;
  const visible: (EmailRow & { isNoise: boolean; triageState: string | null })[] = [];

  for (const row of rows) {
    const isNoise = matchesNoiseRules(row, opts.noiseRules, opts.notNoiseIds);
    const triageState = opts.triageEntries[`${opts.typeId}/${row.id}`]?.state ?? null;
    const isTriaged = Boolean(triageState);
    const isUnread = Boolean(row.unread);

    if (isUnread && !isNoise && !isTriaged) {
      badgeCount += 1;
    }

    if (!opts.include.showRead && !isUnread) continue;
    if (!opts.include.showCcOnly && row.ccOnly) continue;
    if (!opts.include.showNoise && isNoise) continue;
    if (!opts.include.showTriaged && isTriaged) continue;

    visible.push({ ...row, isNoise, triageState });
  }
  return { visible, badgeCount };
}

/** Group email rows by UTC date string YYYY-MM-DD descending (EM-01). */
export function groupEmailsByDay<T extends { received: string }>(
  rows: T[],
): { day: string; items: T[] }[] {
  const map = new Map<string, T[]>();
  const sorted = [...rows].sort((a, b) => (b.received || '').localeCompare(a.received || ''));
  for (const r of sorted) {
    const day = (r.received || '').slice(0, 10) || 'Undated';
    const arr = map.get(day) ?? [];
    arr.push(r);
    map.set(day, arr);
  }
  return Array.from(map.entries()).map(([day, items]) => ({ day, items }));
}

// ---- Messaging helpers (MS-01..09) ----

export interface ChatMessage {
  id: string;
  time: string;
  from: { id?: string; name: string };
  text?: string;
  html?: string;
}

/**
 * Compute unread count for a watched conversation using the seen watermark (`MS-02`).
 * On first read (`watermark === null`), sets baseline with 0 unread.
 * Own messages (`from.id === meId`) never count as unread.
 */
export function computeConversationUnread(
  messages: ChatMessage[],
  watermarkTime: string | null,
  meId?: string,
): { unread: number; latestTime: string | null } {
  const latestTime =
    messages.length > 0
      ? messages.reduce((acc, m) => (m.time > acc ? m.time : acc), messages[0].time)
      : watermarkTime;
  if (watermarkTime === null) {
    // First read = baseline (MS-02 / NT-09)
    return { unread: 0, latestTime };
  }
  let unread = 0;
  for (const m of messages) {
    if (m.time > watermarkTime && (!meId || m.from?.id !== meId)) {
      unread += 1;
    }
  }
  return { unread, latestTime };
}

/** MS-04: Track consecutive per-conversation read errors; >= 3 marks unreadable, success resets to 0. */
export function nextConversationErrorCount(prevErrors: number, succeeded: boolean): number {
  return succeeded ? 0 : prevErrors + 1;
}

/** MS-06: Build composer text for the "n new" chip on a bound messaging session (fills composer, never auto-sends). */
export function buildNewMessagesChipPrompt(convTitle: string, newMsgs: ChatMessage[]): string {
  const lines = newMsgs.map((m) => `- ${m.from?.name || 'Unknown'} (${m.time}): ${m.text || ''}`);
  return `New messages in ${convTitle}:\n${lines.join('\n')}\n\nPlease review these updates and suggest next steps.`;
}

/** WC-03 / WC-05: Format cached timestamp as `"Cached M/D h:mm"`. */
export function formatCachedLabel(epochMs: number): string {
  const d = new Date(epochMs);
  const m = d.getMonth() + 1;
  const day = d.getDate();
  const h24 = d.getHours();
  const h12 = h24 % 12 || 12;
  const min = String(d.getMinutes()).padStart(2, '0');
  return `Cached ${m}/${day} ${h12}:${min}`;
}
