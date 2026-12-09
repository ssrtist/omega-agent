import {
  call,
  closeWindow,
  embedAction,
  listenSh,
  onCloseRequested,
  pickDialog,
  setNativeZoom,
  setTitlebarTheme,
} from './api.ts';
import type { CommandContext } from './commands.ts';
import {
  applyLayoutPreset,
  clampLeftWidth,
  clampRightWidth,
  computeLayout,
  cycleLayoutPreset,
  DEFAULT_LEFT_WIDTH,
  DEFAULT_RIGHT_WIDTH,
  stepZoom,
  type ComputedLayout,
  type LayoutHotkeyMemory,
  type LayoutPreset,
} from './layout.ts';
import {
  cycleActiveTab,
  filterRestorableTabs,
  moveActiveTab,
  pushClosedTab,
  reorderTabs,
  selectTabByDigit,
  type WorkspaceTab,
} from './tabs.ts';
import type { UiMode } from './uimode.ts';

export type ThemeName = 'classic' | 'light' | 'dark' | 'hc';
export type DensityMode = 'comfortable' | 'compact';
export type MotionMode = 'system' | 'on' | 'off';
export type RibbonTab = 'home' | 'session' | 'automate' | 'view' | 'help';
export type LeftMode = 'sessions' | 'work';
export type RightTab = 'artifacts' | 'steps' | 'help';

export interface ModalConfig {
  id: string;
  title: string;
  ariaLabel?: string;
  body: string;
  inputLabel?: string;
  inputValue?: string;
  buttons: {
    id: string;
    label: string;
    primary?: boolean;
    danger?: boolean;
    defaultFocus?: boolean;
  }[];
  onResult: (buttonId: string, inputValue?: string) => void;
}

export interface RecentWorkspace {
  path: string;
  name: string;
  at: number;
}

export interface WorkTypeSummary {
  id: string;
  label: string;
  icon: string;
  kind: 'list' | 'email' | 'messages';
  source: string;
  visibleInSimple: boolean;
  builtin?: boolean;
  health?: { state: string; message?: string };
}

export interface ShowFlags {
  toolCalls: boolean;
  skillLoads: boolean;
  subAgents: boolean;
  notifications: boolean;
  sessionEvents: boolean;
  compactTools: boolean;
}

class AppStore {
  ready = $state(false);
  showSplash = $state(true);
  fatalError = $state<string | null>(null);

  // Environment / config
  version = $state('1.0.0');
  backendLabel = $state('Tauri · Rust');
  engineName = $state('Antigravity CLI');
  engineVersion = $state<string | null>(null);
  engineOk = $state(true);
  shHome = $state('~\\.simple-harness');
  workspace = $state('');
  workspaceName = $state('Simple Harness');
  maxConcurrent = $state(4);
  recentWorkspaces = $state<RecentWorkspace[]>([]);
  updateUrl = $state('');
  reportIssueUrl = $state('');

  // Appearance & chrome (global.json)
  theme = $state<ThemeName>('classic');
  zoom = $state(1.0);
  density = $state<DensityMode>('comfortable');
  animations = $state<MotionMode>('on');
  ribbonMode = $state<'full' | 'simplified'>('full');
  ribbonCollapsed = $state(false);
  activeRibbonTab = $state<RibbonTab>('home');
  uiMode = $state<UiMode>('simple');
  autoRead = $state(false);
  readingAloud = $state(false);
  viewDefaults = $state<ShowFlags>({
    toolCalls: true,
    skillLoads: true,
    subAgents: true,
    notifications: true,
    sessionEvents: false,
    compactTools: false,
  });

