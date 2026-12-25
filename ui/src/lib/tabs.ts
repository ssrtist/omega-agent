export type TabKind = 'session' | 'draft' | 'view' | 'terminal';

export interface WorkspaceTab {
  id: string;
  kind: TabKind;
  title: string;
  viewId?: string;
  pinned?: boolean;
  running?: boolean;
  waitingSubAgents?: number;
  failed?: boolean;
  cancelled?: boolean;
  questionPending?: boolean;
  unread?: boolean;
  warmAcp?: boolean;
  contextPct?: number;
  edited?: boolean;
  ptyId?: string;
  terminalKind?: 'shell' | 'agy' | 'resume' | 'skill';
  terminalCwd?: string;
  terminalSessionId?: string;
  terminalChatSessionId?: string;
  source?: string;
}

export const CLOSED_TABS_LIMIT = 10;

export function reorderTabs(tabs: WorkspaceTab[], fromIndex: number, toIndex: number): WorkspaceTab[] {
  if (
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= tabs.length ||
    toIndex >= tabs.length ||
    fromIndex === toIndex
  ) {
    return tabs;
  }
  const next = [...tabs];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}

export function moveActiveTab(
  tabs: WorkspaceTab[],
  activeId: string | null,
  delta: -1 | 1,
): WorkspaceTab[] {
  if (!activeId) return tabs;
  const idx = tabs.findIndex((t) => t.id === activeId);
  if (idx < 0) return tabs;
  const target = Math.max(0, Math.min(tabs.length - 1, idx + delta));
  return reorderTabs(tabs, idx, target);
}

export function cycleActiveTab(
  tabs: WorkspaceTab[],
  activeId: string | null,
  delta: -1 | 1,
): string | null {
  if (tabs.length === 0) return null;
  const idx = activeId ? tabs.findIndex((t) => t.id === activeId) : -1;
  if (idx < 0) return tabs[0].id;
  const nextIdx = (idx + delta + tabs.length) % tabs.length;
  return tabs[nextIdx].id;
}

/**
 * TAB-07: Ctrl+1..Ctrl+8 selects tab N (1-based); Ctrl+9 selects the last tab.
 */
export function selectTabByDigit(tabs: WorkspaceTab[], digit: number): string | null {
  if (tabs.length === 0 || digit < 1 || digit > 9) return null;
  if (digit === 9) return tabs[tabs.length - 1].id;
  const idx = digit - 1;
  return idx < tabs.length ? tabs[idx].id : null;
}

export function pushClosedTab(stack: WorkspaceTab[], tab: WorkspaceTab): WorkspaceTab[] {
  const filtered = stack.filter((t) => t.id !== tab.id);
  const next = [tab, ...filtered];
  return next.slice(0, CLOSED_TABS_LIMIT);
}

/**
 * WIN-13: Resume at launch restores session tabs, terminal tabs, and edited drafts only (never view tabs).
 */
export function filterRestorableTabs(tabs: WorkspaceTab[]): WorkspaceTab[] {
  let termCount = 0;
  return tabs
    .filter((t) => {
      if (t.kind === 'view') return false;
      if (t.kind === 'draft') return Boolean(t.edited);
      if (t.kind === 'terminal') {
        // TRM-08: restore up to 20 PowerShell/skill tabs (never agy/resume tabs)
        if (t.terminalKind === 'agy' || t.terminalKind === 'resume') return false;
        termCount += 1;
        return termCount <= 20;
      }
      return t.kind === 'session';
    })
    .map((t) => ({
      ...t,
      running: false,
      waitingSubAgents: 0,
      questionPending: false,
      warmAcp: false,
      ...(t.kind === 'terminal' ? { ptyId: undefined } : {}),
    }));
}
