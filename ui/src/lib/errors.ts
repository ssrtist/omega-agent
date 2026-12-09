export type ErrorSeverity = 'error' | 'warning' | 'neutral';

export interface ClassifiedError {
  code: string;
  title: string;
  summary: string;
  severity: ErrorSeverity;
  transient: boolean;
  actionLabel?: string;
  raw: string;
}

/**
 * ERR-01 / ERR-02 / ENG-22: First-match error catalogue for Antigravity CLI turns and connectors.
 * Transient errors (429/502/503/504, reset, TLS EOF, timeout) offer Retry; auth/quota/content never do.
 */
export function classifyError(rawText: string): ClassifiedError {
  const raw = (rawText || '').trim();
  const low = raw.toLowerCase();

  if (
    /\b(401|403|unauthenticated|unauthorized|not signed in|login required|oauth)\b/.test(low) ||
    low.includes('/login')
  ) {
    return {
      code: 'auth',
      title: 'Sign-in needed',
      summary: 'Antigravity CLI needs you to sign in again before running turns.',
      severity: 'error',
      transient: false,
      actionLabel: 'Sign in…',
      raw,
    };
  }

  if (/\b(quota|limit reached|exhausted|402|insufficient)\b/.test(low)) {
    return {
      code: 'quota',
      title: 'Quota limit reached',
      summary: 'Your current model quota is exhausted. Switch models or wait for the reset window.',
      severity: 'warning',
      transient: false,
      raw,
    };
  }

  if (/\b(content_filter|safety|blocked by policy)\b/.test(low)) {
    return {
      code: 'content_filter',
      title: 'Response blocked by safety filter',
      summary: 'The model declined to complete this prompt. Rephrase and try again.',
      severity: 'warning',
      transient: false,
      raw,
    };
  }

  if (/\b(429|502|503|504|econnreset|etimedout|connection reset|tls eof|timed out|overloaded|temporarily unavailable)\b/.test(low)) {
    return {
      code: 'transient_network',
      title: 'Temporary network or model error',
      summary: 'The request failed due to a transient error. You can safely retry the last prompt.',
      severity: 'warning',
      transient: true,
      actionLabel: 'Retry',
      raw,
    };
  }

  if (/\b(not found|enoent|could not start antigravity)\b/.test(low)) {
    return {
      code: 'not_installed',
      title: 'Antigravity CLI not found',
      summary: 'Simple Harness could not launch agy.exe. Check your PATH or Settings.',
      severity: 'error',
      transient: false,
      actionLabel: 'Open Doctor',
      raw,
    };
  }

  if (/\b(permission denied|sandbox|read-only)\b/.test(low)) {
    return {
      code: 'permission',
      title: 'Action denied by permissions',
      summary: 'The current permission level blocked a tool call.',
      severity: 'warning',
      transient: false,
      raw,
    };
  }

  return {
    code: 'unknown',
    title: 'Something went wrong',
    summary: raw ? raw.split(/\r?\n/)[0].slice(0, 180) : 'The turn ended unexpectedly.',
    severity: 'neutral',
    transient: false,
    raw,
  };
}
