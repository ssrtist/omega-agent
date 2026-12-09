/**
 * Work mode runtime helpers: backoff ladder, refresh timer policy, error badges (`WRK-01..09`, `CT-07..11`).
 */

export const BACKOFF_LADDER_SEC = [60, 120, 300, 900] as const;

/** CT-07 / CT-08: Compute next automatic retry delay in seconds, or null if non-retryable. */
export function nextBackoffSeconds(
  failureCount: number,
  retryable: boolean,
  retryAfterSeconds = 0,
): number | null {
  if (!retryable) return null;
  const idx = Math.min(Math.max(0, failureCount - 1), BACKOFF_LADDER_SEC.length - 1);
  return Math.max(BACKOFF_LADDER_SEC[idx], retryAfterSeconds);
}

/** CT-10 / CT-11: Whether a work type should register an automatic refresh timer right now. */
export function shouldScheduleTimer(opts: {
  refreshMinutes: number;
  placement: string;
  windowMinimized: boolean;
  canNotify: boolean;
  sectionOpen: boolean;
  refreshWhileClosed: boolean;
}): boolean {
  if (opts.placement === 'myItems') return false;
  if (opts.refreshMinutes <= 0) return false;
  if (opts.windowMinimized && !opts.canNotify) return false;
  if (!opts.sectionOpen && !opts.refreshWhileClosed && !opts.canNotify) return false;
  return true;
}

/** 04 §6.4: Map connector error code to exact header tag text. */
export function errorHeaderTag(code: string): string {
  switch (code) {
    case 'secret_missing':
      return '⊘ Needs a secret';
    case 'auth':
      return '⊘ Sign-in needed';
    case 'unavailable':
    case 'timeout':
    case 'rate_limited':
    case 'internal':
    case 'protocol':
    case 'too_large':
      return '⊘ Unavailable';
    default:
      return '⊘ Error';
  }
}

export interface GitRepoRow {
  id: string;
  name: string;
  path: string;
  branch: string;
  dirty: number;
  lastCommit: string;
  lastWhen: string;
}

export interface MyItemRow {
  id: string;
  kind: string;
  title: string;
  target: string;
  note?: string;
  pinned?: boolean;
  addedAt?: number;
}

export interface WorkSectionState {
  reading: boolean;
  rows: { id: string; title: string; url?: string; columns?: [string, string][]; fields?: Record<string, unknown> }[];
  lastGoodAt: number;
  error?: { code: string; message: string; retryable?: boolean } | null;
  notices?: string[];
  stillReadingFlash?: boolean;
}