  // Window & pane geometry (workspace.json)
  winWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1600);
  winHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 960);
  leftWidth = $state(DEFAULT_LEFT_WIDTH);
  rightWidth = $state(DEFAULT_RIGHT_WIDTH);
  leftRail = $state(false);
  rightCollapsed = $state(true);
  maxPrev = $state<{ leftRail: boolean; rightCollapsed: boolean } | null>(null);
  leftMode = $state<LeftMode>('sessions');
  rightTab = $state<RightTab>('artifacts');
  artifactsUnseen = $state(false);
  draggingSplitter = $state<'left' | 'right' | null>(null);

  // Left pane search (kept per mode)
  sessionsQuery = $state('');
  workQuery = $state('');

  // Tabs
  tabs = $state<WorkspaceTab[]>([]);
  activeTabId = $state<string | null>(null);
  closedTabs = $state<WorkspaceTab[]>([]);
  selectedPolicy = $state<'read-only' | 'scoped' | 'allow-all'>('allow-all');
  selectedModel = $state('auto');

  // Menus, drawers, banners, dialogs
  fileMenuOpen = $state(false);
  accountMenuOpen = $state(false);
  allTabsMenuOpen = $state(false);
  attentionOpen = $state(false);
  setupBannerVisible = $state(false);
  setupBannerMessage = $state('');
  modal = $state<ModalConfig | null>(null);
  toastText = $state<string | null>(null);

  // Attention / status counts
  runningClassic = $state(0);
  runningAcp = $state(0);
  pendingQuestions = $state(0);
  pendingPermissions = $state(0);
  failedCount = $state(0);
  stalledCount = $state(0);
  finishedCount = $state(0);
  waitingSubAgents = $state(0);
  sourcesDown = $state<string[]>([]);
  activeContextPct = $state<number | null>(null);
  accountLogin = $state<string | null>(null);
  quotaSummary = $state<string | null>(null);
  workTypes = $state<WorkTypeSummary[]>([]);

  // Screen reader live regions (A11Y-05, max 1 msg / 2 s)
  srPolite = $state('');
  srAssertive = $state('');
  private lastSrAt = 0;

  // Internal timers & state
  private globalTimer: ReturnType<typeof setTimeout> | null = null;
  private workspaceTimer: ReturnType<typeof setTimeout> | null = null;
  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private hotkeyMem: LayoutHotkeyMemory = { lastPreset: null, lastAt: 0, prevPanes: null };
  private paneLastFocus = new Map<string, HTMLElement>();
  private stateFrozen = false;
  private rawGlobal: Record<string, unknown> = {};
  private rawWorkspace: Record<string, unknown> = {};

  layout = $derived<ComputedLayout>(
    computeLayout(
      this.winWidth,
      this.winHeight,
      this.leftWidth,
      this.rightWidth,
      this.leftRail,
      this.rightCollapsed,
    ),
  );

  effectiveRibbonSimplified = $derived(
    this.ribbonMode === 'simplified' || this.layout.forceSimplifiedRibbon,
  );

  activeTab = $derived(
    this.activeTabId ? this.tabs.find((t) => t.id === this.activeTabId) ?? null : null,
  );

  isMaximized = $derived(this.leftRail && this.rightCollapsed && this.maxPrev !== null);

  commandContext = $derived<CommandContext>({
    uiMode: this.uiMode,
    theme: this.theme,
    hasActiveSession: this.activeTab?.kind === 'session',
    activeTurnRunning: Boolean(this.activeTab?.running),
    queueLength: 0,
    hasReportIssueUrl: Boolean(this.reportIssueUrl),
    hasUpdateUrl: Boolean(this.updateUrl),
    signedIn: Boolean(this.accountLogin),
    leftRail: this.leftRail,
    rightCollapsed: this.rightCollapsed,
  });

  async init(): Promise<void> {
    try {
      const cfg = await call<Record<string, unknown>>('get_config');
      const [glob, ws, mru, wts] = await Promise.all([
        call<Record<string, unknown>>('get_global'),
        call<Record<string, unknown>>('get_workspace'),
        call<{ recent?: RecentWorkspace[] }>('list_workspaces').catch(() => ({ recent: [] })),
        call<WorkTypeSummary[]>('work_types_list').catch(() => []),
      ]);

      this.rawGlobal = glob ?? {};
      this.rawWorkspace = ws ?? {};

      this.version = String(cfg.version ?? '1.0.0');
      this.engineName = String(cfg.engineName ?? 'Antigravity CLI');
      this.shHome = String(cfg.shHome ?? '~\\.simple-harness');
      this.workspace = String(cfg.workspace ?? '');
      this.workspaceName = String(cfg.workspaceName ?? 'Simple Harness');
      this.maxConcurrent = Number(cfg.maxConcurrent ?? 4);
      this.updateUrl = String(cfg.updateUrl ?? '');
      const eng = (cfg.engine ?? {}) as Record<string, unknown>;
      this.engineVersion = typeof eng.version === 'string' ? eng.version : null;
      this.engineOk = Boolean(eng.found && eng.version_ok);
      if (!this.engineOk) {
        this.setupBannerVisible = true;
        this.setupBannerMessage =
          typeof eng.error === 'string'
            ? eng.error
            : 'Some core requirements are missing…';
      }

      this.recentWorkspaces = Array.isArray(mru?.recent) ? mru.recent.slice(0, 8) : [];
      this.workTypes = Array.isArray(wts) ? wts : [];

      // Restore global state
      const th = glob.theme;
      if (th === 'classic' || th === 'light' || th === 'dark' || th === 'hc') {
        this.theme = th;
      }
      if (typeof glob.zoom === 'number') this.zoom = glob.zoom;
      if (glob.density === 'compact' || glob.density === 'comfortable') {
        this.density = glob.density;
      }
      if (glob.animations === 'system' || glob.animations === 'on' || glob.animations === 'off') {
        this.animations = glob.animations;
      }
      if (glob.ribbonMode === 'full' || glob.ribbonMode === 'simplified') {
        this.ribbonMode = glob.ribbonMode;
      }
      this.ribbonCollapsed = Boolean(glob.ribbonCollapsed);
      this.autoRead = Boolean(glob.autoRead);
      if (glob.uiMode === 'simple' || glob.uiMode === 'power') {
        this.uiMode = glob.uiMode;
      }
      if (glob.viewDefaults && typeof glob.viewDefaults === 'object') {
        this.viewDefaults = {
          ...this.viewDefaults,
          ...(glob.viewDefaults as Partial<ShowFlags>),
        };
      }
      const extras = glob.profileExtras as Record<string, unknown> | undefined;
      if (extras && typeof extras.reportIssueUrl === 'string') {
        this.reportIssueUrl = extras.reportIssueUrl;
      }

      // Restore workspace state (WIN-13: right pane always starts collapsed; only session/terminal/edited drafts restore)
      const widths = ws.widths as { left?: number; right?: number } | undefined;
      if (widths?.left) this.leftWidth = widths.left;
      if (widths?.right) this.rightWidth = widths.right;
      this.leftRail = Boolean(ws.leftRail);
      this.rightCollapsed = true;
      if (ws.leftMode === 'sessions' || ws.leftMode === 'work') {
        this.leftMode = ws.leftMode;
      }
      if (Array.isArray(ws.tabs)) {
        this.tabs = filterRestorableTabs(ws.tabs as WorkspaceTab[]);
      }
      if (typeof ws.active === 'string' && this.tabs.some((t) => t.id === ws.active)) {
        this.activeTabId = ws.active;
      } else if (this.tabs.length > 0) {
        this.activeTabId = this.tabs[0].id;
      }

      this.applyDomTheme();
      await this.applyZoom(this.zoom, false);

      await listenSh((events) => {
        for (const ev of events) {
          this.onBackendEvent(ev);
        }
      });

      await onCloseRequested(async (ev) => {
        ev.preventDefault();
        await this.requestClose('close');
      });

      this.ready = true;
      setTimeout(() => {
        this.showSplash = false;
      }, 280);
    } catch (e) {
      this.fatalError = String(e);
      this.showSplash = false;
    }
  }

  onBackendEvent(ev: { kind: string; [key: string]: unknown }): void {
    if (ev.kind === 'link-offer' && typeof ev.url === 'string') {
      this.showToast(`Blocked navigation to ${ev.url}`);
    }
  }

  applyDomTheme(): void {
    if (typeof document === 'undefined') return;
    const html = document.documentElement;
    html.dataset.theme = this.theme;
    html.dataset.density = this.density;
    html.dataset.motion = this.animations;
    html.style.setProperty('--uz', String(1 / this.zoom));
  }

  async setTheme(theme: ThemeName): Promise<void> {
    this.theme = theme;
    this.applyDomTheme();
    await setTitlebarTheme(theme).catch(() => {});
    this.scheduleSaveGlobal();
    this.announce(`Theme changed to ${theme}`);
  }

  setDensity(density: DensityMode): void {
    this.density = density;
    this.applyDomTheme();
    this.scheduleSaveGlobal();
  }

  setAnimations(mode: MotionMode): void {
    this.animations = mode;
    this.applyDomTheme();
    this.scheduleSaveGlobal();
  }

  setUiMode(mode: UiMode): void {
    this.uiMode = mode;
    if (mode === 'simple' && this.activeRibbonTab === 'automate') {
      this.activeRibbonTab = 'home';
    }
    this.scheduleSaveGlobal();
    this.announce(`Layout switched to ${mode}`);
  }

  async applyZoom(factor: number, save = true): Promise<void> {
    const applied = await setNativeZoom(factor).catch(() => factor);
    this.zoom = applied;
    this.applyDomTheme();
    await embedAction('hide').catch(() => {});
    if (save) this.scheduleSaveGlobal();
  }

  async zoomStep(dir: 1 | -1): Promise<void> {
    await this.applyZoom(stepZoom(this.zoom, dir));
  }

  async zoomReset(): Promise<void> {
    await this.applyZoom(1.0);
  }

  toggleLeftPane(): void {
    this.leftRail = !this.leftRail;
    this.maxPrev = null;
    this.afterPaneChange();
  }

  toggleRightPane(tab?: RightTab): void {
    if (tab) {
      this.rightTab = tab;
      if (tab === 'artifacts') this.artifactsUnseen = false;
      this.rightCollapsed = false;
    } else {
      this.rightCollapsed = !this.rightCollapsed;
    }
    this.maxPrev = null;
    this.afterPaneChange();
  }

  toggleMaximize(): void {
    if (this.isMaximized && this.maxPrev) {
      this.leftRail = this.maxPrev.leftRail;
      this.rightCollapsed = this.maxPrev.rightCollapsed;
      this.maxPrev = null;
    } else {
      this.maxPrev = { leftRail: this.leftRail, rightCollapsed: this.rightCollapsed };
      this.leftRail = true;
      this.rightCollapsed = true;
    }
    this.afterPaneChange();
  }

  resetLayout(): void {
    this.leftWidth = DEFAULT_LEFT_WIDTH;
    this.rightWidth = DEFAULT_RIGHT_WIDTH;
    this.leftRail = false;
    this.rightCollapsed = false;
    this.maxPrev = null;
    this.afterPaneChange();
    this.announce('Layout reset');
  }

  applyPreset(preset: LayoutPreset): void {
    const res = applyLayoutPreset(
      preset,
      { leftRail: this.leftRail, rightCollapsed: this.rightCollapsed },
      this.hotkeyMem,
      Date.now(),
    );
    this.hotkeyMem = res.memory;
    this.leftRail = res.next.leftRail;
    this.rightCollapsed = res.next.rightCollapsed;
    this.maxPrev = null;
    this.afterPaneChange();
  }

  cyclePreset(backwards = false): void {
    const next = cycleLayoutPreset(
      { leftRail: this.leftRail, rightCollapsed: this.rightCollapsed },
      backwards,
    );
    this.leftRail = next.leftRail;
    this.rightCollapsed = next.rightCollapsed;
    this.maxPrev = null;
    this.afterPaneChange();
  }

  setLeftWidth(px: number): void {
    this.leftWidth = clampLeftWidth(px, this.winWidth);
    this.scheduleSaveWorkspace();
  }

  setRightWidth(px: number): void {
    this.rightWidth = clampRightWidth(px, this.winWidth);
    this.scheduleSaveWorkspace();
  }

  setLeftMode(mode: LeftMode): void {
    this.leftMode = mode;
    this.scheduleSaveWorkspace();
  }

  selectRibbonTab(tab: RibbonTab): void {
    this.activeRibbonTab = tab;
    if (this.ribbonCollapsed) {
      this.ribbonCollapsed = false;
      this.scheduleSaveGlobal();
    }
  }

  toggleRibbonCollapsed(): void {
    this.ribbonCollapsed = !this.ribbonCollapsed;
    this.scheduleSaveGlobal();
  }

  setRibbonMode(mode: 'full' | 'simplified'): void {
    this.ribbonMode = mode;
    this.scheduleSaveGlobal();
  }

  closeAllMenus(): void {
    this.fileMenuOpen = false;
    this.accountMenuOpen = false;
    this.allTabsMenuOpen = false;
  }

  // Tab operations (TAB-01..TAB-09)
  openNewDraft(): void {
    const id = `new-${Date.now()}`;
    const tab: WorkspaceTab = { id, kind: 'draft', title: 'New session', edited: false };
    this.tabs = [...this.tabs, tab];
    this.selectTab(id);
    this.scheduleSaveWorkspace();
  }

  openViewTab(viewId: string, title: string): void {
    const existing = this.tabs.find((t) => t.kind === 'view' && t.viewId === viewId);
    if (existing) {
      this.selectTab(existing.id);
      return;
    }
    const id = `view-${viewId}`;
    this.tabs = [...this.tabs, { id, kind: 'view', viewId, title }];
    this.selectTab(id);
  }

  selectTab(id: string): void {
    const t0 = typeof performance !== 'undefined' ? performance.now() : 0;
    this.activeTabId = id;
    this.allTabsMenuOpen = false;
    this.scheduleSaveWorkspace();
    if (typeof window !== 'undefined') {
      const w = window as unknown as { __shPerf?: Record<string, number>[] };
      w.__shPerf = w.__shPerf ?? [];
      w.__shPerf.push({
        total: Math.round((performance.now() - t0) * 100) / 100,
        load: 0,
        scan: 0,
        render: 0,
        links: 0,
      });
    }
  }

  closeTab(id: string): void {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;

    if (tab.running || tab.kind === 'terminal') {
      const body =
        tab.kind === 'terminal'
          ? 'Close this terminal tab? Its terminal process ends.'
          : 'A turn is running. Close the tab? The turn keeps running in the background.';
      this.modal = {
        id: 'close-tab-confirm',
        title: 'Close tab',
        body,
        buttons: [
          { id: 'close', label: 'Close tab', danger: true, defaultFocus: true },
          { id: 'cancel', label: 'Cancel' },
        ],
        onResult: (btn) => {
          this.modal = null;
          if (btn === 'close') this.doCloseTab(id);
        },
      };
      return;
    }
    this.doCloseTab(id);
  }

  private doCloseTab(id: string): void {
    const idx = this.tabs.findIndex((t) => t.id === id);
    if (idx < 0) return;
    const [removed] = this.tabs.splice(idx, 1);
    this.tabs = [...this.tabs];
    this.closedTabs = pushClosedTab(this.closedTabs, removed);
    if (this.activeTabId === id) {
      const next = this.tabs[Math.min(idx, this.tabs.length - 1)] ?? null;
      this.activeTabId = next ? next.id : null;
    }
    this.scheduleSaveWorkspace();
  }

  reopenClosedTab(): void {
    if (this.closedTabs.length === 0) return;
    const [tab, ...rest] = this.closedTabs;
    this.closedTabs = rest;
    this.tabs = [...this.tabs, tab];
    this.selectTab(tab.id);
    this.scheduleSaveWorkspace();
  }

  closeOtherTabs(keepId: string): void {
    const keep = this.tabs.find((t) => t.id === keepId);
    if (!keep) return;
    this.tabs = [keep];
    this.activeTabId = keep.id;
    this.scheduleSaveWorkspace();
  }

  renameTabPrompt(id: string): void {
    const tab = this.tabs.find((t) => t.id === id);
    if (!tab) return;
    this.modal = {
      id: 'rename-tab',
      title: 'Rename session',
      body: 'Enter a local display name for this tab:',
      inputLabel: 'Name',
      inputValue: tab.title,
      buttons: [
        { id: 'save', label: 'Rename', primary: true, defaultFocus: true },
        { id: 'cancel', label: 'Cancel' },
      ],
      onResult: (btn, val) => {
        this.modal = null;
        if (btn === 'save' && val && val.trim()) {
          this.tabs = this.tabs.map((t) => (t.id === id ? { ...t, title: val.trim() } : t));
          this.scheduleSaveWorkspace();
        }
      },
    };
  }

  togglePinTab(id: string): void {
    this.tabs = this.tabs.map((t) => (t.id === id ? { ...t, pinned: !t.pinned } : t));
    this.scheduleSaveWorkspace();
  }

  reorderTab(from: number, to: number): void {
    this.tabs = reorderTabs(this.tabs, from, to);
    this.scheduleSaveWorkspace();
  }

  moveActiveTabBy(delta: -1 | 1): void {
    this.tabs = moveActiveTab(this.tabs, this.activeTabId, delta);
    this.scheduleSaveWorkspace();
  }

  cycleTabBy(delta: -1 | 1): void {
    const id = cycleActiveTab(this.tabs, this.activeTabId, delta);
    if (id) this.selectTab(id);
  }

  selectTabDigit(digit: number): void {
    const id = selectTabByDigit(this.tabs, digit);
    if (id) this.selectTab(id);
  }

  // WIN-14 / WIN-15: Close with running turns confirmation
  async requestClose(verb: 'close' | 'exit' | 'restart'): Promise<void> {
    await call('close_ack').catch(() => {});
    const totalRunning = this.runningClassic + this.runningAcp;
    if (totalRunning === 0) {
      await this.flushSaves();
      await call('set_closing', { on: true, asksClosed: verb !== 'restart' }).catch(() => {});
      if (verb === 'restart') {
        await call('restart_app').catch(() => {});
      }
      await closeWindow();
      return;
    }

    const capVerb = verb[0].toUpperCase() + verb.slice(1);
    const title = `${totalRunning} ${totalRunning === 1 ? 'turn is' : 'turns are'} running`;
    const onlyAcp = this.runningClassic === 0 && this.runningAcp > 0;
    const buttons = onlyAcp
      ? [
          { id: 'stop', label: `${capVerb} anyway`, danger: true, defaultFocus: true },
          { id: 'cancel', label: 'Cancel' },
        ]
      : [
          { id: 'finish', label: `Let them finish and ${verb}`, primary: true, defaultFocus: true },
          { id: 'stop', label: `Stop them and ${verb}`, danger: true },
          { id: 'cancel', label: 'Cancel' },
        ];

    this.modal = {
      id: 'turns-running',
      title,
      ariaLabel: 'Turns are running',
      body: onlyAcp
        ? 'Active ACP turns stop when the window closes; what they did so far stays.'
        : 'Classic turns can keep running in the background; ACP turns stop either way.',
      buttons,
      onResult: async (btn) => {
        this.modal = null;
        if (btn === 'cancel') return;
        await this.flushSaves();
        await call('set_closing', { on: true, asksClosed: verb !== 'restart' }).catch(() => {});
        if (verb === 'restart') {
          await call('restart_app').catch(() => {});
        }
        await closeWindow();
      },
    };
  }

  // Command dispatch from QAT, Ribbon, File menu, shortcuts
  async runCommand(id: string): Promise<void> {
    this.closeAllMenus();
    switch (id) {
      case 'session.new':
        this.openNewDraft();
        break;
      case 'file.open_folder': {
        const picked = await pickDialog('folder', this.workspace, 'Open project folder');
        if (picked[0]) {
          await call('open_workspace', { path: picked[0] }).catch((e) =>
            this.showToast(`Could not open folder: ${String(e)}`),
          );
        }
        break;
      }
      case 'file.reveal_folder':
        if (this.workspace) {
          await call('reveal', { path: this.workspace }).catch(() => {});
        }
        break;
      case 'view.theme.classic':
        await this.setTheme('classic');
        break;
      case 'view.theme.light':
        await this.setTheme('light');
        break;
      case 'view.theme.dark':
        await this.setTheme('dark');
        break;
      case 'view.theme.hc':
        await this.setTheme('hc');
        break;
      case 'layout.left_pane':
        this.toggleLeftPane();
        break;
      case 'layout.right_pane':
        this.toggleRightPane();
        break;
      case 'layout.maximize':
        this.toggleMaximize();
        break;
      case 'layout.reset':
        this.resetLayout();
        break;
      case 'layout.simple':
        this.setUiMode('simple');
        break;
      case 'layout.power':
        this.setUiMode('power');
        break;
      case 'view.ribbon_collapse':
        this.toggleRibbonCollapsed();
        break;
      case 'view.autoread':
        this.autoRead = !this.autoRead;
        this.scheduleSaveGlobal();
        break;
      case 'file.settings':
        this.openViewTab('settings', 'Settings');
        break;
      case 'help.shortcuts':
        this.openViewTab('shortcuts', 'Keyboard shortcuts');
        break;
      case 'help.doctor':
        this.openViewTab('doctor', 'Doctor');
        break;
      case 'library.skills':
        this.openViewTab('skills', 'Skills hub');
        break;
      case 'library.agents':
        this.openViewTab('agents', 'Custom agents');
        break;
      case 'help.about':
        this.modal = {
          id: 'about',
          title: 'About Simple Harness',
          body: `Simple Harness v${this.version}\nBackend: ${this.backendLabel}\nEngine: ${this.engineName}${this.engineVersion ? ` ${this.engineVersion}` : ''}\nHome: ${this.shHome}\nWorkspace: ${this.workspace}`,
          buttons: [{ id: 'ok', label: 'Close', primary: true, defaultFocus: true }],
          onResult: () => {
            this.modal = null;
          },
        };
        break;
      case 'help.getting_started':
      case 'help.guide':
        this.toggleRightPane('help');
        break;
      case 'session.close_tab':
        if (this.activeTabId) this.closeTab(this.activeTabId);
        break;
      case 'session.reopen_tab':
        this.reopenClosedTab();
        break;
      case 'session.rename':
        if (this.activeTabId) this.renameTabPrompt(this.activeTabId);
        break;
      case 'session.pin':
        if (this.activeTabId) this.togglePinTab(this.activeTabId);
        break;
      case 'attention.open':
        this.attentionOpen = !this.attentionOpen;
        break;
      case 'file.exit':
        await this.requestClose('exit');
        break;
      default:
        this.showToast(`Command "${id}" is scheduled for an upcoming milestone.`);
        break;
    }
  }

  // A11Y-01: F6 / Shift+F6 pane focus cycle
  cyclePaneFocus(backwards = false): void {
    if (typeof document === 'undefined') return;
    const regions = Array.from(document.querySelectorAll<HTMLElement>('[data-pane]')).filter(
      (el) => el.offsetParent !== null && !el.hasAttribute('hidden'),
    );
    if (regions.length === 0) return;

    const activeEl = document.activeElement as HTMLElement | null;
    const curIdx = regions.findIndex((r) => activeEl && r.contains(activeEl));
    if (curIdx >= 0 && activeEl) {
      const key = regions[curIdx].dataset.pane ?? String(curIdx);
      this.paneLastFocus.set(key, activeEl);
    }
    const nextIdx =
      curIdx < 0
        ? 0
        : (curIdx + (backwards ? -1 : 1) + regions.length) % regions.length;
    const targetRegion = regions[nextIdx];
    const key = targetRegion.dataset.pane ?? String(nextIdx);
    const remembered = this.paneLastFocus.get(key);
    if (remembered && targetRegion.contains(remembered) && remembered.offsetParent !== null) {
      remembered.focus();
      return;
    }
    const firstFocusable = targetRegion.querySelector<HTMLElement>(
      'button:not(:disabled), input:not(:disabled), select:not(:disabled), [tabindex="0"]',
    );
    (firstFocusable ?? targetRegion).focus();
  }

  announce(message: string, assertive = false): void {
    const now = Date.now();
    if (now - this.lastSrAt < 2000 && !assertive) return;
    this.lastSrAt = now;
    if (assertive) {
      this.srAssertive = message;
    } else {
      this.srPolite = message;
    }
  }

  showToast(message: string): void {
    this.toastText = message;
    this.announce(message);
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toastText = null;
    }, 4500);
  }

  private afterPaneChange(): void {
    embedAction('hide').catch(() => {});
    this.scheduleSaveWorkspace();
  }

  private buildGlobalSnapshot(): Record<string, unknown> {
    return {
      ...this.rawGlobal,
      theme: this.theme,
      zoom: this.zoom,
      density: this.density,
      animations: this.animations,
      ribbonMode: this.ribbonMode,
      ribbonCollapsed: this.ribbonCollapsed,
      uiMode: this.uiMode,
      autoRead: this.autoRead,
      viewDefaults: { ...this.viewDefaults },
    };
  }

  private buildWorkspaceSnapshot(): Record<string, unknown> {
    return {
      ...this.rawWorkspace,
      tabs: this.tabs,
      active: this.activeTabId,
      widths: { left: this.leftWidth, right: this.rightWidth },
      leftRail: this.leftRail,
      rightCollapsed: this.rightCollapsed,
      maxPrev: this.maxPrev,
      leftMode: this.leftMode,
    };
  }

  scheduleSaveGlobal(): void {
    if (!this.ready || this.stateFrozen) return;
    if (this.globalTimer) clearTimeout(this.globalTimer);
    this.globalTimer = setTimeout(() => {
      call('save_global', { state: this.buildGlobalSnapshot() }).catch(() => {});
    }, 600);
  }

  scheduleSaveWorkspace(): void {
    if (!this.ready || this.stateFrozen) return;
    if (this.workspaceTimer) clearTimeout(this.workspaceTimer);
    this.workspaceTimer = setTimeout(() => {
      call('save_workspace', { state: this.buildWorkspaceSnapshot() }).catch(() => {});
    }, 600);
  }

  async flushSaves(): Promise<void> {
    if (!this.ready || this.stateFrozen) return;
    if (this.globalTimer) clearTimeout(this.globalTimer);
    if (this.workspaceTimer) clearTimeout(this.workspaceTimer);
    await Promise.all([
      call('save_global', { state: this.buildGlobalSnapshot() }).catch(() => {}),
      call('save_workspace', { state: this.buildWorkspaceSnapshot() }).catch(() => {}),
    ]);
  }
}

export const store = new AppStore();
