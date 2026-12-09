/**
 * Context hand-off prompt, prompt-cache math, startup hints, Start here checklist,
 * What's new modal, and plain-language glossary (`CTX-01..05`, `HNT-01`, `STH-01`, `WNW-01`, `TRMS-01`).
 */

export const HANDOFF_PROMPT = [
  "Simple Harness hand-off: this session's context window is nearly full, so the work will continue in a NEW session that cannot see this conversation.",
  'Write a hand-off summary for that new session: the goal; what has been done (file paths, commits, item references, commands that matter); the current state; decisions and constraints that still apply; open questions; and the exact next steps, in order.',
  'Do not do any further work and do not call tools. Reply with only the summary, in Markdown.',
].join('\n');

export interface SessionContextReading {
  id: string;
  tokens: number;
  limit: number;
  pct: number;
  level: 'green' | 'amber' | 'red';
  model: string;
  tier: string;
  measured: boolean;
  cacheReadTokens: number;
  cacheExpiresAt: number;
  cacheTtlSec: number;
  coldRewrites: number;
  totalRequests: number;
  largestTools: { tool: string; size: number; turn: number }[];
}

export function formatCacheChip(
  ctx: SessionContextReading | undefined,
  running: boolean,
  hasPendingAsk: boolean,
  nowMs = Date.now(),
): { label: string; state: 'active' | 'warm' | 'cold' } | null {
  if (running || hasPendingAsk) {
    return { label: '● active', state: 'active' };
  }
  if (!ctx || !ctx.cacheExpiresAt) return null;
  const remSec = Math.floor((ctx.cacheExpiresAt - nowMs) / 1000);
  if (remSec <= 0) {
    return { label: '❄cold', state: 'cold' };
  }
  const mins = Math.floor(remSec / 60);
  const secs = remSec % 60;
  return { label: `⏱${mins}:${String(secs).padStart(2, '0')}`, state: 'warm' };
}

export interface HintItem {
  id: string;
  title: string;
  body: string;
}

export const HINT_CATALOGUE: readonly HintItem[] = [
  {
    id: 'acp-warm',
    title: 'Warm Antigravity ACP sessions',
    body: 'New sessions start on warm Antigravity ACP so follow-up turns answer in seconds and Scoped permission cards work mid-turn.',
  },
  {
    id: 'bang-shell',
    title: 'Run quick PowerShell commands with !',
    body: 'Start any prompt with ! (for example ! git status) to run PowerShell directly without sending the command to the agent.',
  },
  {
    id: 'ctrl-j',
    title: 'Jump to what needs you with Ctrl+J',
    body: 'Press Ctrl+J any time to open the Attention Center and step straight to pending questions, permission cards, or finished turns.',
  },
  {
    id: 'layout-keys',
    title: 'Switch pane layouts with Alt+1 to Alt+4',
    body: 'Use Alt+1 for focus mode, Alt+2 for all three panes, Alt+3 for left + centre, or press the same key again within 5 seconds to toggle back.',
  },
  {
    id: 'connectors',
    title: 'Connect your own work sources',
    body: 'Switch the left pane to Work mode and open Settings > Connectors to wire up custom CLI lists, web lists, email, or messaging hooks.',
  },
  {
    id: 'handoff',
    title: 'Keep long tasks crisp with Hand off',
    body: 'When a session approaches 85% of its context window, use Hand off to summarize progress cleanly into a fresh session with its queue intact.',
  },
] as const;

export function selectStartupHints(seenIds: string[], count = 3): HintItem[] {
  const seen = new Set(seenIds);
  const unseen = HINT_CATALOGUE.filter((h) => !seen.has(h.id));
  const already = HINT_CATALOGUE.filter((h) => seen.has(h.id));
  return [...unseen, ...already].slice(0, count);
}

export interface StartHereState {
  signedIn: boolean;
  policyChosen: boolean;
  projectOpened: boolean;
  sessionStarted: boolean;
  skillOrConnectorTried: boolean;
  automationCreated: boolean;
}

export interface StartHereStep {
  id: keyof StartHereState;
  title: string;
  done: boolean;
  actionLabel: string;
  keepActionWhenDone?: boolean;
  commandId: string;
}

export function buildStartHereSteps(st: StartHereState): StartHereStep[] {
  return [
    {
      id: 'signedIn',
      title: 'Sign in to Antigravity CLI',
      done: st.signedIn,
      actionLabel: 'Sign in…',
      commandId: 'account.signin',
    },
    {
      id: 'policyChosen',
      title: 'Choose default permissions',
      done: st.policyChosen,
      actionLabel: 'Change',
      keepActionWhenDone: true,
      commandId: 'file.settings',
    },
    {
      id: 'projectOpened',
      title: 'Open a project folder',
      done: st.projectOpened,
      actionLabel: 'Open project folder…',
      commandId: 'file.open_folder',
    },
    {
      id: 'sessionStarted',
      title: 'Start your first session',
      done: st.sessionStarted,
      actionLabel: 'New session',
      commandId: 'session.new',
    },
    {
      id: 'skillOrConnectorTried',
      title: 'Try a skill or a connector',
      done: st.skillOrConnectorTried,
      actionLabel: 'Browse skills',
      commandId: 'library.skills',
    },
    {
      id: 'automationCreated',
      title: 'Set up an automation',
      done: st.automationCreated,
      actionLabel: 'New automation…',
      commandId: 'auto.open',
    },
  ];
}

export interface WhatsNewEntry {
  title: string;
  summary: string;
  topic: string;
}

export const WHATS_NEW_ITEMS: readonly WhatsNewEntry[] = [
  {
    title: 'Native Antigravity ACP engine',
    summary: 'Warm interactive sessions over agy acp --stdio with live streaming and sub-second follow-ups.',
    topic: 'engines',
  },
  {
    title: 'Scoped permissions & audit trail',
    summary: 'Fail-closed PowerShell checking, interactive Allow/Deny cards, and per-session JSONL audit logs.',
    topic: 'permissions',
  },
  {
    title: 'Context ring, cache chip & Hand off',
    summary: 'Track context fill and prompt cache warmth, pause at 85%, and hand off cleanly into a fresh session.',
    topic: 'context',
  },
  {
    title: 'Attention Center (Ctrl+J) & Windows toasts',
    summary: 'Jump straight to waiting questions, permission cards, failed turns, and new work items.',
    topic: 'attention',
  },
  {
    title: 'Generic connector hooks',
    summary: 'Plug any CLI or web source into Work mode with Windows Credential Manager secret storage.',
    topic: 'connectors',
  },
] as const;

export const GLOSSARY_TERMS: Record<string, string> = {
  session: 'A conversation thread with Antigravity saved under your Antigravity brain directory.',
  turn: 'One prompt sent to Antigravity together with all tool steps and its reply.',
  'project folder': 'The working folder Simple Harness opens in this window and uses as the default folder for new sessions.',
  'started here': 'Sessions that were created or continued inside Simple Harness.',
  history: 'All Antigravity sessions found on this machine, including ones started in the terminal.',
  'my items': 'A personal pinned list of links, files, and work items you want close at hand.',
  scoped: 'Permission mode that allows edits, read-only commands, and safe git/python calls while asking before anything else.',
  acp: 'Agent Client Protocol: keeps a warm agy process per session for fast turns and interactive permission checks.',
  'hand off': 'Summarizes a nearly full conversation into a brand-new session and carries over its queued prompts.',
};
