import {
  call,
  closeWindow,
  embedAction,
  listenSh,
  listenShell,
  onCloseRequested,
  pickDialog,
  ptyClose,
  setNativeZoom,
  setTitlebarTheme,
  shellRun,
  shellStop,
  type ShellEvent,
} from './api.ts';
import type { CommandContext } from './commands.ts';
import { classifyError, type ClassifiedError } from './errors.ts';
import {
  applyLayoutPreset,
  clampContextMenuPos,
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
  classifyLink,
  extractTurnArtifacts,
  isProgramOrScriptPath,
  type ArtifactEntry,
} from './artifacts.ts';
import {
  buildAttentionRows,
  STALL_ATTENTION_MS,
  type AttentionRow,
} from './attention.ts';
import {
  buildStartHereSteps,
  HANDOFF_PROMPT,
  selectStartupHints,
  type SessionContextReading,
  type StartHereState,
  type StartHereStep,
} from './guidance.ts';
import {
  exportConversationMarkdown,
  foldEvents,
  formatPromptWithChips,
  normalizeModelAndEffort,
  stripAttachedHeaderForDisplay,
  type AccountProfile,
  type AccountStatus,
  type ContextChip,
  type ConvEvent,
  type ModelOption,
  type QueueItem,
  type QueueSnapshot,
  type QuotaBucketInfo,
  type SessionInfo,
  type ShellBlock,
} from './model.ts';
import {
  parseReadOnlyFallbackQuestion,
  type ChoiceStyle,
  type OpenAsk,
  type OpenPermission,
} from './permissions.ts';
import { deriveSubagents, type RelayInfo } from './subagents.ts';
import {
  cycleActiveTab,
  filterRestorableTabs,
  moveActiveTab,
  pushClosedTab,
  reorderTabs,
  selectTabByDigit,
  type WorkspaceTab,
} from './tabs.ts';
import type { SettingsPageId } from './palette.ts';
import type { UiMode } from './uimode.ts';
import {
  nextBackoffSeconds,
  type GitRepoRow,
  type MyItemRow,
  type WorkSectionState,
} from './work.ts';

export type ThemeName = 'light' | 'dark';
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
  enabled?: boolean;
  placement?: string;
  refreshMinutes?: number;
  budgetSeconds?: number;
  trusted?: boolean;
  needsReview?: boolean;
  hasItems?: boolean;
  secrets?: { name: string; label?: string; required?: boolean; set: boolean; fingerprint?: string }[];
  def?: Record<string, unknown>;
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

export interface SessionMeta {
  hosted?: boolean;
  policy?: 'read-only' | 'scoped' | 'allow-all';
  model?: string;
  effort?: string;
  agent?: string;
  cwd?: string;
  name?: string;
  engine?: 'acp' | 'p';
  sentAt?: number;
  conversationId?: string;
}

export interface ConvState {
  events: ConvEvent[];
  offset: number;
  start: number;
  size: number;
  truncated: boolean;
  streamingDelta: string;
  lastEventAt: number;
  error: ClassifiedError | null;
  lastPrompt: string;
}

export interface SearchHit {
  id: string;
  name: string;
  matches: { role: string; step: number; snippet: string; created_at: string }[];
}

export interface ToastNotice {
  text: string;
  severity: 'info' | 'ok' | 'warn' | 'error';
  actionLabel?: string;
  onAction?: () => void;
}

function emptyConv(): ConvState {
  return {
    events: [],
    offset: 0,
    start: 0,
    size: 0,
    truncated: false,
    streamingDelta: '',
    lastEventAt: 0,
    error: null,
    lastPrompt: '',
  };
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
  shHome = $state('~\\.omega');
  workspace = $state('');
  workspaceName = $state('Omega Agent');
  defaultCwd = $state('');
  maxConcurrent = $state(4);
  recentWorkspaces = $state<RecentWorkspace[]>([]);
  folderPresets = $state<string[]>([]);
  updateUrl = $state('');
  reportIssueUrl = $state('');

  // Models & efforts (ENG-14..16)
  discoveredModels = $state<ModelOption[]>([
    { id: 'auto', label: 'Auto (default)', group: 'top', price: '' },
  ]);
  efforts = $state<string[]>(['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']);

  // Appearance & chrome (global.json)
  theme = $state<ThemeName>('light');
  encourageParallelTools = $state(true);
  zoom = $state(1.0);
  density = $state<DensityMode>('comfortable');
  animations = $state<MotionMode>('on');
  ribbonMode = $state<'full' | 'simplified'>('full');
  ribbonCollapsed = $state(false);
  activeRibbonTab = $state<RibbonTab>('home');
  uiMode = $state<UiMode>('simple');
  autoRead = $state(false);
  readingAloud = $state(false);
  speakingMsgId = $state<string | null>(null);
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
  composerH = $state(0);

  // Sessions & conversations (M2)
  sessions = $state<SessionInfo[]>([]);
  sessionsTotal = $state(0);
  sessionLimit = $state(150);
  pinnedSessions = $state<string[]>([]);
  sessionMeta = $state<Record<string, SessionMeta>>({});
  sessionsQuery = $state('');
  workQuery = $state('');
  searchHits = $state<SearchHit[]>([]);
  searchingConversations = $state(false);
  engineFilter = $state<'all' | 'p' | 'acp'>('all');

  conversations = $state<Record<string, ConvState>>({});
  queues = $state<Record<string, QueueSnapshot>>({});
  shellBlocks = $state<Record<string, ShellBlock[]>>({});
  promptHistory = $state<Record<string, string[]>>({});
  composerChips = $state<Record<string, ContextChip[]>>({});
  composerDrafts = $state<Record<string, string>>({});
  accountConflict = $state<{
    previousId: string;
    previousEmail: string;
    previousLabel: string;
    externalId: string;
    externalEmail: string;
    externalLabel: string;
  } | null>(null);
  draftSettings = $state<
    Record<
      string,
      {
        cwd: string;
        name: string;
        nameEdited: boolean;
        policy: 'read-only' | 'scoped' | 'allow-all';
        model: string;
        effort: string;
        agent: string;
        engine: 'acp' | 'p';
      }
    >
  >({});

  // M3: Permissions, Questions, Inbox, Relays, ACP warm pool
  openPermissions = $state<OpenPermission[]>([]);
  savedPermRules = $state<string[]>([]);
  openAsks = $state<OpenAsk[]>([]);
  dismissedFallbackAsks = $state<Record<string, boolean>>({});
  inboxMessages = $state<Record<string, { id: string; text: string; created: number }[]>>({});
  relays = $state<RelayInfo[]>([]);
  acpWarmIds = $state<string[]>([]);
  choiceStyle = $state<ChoiceStyle>('1.');
  askTimeoutMin = $state(30);
  askMode = $state<'on' | 'off'>('on');
  defaultEngine = $state<'acp' | 'p'>('acp');
  relayNotify = $state<'prompt' | 'inbox' | 'off'>('prompt');
  activeSessionEngine = $state<Record<string, 'acp' | 'p'>>({});

  // M4: Context gauge, prompt cache, agy usage quota, large sessions, Attention Center & guidance
  contextMap = $state<Record<string, SessionContextReading>>({});
  quotaLow = $state(false);
  quotaTooltip = $state('');
  historyChunkMB = $state<6 | 25 | 0>(6);
  showStartHere = $state(true);
  startHereState = $state<StartHereState>({
    signedIn: false,
    policyChosen: false,
    projectOpened: false,
    sessionStarted: false,
    skillOrConnectorTried: false,
    automationCreated: false,
  });
  hintsOpen = $state(false);
  hintsEnabled = $state(true);
  seenHints = $state<string[]>([]);
  whatsNewOpen = $state(false);
  upgradedFromVersion = $state('');
  handoffSourceId = $state<string | null>(null);

  // M5: Right pane artifacts & viewer routing
  artifactList = $state<ArtifactEntry[]>([]);
  activeArtifact = $state<ArtifactEntry | null>(null);
  keepArtifactOpen = $state(false);
  terminalChatLines = $state(200);
  linkContextMenu = $state<{
    x: number;
    y: number;
    href: string;
    label?: string;
    cwd?: string;
    sessionId?: string;
  } | null>(null);
  /** Reactive running status & live phase for all sessions (including background Terminal Coach). */
  runningSessions = $state<Record<string, { startedAt: number; phase: string }>>({});
  /** External `agy.exe` / TUI lock map keyed by conversationId (`Items 1C & 3`). */
  externalLocks = $state<Record<string, { locked: boolean; source: string; pids: number[] }>>({});
  /** Session tab IDs explicitly force-unlocked by the user while an external lock is present. */
  forceUnlocked = $state<Record<string, boolean>>({});
  /** Voice dictation preferences & streaming event bus. */
  voiceEngine = $state<'auto' | 'whisper' | 'windows' | 'macos' | 'native'>('auto');
  voicePythonPath = $state('');
  voiceEventSeq = $state(0);
  lastVoiceEvent = $state<{
    kind: string;
    id: string;
    state?: string;
    engine?: string;
    device?: string;
    detail?: string;
    text?: string;
  } | null>(null);
  voiceHotkeySeq = $state(0);
  lastVoiceHotkey = $state<{ code: string; pressed: boolean } | null>(null);
  private extLockTimer: ReturnType<typeof setInterval> | null = null;
  private extLockPollBusy = false;
  /** Per-tab chat scroll position and composer caret (preserved across tab switches). */
  tabScrollState: Record<string, { scrollTop: number; stickToBottom: boolean }> = {};
  tabCaretState: Record<string, { start: number; end: number }> = {};
  /** Explicit scroll-to-bottom signal (e.g., when user sends a new prompt). */
  scrollBottomSeq = $state(0);
  scrollBottomTabId = $state('');

  // Tabs
  tabs = $state<WorkspaceTab[]>([]);
  activeTabId = $state<string | null>(null);
  closedTabs = $state<WorkspaceTab[]>([]);
  selectedPolicy = $state<'read-only' | 'scoped' | 'allow-all'>('allow-all');
  selectedModel = $state('auto');
  selectedEffort = $state('');
  selectedAgent = $state('');
  findOpen = $state(false);
  findQuery = $state('');
  startingDraftId = $state<string | null>(null);
  lastEscAt = 0;

  // M9: Settings, Palette, Automations, Profile Import & Instructions
  settingsPage = $state<SettingsPageId>('general');
  paletteOpen = $state(false);
  automationsOpen = $state(false);
  profileImportOpen = $state(false);
  setupWizardOpen = $state(false);
  instructions = $state<{
    global: { standing: string; startup: string };
    categories: Record<string, { standing: string; startup: string }>;
  }>({
    global: { standing: '', startup: '' },
    categories: {},
  });
  fileMenuOpen = $state(false);
  accountMenuOpen = $state(false);
  allTabsMenuOpen = $state(false);
  attentionOpen = $state(false);
  setupBannerVisible = $state(false);
  setupBannerMessage = $state('');
  modal = $state<ModalConfig | null>(null);
  toast = $state<ToastNotice | null>(null);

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
  accountLabel = $state<string | null>(null);
  accountAuthMethod = $state<string | null>(null);
  activeAccountId = $state<string | null>(null);
  accountProfiles = $state<AccountProfile[]>([]);
  accountBusy = $state(false);
  quotaSummary = $state<string | null>(null);
  quotaEntries = $state<QuotaBucketInfo[]>([]);
  workTypes = $state<WorkTypeSummary[]>([]);

  // M7 & M8: Work mode, connectors, triage & work notifications state
  gitRepos = $state<GitRepoRow[]>([]);
  myItems = $state<MyItemRow[]>([]);
  workSections = $state<Record<string, WorkSectionState>>({});
  workFailures = $state<Record<string, number>>({});
  triageEntries = $state<Record<string, { state: string; setAt?: number }>>({});
  workNotifications = $state<
    Record<string, { typeId: string; label: string; count: number; latestTitle: string; latestAt: number; newestId?: string }>
  >({});
  notifyWorkToasts = $state(true);
  private workRetryTimers = new Map<string, ReturnType<typeof setTimeout>>();

  // Screen reader live regions (A11Y-05, max 1 msg / 2 s)
  srPolite = $state('');
  srAssertive = $state('');
  private lastSrAt = 0;

  // Internal timers & state
  private globalTimer: ReturnType<typeof setTimeout> | null = null;
  private workspaceTimer: ReturnType<typeof setTimeout> | null = null;
  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private pollTimer: ReturnType<typeof setInterval> | null = null;
  private hotkeyMem: LayoutHotkeyMemory = { lastPreset: null, lastAt: 0, prevPanes: null };
  private paneLastFocus = new Map<string, HTMLElement>();
  private stateFrozen = false;
  private rawGlobal: Record<string, unknown> = {};
  private rawWorkspace: Record<string, unknown> = {};
  private shellRunToTab = new Map<string, string>();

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

  activeQueue = $derived<QueueSnapshot | null>(
    this.activeTabId ? this.queues[this.activeTabId] ?? null : null,
  );

  isMaximized = $derived(this.leftRail && this.rightCollapsed && this.maxPrev !== null);

  commandContext = $derived<CommandContext>({
    uiMode: this.uiMode,
    theme: this.theme,
    hasActiveSession: this.activeTab?.kind === 'session',
    activeTurnRunning: Boolean(this.activeTab?.running),
    queueLength: this.activeQueue?.items.length ?? 0,
    hasReportIssueUrl: Boolean(this.reportIssueUrl),
    hasUpdateUrl: Boolean(this.updateUrl),
    signedIn: Boolean(this.accountLogin),
    leftRail: this.leftRail,
    rightCollapsed: this.rightCollapsed,
  });

  async init(): Promise<void> {
    try {
      const cfg = await call<Record<string, unknown>>('get_config');
      const [glob, ws, mru, wts, modelsRes] = await Promise.all([
        call<Record<string, unknown>>('get_global'),
        call<Record<string, unknown>>('get_workspace'),
        call<{ recent?: RecentWorkspace[] }>('list_workspaces').catch(() => ({ recent: [] })),
        call<WorkTypeSummary[]>('work_types_list').catch(() => []),
        call<{ models?: ModelOption[]; efforts?: string[] }>('models_list').catch(
          () => ({ models: [] as ModelOption[], efforts: [] as string[] }),
        ),
      ]);

      this.rawGlobal = glob ?? {};
      this.rawWorkspace = ws ?? {};

      this.version = String(cfg.version ?? '1.0.0');
      this.engineName = String(cfg.engineName ?? 'Antigravity CLI');
      this.shHome = String(cfg.shHome ?? '~\\.omega');
      this.workspace = String(cfg.workspace ?? '');
      this.workspaceName = String(cfg.workspaceName ?? 'Omega Agent');
      this.defaultCwd = String(cfg.defaultCwd ?? this.workspace);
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

      if (Array.isArray(modelsRes?.models) && modelsRes.models.length > 0) {
        this.discoveredModels = modelsRes.models;
        const norm = normalizeModelAndEffort(
          this.selectedModel,
          this.selectedEffort,
          this.discoveredModels,
        );
        this.selectedModel = norm.model;
        this.selectedEffort = norm.effort;
      }
      if (Array.isArray(modelsRes?.efforts) && modelsRes.efforts.length > 0) {
        this.efforts = modelsRes.efforts;
      }

      if (cfg.setupMode === true) {
        this.setupWizardOpen = true;
      }
      this.recentWorkspaces = Array.isArray(mru?.recent) ? mru.recent.slice(0, 8) : [];
      this.workTypes = Array.isArray(wts) ? wts : [];

      // Restore global state
      const th = glob.theme;
      if (th === 'light' || th === 'dark') {
        this.theme = th;
      } else if (th === 'classic' || th === 'hc') {
        this.theme = 'light';
      }
      if (typeof glob.encourageParallelTools === 'boolean') {
        this.encourageParallelTools = glob.encourageParallelTools;
      }
      if (
        glob.voiceEngine === 'auto' ||
        glob.voiceEngine === 'whisper' ||
        glob.voiceEngine === 'windows' ||
        glob.voiceEngine === 'macos' ||
        glob.voiceEngine === 'native'
      ) {
        this.voiceEngine = glob.voiceEngine;
      }
      if (typeof glob.voicePythonPath === 'string') {
        this.voicePythonPath = glob.voicePythonPath;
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
      if (typeof glob.composerH === 'number') this.composerH = glob.composerH;
      if (Array.isArray(glob.pinnedSessions)) {
        this.pinnedSessions = glob.pinnedSessions.filter((x): x is string => typeof x === 'string');
      }
      if (glob.meta && typeof glob.meta === 'object') {
        this.sessionMeta = glob.meta as Record<string, SessionMeta>;
      }
      if (Array.isArray(glob.folderPresets)) {
        this.folderPresets = glob.folderPresets.filter((x): x is string => typeof x === 'string');
      }
      if (glob.viewDefaults && typeof glob.viewDefaults === 'object') {
        this.viewDefaults = {
          ...this.viewDefaults,
          ...(glob.viewDefaults as Partial<ShowFlags>),
        };
      }
      if (glob.instructions && typeof glob.instructions === 'object') {
        const gi = glob.instructions as {
          global?: { standing?: string; startup?: string };
          categories?: Record<string, { standing: string; startup: string }>;
        };
        this.instructions = {
          global: {
            standing: gi.global?.standing ?? '',
            startup: gi.global?.startup ?? '',
          },
          categories: gi.categories ?? {},
        };
      }
      const extras = glob.profileExtras as Record<string, unknown> | undefined;
      if (extras && typeof extras.reportIssueUrl === 'string') {
        this.reportIssueUrl = extras.reportIssueUrl;
      }

      // Restore workspace state (WIN-13)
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

      await listenShell((ev) => {
        this.onShellEvent(ev);
      });

      await onCloseRequested(async (ev) => {
        ev.preventDefault();
        await this.requestClose('close');
      });

      await this.refreshSessions();
      await this.refreshM3State();
      await this.refreshAccounts();
      await this.refreshQuota(false);
      await this.refreshContextUsage();
      await this.refreshMyItems();
      await this.refreshTriage();
      if (this.leftMode === 'work') {
        void this.refreshWorkModeData(false);
      }
      if (this.activeTab?.kind === 'session') {
        await this.loadSessionData(this.activeTab.id);
      }

      // Check setup banner dismissal for current version (FIN-01)
      if (this.setupBannerVisible) {
        const b = await call<{ dismissedVersion?: string | null }>('setup_banner_get').catch(
          () => ({ dismissedVersion: null }),
        );
        if (b?.dismissedVersion === this.version) {
          this.setupBannerVisible = false;
        }
      }

      // Auto-tick Start here items based on current environment (STH-01)
      this.startHereState = {
        ...this.startHereState,
        signedIn: this.engineOk,
        projectOpened: Boolean(this.workspace && !this.workspace.endsWith('Default')),
        sessionStarted: Object.keys(this.sessionMeta).length > 0,
      };

      // Periodic refresh: 15 s perm_attend heartbeat + context usage + relays, 30 s sessions list
      let tickCount = 0;
      this.pollTimer = setInterval(() => {
        tickCount += 1;
        this.sendPermAttend();
        if (typeof document !== 'undefined' && document.hidden) return;
        this.refreshContextUsage();
        this.refreshRelays();
        if (tickCount % 2 === 0) {
          this.refreshSessions();
        }
        if (tickCount % 20 === 0) {
          this.refreshQuota(false);
        }
      }, 15_000);

      // External `agy.exe` / TUI lock & live read-only sync poll (every 2.5 s)
      void this.pollExternalLocks();
      this.extLockTimer = setInterval(() => {
        if (typeof document !== 'undefined' && document.hidden) return;
        if (!this.tabs.some((t) => t.kind === 'session')) return;
        void this.pollExternalLocks();
      }, 2_500);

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
    const sid = typeof ev.id === 'string' ? ev.id : '';
    switch (ev.kind) {
      case 'link-offer':
        if (typeof ev.url === 'string' && ev.url) {
          this.openLink(ev.url);
        }
        break;
      case 'open-outside-confirm':
        if (typeof ev.target === 'string' && ev.target) {
          this.openOutsideOfOmega(ev.target);
        }
        break;
      case 'start': {
        const eng = ev.engine === 'acp' ? 'acp' : 'p';
        this.activeSessionEngine = { ...this.activeSessionEngine, [sid]: eng };
        if (sid && this.dismissedFallbackAsks[sid]) {
          this.dismissedFallbackAsks = { ...this.dismissedFallbackAsks, [sid]: false };
        }
        this.runningSessions = {
          ...this.runningSessions,
          [sid]: { startedAt: Date.now(), phase: 'Thinking…' },
        };
        if (eng === 'acp') {
          this.runningAcp += 1;
          if (!this.acpWarmIds.includes(sid)) {
            this.acpWarmIds = [...this.acpWarmIds, sid];
          }
        } else {
          this.runningClassic += 1;
        }
        this.tabs = this.tabs.map((t) =>
          t.id === sid ? { ...t, running: true, failed: false, cancelled: false } : t,
        );
        const conv = this.ensureConv(sid);
        conv.streamingDelta = '';
        conv.error = null;
        conv.lastEventAt = Date.now();
        this.conversations = { ...this.conversations, [sid]: { ...conv } };
        break;
      }
      case 'stream': {
        const events = Array.isArray(ev.events) ? (ev.events as ConvEvent[]) : [];
        const convId = typeof ev.conversationId === 'string' ? ev.conversationId : undefined;
        if (convId && sid) {
          this.sessionMeta = {
            ...this.sessionMeta,
            [sid]: { ...(this.sessionMeta[sid] ?? {}), conversationId: convId, hosted: true },
          };
          this.scheduleSaveGlobal();
        }
        const conv = this.ensureConv(sid);
        let delta = conv.streamingDelta;
        const nextEvents = [...conv.events];
        let nextPhase: string | null = null;
        for (const item of events) {
          if (item.type === 'assistant.message_delta') {
            delta += String(item.data?.delta ?? '');
            nextPhase = 'Writing reply…';
          } else {
            if (item.type === 'assistant.message') {
              delta = '';
            } else if (item.type === 'tool.execution_start') {
              const tname = String(item.data?.toolName ?? item.data?.name ?? 'tool');
              nextPhase = `Running ${tname}…`;
            } else if (item.type === 'tool.execution_complete') {
              nextPhase = 'Thinking…';
            } else if (item.type === 'harness.thought_delta') {
              nextPhase = 'Thinking…';
            }
            nextEvents.push(item);
          }
        }
        if (nextPhase && this.runningSessions[sid] && this.runningSessions[sid].phase !== nextPhase) {
          this.runningSessions = {
            ...this.runningSessions,
            [sid]: { ...this.runningSessions[sid], phase: nextPhase },
          };
        }
        this.conversations = {
          ...this.conversations,
          [sid]: {
            ...conv,
            events: nextEvents,
            streamingDelta: delta,
            lastEventAt: Date.now(),
          },
        };
        break;
      }
      case 'end': {
        if (sid && this.runningSessions[sid]) {
          const rest = { ...this.runningSessions };
          delete rest[sid];
          this.runningSessions = rest;
        }
        const eng = this.activeSessionEngine[sid] ?? 'p';
        if (eng === 'acp') {
          this.runningAcp = Math.max(0, this.runningAcp - 1);
        } else {
          this.runningClassic = Math.max(0, this.runningClassic - 1);
        }
        const exitCode = Number(ev.exitCode ?? 0);
        const steered = Boolean(ev.steered);
        const cancelled = Boolean(ev.cancelled);
        const stderr = typeof ev.stderr === 'string' ? ev.stderr : '';
        const failed = exitCode !== 0 && !steered && !cancelled;
        const convId = typeof ev.conversationId === 'string' ? ev.conversationId : undefined;
        if (convId && sid) {
          this.sessionMeta = {
            ...this.sessionMeta,
            [sid]: { ...(this.sessionMeta[sid] ?? {}), conversationId: convId, hosted: true },
          };
          this.scheduleSaveGlobal();
        }

        const conv = this.ensureConv(sid);
        let nextEvents = conv.events;
        // If streaming delta existed without a final assistant.message, commit it
        if (conv.streamingDelta && !failed) {
          nextEvents = [
            ...nextEvents,
            {
              id: `end-msg-${Date.now()}`,
              type: 'assistant.message',
              timestamp: new Date().toISOString(),
              data: { content: conv.streamingDelta },
            },
          ];
        }
        const classified = failed ? classifyError(stderr || `Process exited with code ${exitCode}`) : null;
        this.conversations = {
          ...this.conversations,
          [sid]: {
            ...conv,
            events: nextEvents,
            streamingDelta: '',
            error: classified,
            lastEventAt: Date.now(),
          },
        };
        this.tabs = this.tabs.map((t) =>
          t.id === sid
            ? {
                ...t,
                running: false,
                failed,
                cancelled,
                unread: this.activeTabId !== sid,
              }
            : t,
        );
        if (failed) {
          this.failedCount += 1;
        } else if (this.activeTabId !== sid && !steered) {
          this.finishedCount += 1;
        }
        if (this.autoRead && this.activeTabId === sid && !failed && !steered) {
          const lastAsst = [...nextEvents].reverse().find((e) => e.type === 'assistant.message');
          const txt = String(lastAsst?.data?.content ?? '');
          if (txt) this.speakText(lastAsst?.id ?? 'auto', txt);
        }
        // Complete pending Hand-off if this turn produced the summary (CTX-03)
        if (this.handoffSourceId === sid && !failed && !steered) {
          const lastAsst = [...nextEvents].reverse().find((e) => e.type === 'assistant.message');
          const summary = String(lastAsst?.data?.content ?? '').trim();
          this.handoffSourceId = null;
          if (summary) {
            this.completeHandoff(sid, summary);
          }
        }
        // NTF-01: Fire Windows notification if app is not in front
        if (typeof document !== 'undefined' && document.hidden && !steered && !cancelled) {
          const tabTitle = this.tabs.find((t) => t.id === sid)?.title ?? 'Session';
          this.notifyBackground(
            sid,
            failed ? `Turn failed: ${tabTitle}` : `Turn finished: ${tabTitle}`,
            failed ? stderr.slice(0, 140) || 'Check the session for details.' : 'Ready for your next prompt.',
          );
        }
        this.refreshContextUsage([sid]);
        this.syncTurnArtifacts(sid);
        this.refreshSessions();
        break;
      }
      case 'queue': {
        const q = ev.queue as QueueSnapshot | undefined;
        if (q && sid) {
          this.queues = { ...this.queues, [sid]: q };
        }
        break;
      }
      case 'models': {
        if (Array.isArray(ev.models)) {
          this.discoveredModels = ev.models as ModelOption[];
          const norm = normalizeModelAndEffort(
            this.selectedModel,
            this.selectedEffort,
            this.discoveredModels,
          );
          this.selectedModel = norm.model;
          this.selectedEffort = norm.effort;
        }
        break;
      }
      case 'model-fallback': {
        this.showToast(`Model "${String(ev.model ?? '')}" is unavailable; using Auto.`, 'warn');
        break;
      }
      case 'accounts-conflict': {
        const c = ev.conflict as {
          previousId?: string;
          previousEmail?: string;
          previousLabel?: string;
          externalId?: string;
          externalEmail?: string;
          externalLabel?: string;
        } | undefined;
        if (c?.previousId && c?.externalId) {
          this.accountConflict = {
            previousId: c.previousId,
            previousEmail: c.previousEmail ?? c.previousId,
            previousLabel: c.previousLabel ?? c.previousEmail ?? c.previousId,
            externalId: c.externalId,
            externalEmail: c.externalEmail ?? c.externalId,
            externalLabel: c.externalLabel ?? c.externalEmail ?? c.externalId,
          };
          this.showToast(
            `Active credential changed externally from ${this.accountConflict.previousLabel} to ${this.accountConflict.externalLabel}.`,
            'warn',
            'Restore',
            () => void this.resolveAccountConflict('restore'),
          );
        }
        break;
      }
      case 'accounts-changed': {
        const st = ev.status as AccountStatus | undefined;
        if (st) {
          this.applyAccountStatus(st);
        } else {
          void this.refreshAccounts();
        }
        const q = ev.quota as {
          available?: boolean;
          summary?: string | null;
          low?: boolean;
          entries?: QuotaBucketInfo[];
        } | undefined;
        if (q) {
          this.applyQuotaPayload(q);
        } else if (ev.signedOut) {
          this.quotaSummary = null;
          this.quotaLow = false;
          this.quotaTooltip = '';
          this.quotaEntries = [];
        }
        if (ev.fromLogin && ev.saved) {
          this.showToast(`Signed in and saved profile for ${String(ev.saved)}.`, 'ok');
        }
        break;
      }
      case 'permission': {
        const perm = ev as unknown as OpenPermission;
        const exists = this.openPermissions.some(
          (p) => p.id === perm.id && p.requestId === perm.requestId,
        );
        if (!exists) {
          this.openPermissions = [...this.openPermissions, perm];
        }
        this.pendingPermissions = this.openPermissions.length;
        this.tabs = this.tabs.map((t) => (t.id === perm.id ? { ...t, attention: true } : t));
        this.showToast(`Permission needed: ${perm.command.slice(0, 80)}`, 'warn');
        this.announce('Permission request waiting', true);
        if (typeof document !== 'undefined' && document.hidden) {
          this.notifyBackground(perm.id, 'Permission needed', perm.command.slice(0, 140));
        }
        break;
      }
      case 'permission-gone': {
        const reqId = String(ev.requestId ?? '');
        this.openPermissions = this.openPermissions.filter(
          (p) => !(p.id === sid && p.requestId === reqId),
        );
        this.pendingPermissions = this.openPermissions.length;
        const rec = ev.record as { note?: string } | undefined;
        if (rec?.note && sid) {
          const conv = this.ensureConv(sid);
          this.conversations = {
            ...this.conversations,
            [sid]: {
              ...conv,
              events: [
                ...conv.events,
                {
                  id: `perm-note-${Date.now()}`,
                  type: 'system.notification',
                  timestamp: new Date().toISOString(),
                  data: { content: rec.note },
                },
              ],
            },
          };
        }
        break;
      }
      case 'permission-rules': {
        if (Array.isArray(ev.rules)) {
          this.savedPermRules = ev.rules as string[];
        }
        break;
      }
      case 'ask': {
        const ask = ev.ask as OpenAsk | undefined;
        if (ask && !this.openAsks.some((a) => a.rid === ask.rid)) {
          this.openAsks = [...this.openAsks, ask].sort((a, b) => a.created - b.created);
          this.pendingQuestions = this.openAsks.length;
          this.tabs = this.tabs.map((t) => (t.id === ask.sid ? { ...t, attention: true } : t));
          this.showToast(`Antigravity asks: ${ask.question.split('\n')[0].slice(0, 90)}`, 'warn');
          this.announce('Question waiting for your answer', true);
          if (typeof document !== 'undefined' && document.hidden) {
            this.notifyBackground(ask.sid, 'Antigravity asks', ask.question.split('\n')[0].slice(0, 140));
          }
        }
        break;
      }
      case 'ask-gone': {
        const rid = String(ev.rid ?? '');
        this.openAsks = this.openAsks.filter((a) => a.rid !== rid);
        this.pendingQuestions = this.openAsks.length;
        break;
      }
      case 'acp-fallback': {
        this.showToast(
          `ACP failed to start (${String(ev.reason ?? 'error')}); running this turn on Stream engine.`,
          'warn',
        );
        break;
      }
      case 'acp-restart': {
        this.showToast(`Restarting warm ACP session: ${String(ev.why ?? '')}`, 'info');
        break;
      }
      case 'session-info': {
        const title = typeof ev.title === 'string' ? ev.title.trim() : '';
        if (title && sid) {
          this.tabs = this.tabs.map((t) =>
            t.id === sid && (t.title === 'New session' || !this.sessionMeta[sid]?.name)
              ? { ...t, title }
              : t,
          );
        }
        break;
      }
      case 'usage': {
        const used = Number(ev.used ?? 0);
        const size = Number(ev.size ?? 0);
        if (size > 0 && sid === this.activeTabId) {
          this.activeContextPct = Math.min(100, Math.round((used / size) * 100));
        }
        break;
      }
      case 'embed-blocked': {
        const url = String(ev.url ?? '');
        if (url) this.confirmExternalLink(url);
        break;
      }
      case 'voice-state':
      case 'voice-partial':
      case 'voice-final': {
        this.lastVoiceEvent = {
          kind: ev.kind,
          id: sid,
          state: typeof ev.state === 'string' ? ev.state : undefined,
          engine: typeof ev.engine === 'string' ? ev.engine : undefined,
          device: typeof ev.device === 'string' ? ev.device : undefined,
          detail: typeof ev.detail === 'string' ? ev.detail : undefined,
          text: typeof ev.text === 'string' ? ev.text : undefined,
        };
        this.voiceEventSeq += 1;
        break;
      }
      case 'voice-hotkey': {
        this.lastVoiceHotkey = {
          code: typeof ev.code === 'string' ? ev.code : '',
          pressed: Boolean(ev.pressed),
        };
        this.voiceHotkeySeq += 1;
        break;
      }
      default:
        break;
    }
  }

  private onShellEvent(ev: ShellEvent): void {
    const tabId = this.shellRunToTab.get(ev.run);
    if (!tabId) return;
    const list = this.shellBlocks[tabId] ?? [];
    const next = list.map((blk) => {
      if (blk.run !== ev.run) return blk;
      if (ev.kind === 'out') {
        return { ...blk, output: blk.output + (ev.text ?? '') };
      }
      return {
        ...blk,
        running: false,
        code: ev.code ?? 0,
        ms: ev.ms ?? 0,
      };
    });
    this.shellBlocks = { ...this.shellBlocks, [tabId]: next };
    if (ev.kind === 'end') {
      this.shellRunToTab.delete(ev.run);
      call('shell_blocks_save', { id: tabId, blocks: next }).catch(() => {});
    }
  }

  ensureConv(id: string): ConvState {
    if (!this.conversations[id]) {
      this.conversations = { ...this.conversations, [id]: emptyConv() };
    }
    return this.conversations[id];
  }

  async refreshSessions(query?: string): Promise<void> {
    const q = query !== undefined ? query : this.sessionsQuery;
    const res = await call<{ sessions: SessionInfo[]; total: number }>('list_sessions', {
      limit: this.sessionLimit,
      query: q || undefined,
    }).catch(() => ({ sessions: [], total: 0 }));
    this.sessions = res.sessions ?? [];
    this.sessionsTotal = res.total ?? this.sessions.length;
  }

  async loadMoreSessions(): Promise<void> {
    this.sessionLimit += 100;
    await this.refreshSessions();
  }

  async searchConversations(query: string): Promise<void> {
    const trimmed = query.trim();
    if (!trimmed) {
      this.searchHits = [];
      return;
    }
    this.searchingConversations = true;
    try {
      const hits = await call<SearchHit[]>('search_sessions', { query: trimmed, limit: 20 });
      this.searchHits = Array.isArray(hits) ? hits : [];
    } finally {
      this.searchingConversations = false;
    }
  }

  async openSession(session: SessionInfo | { id: string; name: string; cwd?: string }): Promise<void> {
    const existing = this.tabs.find((t) => t.id === session.id);
    if (existing) {
      if ('source' in session && session.source && existing.source !== session.source) {
        this.tabs = this.tabs.map((t) =>
          t.id === existing.id ? { ...t, source: session.source } : t,
        );
      }
      this.selectTab(existing.id);
      await this.loadSessionData(existing.id);
      return;
    }
    const tab: WorkspaceTab = {
      id: session.id,
      kind: 'session',
      title: this.sessionMeta[session.id]?.name || session.name,
      pinned: this.pinnedSessions.includes(session.id),
      running: 'running' in session ? session.running : false,
      source: 'source' in session ? session.source : undefined,
    };
    this.tabs = [...this.tabs, tab];
    this.selectTab(tab.id);
    await this.loadSessionData(tab.id);
  }

  isAppReadOnly(tabId: string): boolean {
    const tab = this.tabs.find((t) => t.id === tabId);
    if (tab?.source === 'app') return true;
    return this.sessions.some((s) => s.id === tabId && s.source === 'app');
  }

  getExternalLock(tabId: string): { locked: boolean; source: string; pids: number[] } | null {
    const convId = this.sessionMeta[tabId]?.conversationId || tabId;
    const hit = this.externalLocks[convId] ?? this.externalLocks[tabId];
    return hit?.locked ? hit : null;
  }

  isTabExternallyLocked(tabId: string): boolean {
    return Boolean(this.getExternalLock(tabId)) && !this.forceUnlocked[tabId];
  }

  forceUnlockTab(tabId: string): void {
    this.forceUnlocked = { ...this.forceUnlocked, [tabId]: true };
    this.showToast(
      'Force-unlocked tab. Avoid sending in both Omega and external agy.exe at the same time.',
      'warn',
    );
  }

  private async pullIncrementalEvents(tabId: string): Promise<void> {
    const conv = this.conversations[tabId];
    if (!conv || conv.offset <= 0) return;
    const res = await call<{
      offset: number;
      start: number;
      size: number;
      events: ConvEvent[];
      truncated: boolean;
    }>('read_events', { id: tabId, offset: conv.offset, maxBytes: 2 * 1024 * 1024 }).catch(() => null);
    if (!res) return;
    if (res.events.length > 0 || res.offset > conv.offset) {
      const seen = new Set(conv.events.map((e) => e.id).filter(Boolean));
      const fresh = res.events.filter((e) => !e.id || !seen.has(e.id));
      this.conversations = {
        ...this.conversations,
        [tabId]: {
          ...conv,
          events: fresh.length > 0 ? [...conv.events, ...fresh] : conv.events,
          offset: Math.max(conv.offset, res.offset),
          size: Math.max(conv.size, res.size),
        },
      };
    }
  }

  async pollExternalLocks(): Promise<void> {
    if (this.extLockPollBusy) return;
    this.extLockPollBusy = true;
    try {
      const res = await call<{
        locks?: Record<string, { locked: boolean; source: string; pids: number[] }>;
      }>('external_locks').catch(() => null);
      if (!res || !res.locks) return;
      const prevLocks = this.externalLocks;
      const nextLocks = res.locks;
      this.externalLocks = nextLocks;

      for (const tab of this.tabs) {
        if (tab.kind !== 'session') continue;
        const cid = this.sessionMeta[tab.id]?.conversationId || tab.id;
        const wasLocked = Boolean(prevLocks[cid]?.locked || prevLocks[tab.id]?.locked);
        const nowLocked = Boolean(nextLocks[cid]?.locked || nextLocks[tab.id]?.locked);

        if (nowLocked) {
          // Live-stream external messages into the read-only Omega tab
          void this.pullIncrementalEvents(tab.id);
        } else if (wasLocked && !nowLocked) {
          if (this.forceUnlocked[tab.id]) {
            const copy = { ...this.forceUnlocked };
            delete copy[tab.id];
            this.forceUnlocked = copy;
          }
          await this.pullIncrementalEvents(tab.id);
          this.showToast(`External agy.exe closed: "${tab.title}" unlocked and synced.`, 'ok');
        }
      }
    } finally {
      this.extLockPollBusy = false;
    }
  }

  async loadSessionData(id: string): Promise<void> {
    const maxBytes = this.historyChunkMB === 0 ? 512 * 1024 * 1024 : this.historyChunkMB * 1024 * 1024;
    const [evRes, qRes, blkRes] = await Promise.all([
      call<{ offset: number; start: number; size: number; events: ConvEvent[]; truncated: boolean }>(
        'read_events',
        { id, maxBytes },
      ).catch(() => ({ offset: 0, start: 0, size: 0, events: [], truncated: false })),
      call<QueueSnapshot>('get_queue', { id }).catch(() => ({
        id,
        items: [],
        version: 0,
        running: false,
        held: false,
      })),
      call<ShellBlock[]>('shell_blocks_get', { id }).catch(() => []),
    ]);

    const prev = this.ensureConv(id);
    const loadedEvents = evRes.events.length > 0 ? evRes.events : prev.events;
    this.conversations = {
      ...this.conversations,
      [id]: {
        ...prev,
        events: loadedEvents,
        offset: evRes.offset,
        start: evRes.start,
        size: evRes.size,
        truncated: evRes.truncated,
      },
    };
    this.queues = { ...this.queues, [id]: qRes };
    if (Array.isArray(blkRes)) {
      this.shellBlocks = { ...this.shellBlocks, [id]: blkRes };
    }

    // CMP-02: Seed Up/Down prompt history from loaded user messages if not yet populated
    if (!(this.promptHistory[id]?.length)) {
      const seeded: string[] = [];
      for (let i = loadedEvents.length - 1; i >= 0; i--) {
        const ev = loadedEvents[i];
        if (ev.type !== 'user.message') continue;
        const clean = stripAttachedHeaderForDisplay(String(ev.data?.content ?? '')).trim();
        if (clean && !seeded.includes(clean)) {
          seeded.push(clean);
          if (seeded.length >= 50) break;
        }
      }
      if (seeded.length > 0) {
        this.promptHistory = { ...this.promptHistory, [id]: seeded };
      }
    }

    const meta = this.sessionMeta[id];
    if (meta?.policy) this.selectedPolicy = meta.policy;
    const norm = normalizeModelAndEffort(
      meta?.model || this.selectedModel,
      meta?.effort ?? '',
      this.discoveredModels,
    );
    if (meta?.model) this.selectedModel = norm.model;
    this.selectedEffort = meta?.model ? norm.effort : (meta?.effort ?? '');
    this.selectedAgent = meta?.agent ?? '';
  }

  setComposerDraft(tabId: string, text: string): void {
    if (!tabId) return;
    if (this.composerDrafts[tabId] === text) return;
    if (!text) {
      const next = { ...this.composerDrafts };
      delete next[tabId];
      this.composerDrafts = next;
    } else {
      this.composerDrafts = { ...this.composerDrafts, [tabId]: text };
    }
  }

  requestScrollToBottom(tabId: string): void {
    this.tabScrollState[tabId] = {
      scrollTop: Number.MAX_SAFE_INTEGER,
      stickToBottom: true,
    };
    this.scrollBottomTabId = tabId;
    this.scrollBottomSeq += 1;
  }

  async sendFromComposer(tabId: string, rawText: string, mode: 'send' | 'steer' = 'send'): Promise<void> {
    if (this.isAppReadOnly(tabId)) {
      this.showToast('Antigravity App sessions are read-only and cannot be resumed in agy CLI.', 'warn');
      return;
    }
    const trimmed = rawText.trim();
    if (!trimmed) return;
    this.setComposerDraft(tabId, '');
    this.requestScrollToBottom(tabId);

    // Save prompt history (CMP-02) including `!` PowerShell commands
    const hist = this.promptHistory[tabId] ?? [];
    this.promptHistory = {
      ...this.promptHistory,
      [tabId]: [rawText, ...hist.filter((h) => h !== rawText)].slice(0, 50),
    };

    // CMP-09: Leading `!` runs PowerShell block directly; `\!` escapes literal `!`
    if (trimmed.startsWith('!')) {
      const cmd = trimmed.slice(1).trim();
      if (cmd) await this.runShellBlock(tabId, cmd);
      return;
    }
    const promptBody = trimmed.startsWith('\\!') ? trimmed.slice(1) : trimmed;

    const chips = this.composerChips[tabId] ?? [];
    const finalPrompt = formatPromptWithChips(promptBody, chips);
    if (chips.length > 0) {
      this.composerChips = { ...this.composerChips, [tabId]: [] };
    }

    const tab = this.tabs.find((t) => t.id === tabId);
    if (!tab) return;

    // Steer running turn (QUE-03)
    if (mode === 'steer' && tab.running) {
      const conv = this.ensureConv(tabId);
      const stepCount = Math.max(1, conv.events.length);
      await call('steer_turn', { id: tabId, text: finalPrompt, step: stepCount }).catch((e) =>
        this.showToast(`Steer failed: ${String(e)}`, 'error'),
      );
      return;
    }

    const isDraft = tab.kind === 'draft';
    const ds = this.draftSettings[tabId];
    const cwd = isDraft
      ? ds?.cwd || this.defaultCwd || this.workspace
      : this.sessionMeta[tabId]?.cwd || this.workspace;
    const policy = isDraft ? ds?.policy ?? this.selectedPolicy : this.selectedPolicy;
    const model = isDraft ? ds?.model ?? this.selectedModel : this.selectedModel;
    const effort = isDraft ? ds?.effort ?? this.selectedEffort : this.selectedEffort;
    const agent = isDraft ? ds?.agent ?? this.selectedAgent : this.selectedAgent;
    const chosenEngine: 'acp' | 'p' =
      policy === 'scoped'
        ? 'acp'
        : isDraft
          ? (ds?.engine ?? this.defaultEngine)
          : (this.sessionMeta[tabId]?.engine ?? this.defaultEngine);
    const displayName = isDraft
      ? (ds?.nameEdited && ds.name.trim() ? ds.name.trim() : promptBody.split('\n')[0].slice(0, 60))
      : tab.title;

    if (isDraft) {
      this.startingDraftId = tabId;
    }

    try {
      const res = await call<{ id: string; position: number }>('send_prompt', {
        prompt: finalPrompt,
        id: isDraft ? undefined : tabId,
        policy,
        model,
        cwd,
        name: displayName,
        effort,
        agent,
        acp: chosenEngine === 'acp',
        ask: this.askMode,
        askTimeout: this.askTimeoutMin * 60,
        now: true,
        conversationId: isDraft ? undefined : this.sessionMeta[tabId]?.conversationId,
      });

      const realId = res.id;

      // Record user message optimistically in conversation view
      const userEv: ConvEvent = {
        id: `ui-user-${Date.now()}`,
        type: 'user.message',
        timestamp: new Date().toISOString(),
        data: { content: finalPrompt },
      };

      if (isDraft) {
        const draftBlocks = this.shellBlocks[tabId] ?? [];
        const draftHist = this.promptHistory[tabId] ?? [];
        this.tabs = this.tabs.map((t) =>
          t.id === tabId
            ? {
                ...t,
                id: realId,
                kind: 'session',
                title: displayName || 'Session',
                running: true,
                edited: true,
              }
            : t,
        );
        if (this.activeTabId === tabId) this.activeTabId = realId;
        if (draftBlocks.length > 0) {
          this.shellBlocks = { ...this.shellBlocks, [realId]: draftBlocks };
        }
        if (draftHist.length > 0) {
          const prevReal = this.promptHistory[realId] ?? [];
          this.promptHistory = {
            ...this.promptHistory,
            [realId]: [...draftHist, ...prevReal.filter((h) => !draftHist.includes(h))].slice(0, 50),
          };
        }
      }

      const prevConv = this.ensureConv(realId);
      this.conversations = {
        ...this.conversations,
        [realId]: {
          ...prevConv,
          events: [...prevConv.events, userEv],
          lastPrompt: finalPrompt,
          error: null,
        },
      };

      // CMP-15 / NEW-09: persist session meta in global.json
      this.sessionMeta = {
        ...this.sessionMeta,
        [realId]: {
          ...(this.sessionMeta[realId] ?? {}),
          hosted: true,
          policy,
          model,
          effort,
          agent,
          cwd,
          name: displayName || 'Session',
          engine: chosenEngine,
          sentAt: Date.now(),
        },
      };
      this.dismissedFallbackAsks = { ...this.dismissedFallbackAsks, [realId]: false };
      this.scheduleSaveGlobal();
      this.scheduleSaveWorkspace();
    } catch (e) {
      this.showToast(`The session did not start: ${String(e)}`, 'error');
    } finally {
      this.startingDraftId = null;
    }
  }

  async stopTurn(id: string): Promise<void> {
    // 03 §4.5: Every Stop entry point confirms first if sub-agents of the turn are running
    const conv = this.conversations[id];
    const runningSubs = conv
      ? deriveSubagents(conv.events).filter((s) => s.status === 'running')
      : [];
    if (runningSubs.length > 0) {
      this.modal = {
        id: 'stop-with-subagents',
        title: 'Stop running turn',
        body: `${runningSubs.length} background ${runningSubs.length === 1 ? 'sub-agent is' : 'sub-agents are'} still running (${runningSubs.map((s) => s.name).join(', ')}). Stopping now cancels them and their unfinished work may be lost.`,
        buttons: [
          { id: 'stop', label: 'Stop anyway', danger: true, defaultFocus: true },
          { id: 'cancel', label: 'Keep running' },
        ],
        onResult: async (btn) => {
          this.modal = null;
          if (btn === 'stop') {
            await call('cancel_turn', { id }).catch(() => {});
          }
        },
      };
      return;
    }
    await call('cancel_turn', { id }).catch(() => {});
  }

  // ---- M3: Permissions, Questions, Inbox, Relays & ACP Warm Pool ----

  async refreshM3State(): Promise<void> {
    const [perms, asks, rulesRes, acpSt] = await Promise.all([
      call<OpenPermission[]>('perm_list').catch(() => []),
      call<OpenAsk[]>('list_asks').catch(() => []),
      call<{ saved?: string[] }>('perm_rules_list').catch(() => ({ saved: [] as string[] })),
      call<{ hosts?: { sid: string }[] }>('acp_status').catch(() => ({ hosts: [] as { sid: string }[] })),
    ]);
    if (Array.isArray(perms)) {
      this.openPermissions = perms;
      this.pendingPermissions = perms.length;
    }
    if (Array.isArray(asks)) {
      this.openAsks = asks;
      this.pendingQuestions = asks.length;
    }
    if (Array.isArray(rulesRes?.saved)) {
      this.savedPermRules = rulesRes.saved;
    }
    if (Array.isArray(acpSt?.hosts)) {
      this.acpWarmIds = acpSt.hosts.map((h) => h.sid);
    }
    await this.refreshRelays();
  }

  sendPermAttend(): void {
    const ids = this.tabs.filter((t) => t.kind === 'session').map((t) => t.id);
    if (ids.length > 0) {
      call('perm_attend', { ids }).catch(() => {});
    }
  }

  getActivePermissions(sid: string): OpenPermission[] {
    return this.openPermissions.filter((p) => p.id === sid);
  }

  getActiveAsk(sid: string): OpenAsk | null {
    const real = this.openAsks.find((a) => a.sid === sid);
    if (real) return real;
    // PRM-12: Read-only fallback ```harness-question``` block when nothing runs
    const tab = this.tabs.find((t) => t.id === sid);
    if (tab?.running || this.dismissedFallbackAsks[sid]) return null;
    const conv = this.conversations[sid];
    if (!conv || conv.events.length === 0) return null;
    const lastMsg = [...conv.events]
      .reverse()
      .find((e) => e.type === 'assistant.message' || e.type === 'user.message');
    if (!lastMsg || lastMsg.type !== 'assistant.message') return null;
    return parseReadOnlyFallbackQuestion(String(lastMsg.data?.content ?? ''), sid);
  }

  async answerPermission(
    sid: string,
    requestId: string,
    choice: 'once' | 'session' | 'deny',
    alwaysPrefix?: string,
  ): Promise<void> {
    try {
      await call('answer_permission', {
        id: sid,
        requestId,
        choice,
        alwaysPrefix,
      });
    } catch (e) {
      this.showToast(`Permission answer failed: ${String(e)}`, 'error');
    }
  }

  async answerAsk(ask: OpenAsk, answer: string): Promise<void> {
    if (ask.fallback) {
      this.dismissedFallbackAsks = { ...this.dismissedFallbackAsks, [ask.sid]: true };
      await this.sendFromComposer(ask.sid, answer, 'send');
      return;
    }
    try {
      await call('answer_ask', { rid: ask.rid, answer });
      this.openAsks = this.openAsks.filter((a) => a.rid !== ask.rid);
      this.pendingQuestions = this.openAsks.length;
    } catch (e) {
      this.showToast(`Could not send answer: ${String(e)}`, 'error');
    }
  }

  async skipAsk(ask: OpenAsk): Promise<void> {
    if (ask.fallback) {
      this.dismissedFallbackAsks = { ...this.dismissedFallbackAsks, [ask.sid]: true };
      return;
    }
    try {
      await call('skip_ask', { rid: ask.rid, reason: 'skipped by the user' });
      this.openAsks = this.openAsks.filter((a) => a.rid !== ask.rid);
      this.pendingQuestions = this.openAsks.length;
    } catch (e) {
      this.showToast(`Could not skip question: ${String(e)}`, 'error');
    }
  }

  async postToInbox(sid: string, mid: string, text: string, update = false): Promise<void> {
    const res = await call<{ messages?: { id: string; text: string; created: number }[] }>(
      'inbox_post',
      { id: sid, mid, text, update },
    ).catch(() => null);
    if (res?.messages) {
      this.inboxMessages = { ...this.inboxMessages, [sid]: res.messages };
      this.showToast('Posted to agent inbox.', 'ok');
    }
  }

  async refreshRelays(): Promise<void> {
    const list = await call<RelayInfo[]>('relays_list').catch(() => []);
    if (!Array.isArray(list)) return;
    this.relays = list;
    for (const r of list) {
      if (r.notify && this.relayNotify !== 'off') {
        const notice = `Relay ${r.name} ${r.state}: read ${r.statusFile ? `${r.statusFile} and ` : ''}its final answer (session ${r.relay}), then continue.`;
        const parentTab = this.tabs.find((t) => t.id === r.sid);
        if (parentTab?.running || this.relayNotify === 'inbox') {
          const mid = `relay${r.relay.replace(/[^a-zA-Z0-9]/g, '').slice(0, 20)}${r.state[0]}`;
          await this.postToInbox(r.sid, mid, notice, true);
        } else {
          await this.sendFromComposer(r.sid, notice, 'send');
        }
      }
    }
  }

  async resumeRelay(relayId: string, cwd?: string): Promise<void> {
    try {
      await call('relay_resume', { relay: relayId, cwd });
      this.showToast(`Resumed relay ${relayId.slice(0, 10)}…`, 'ok');
      await this.refreshRelays();
    } catch (e) {
      this.showToast(`Could not resume relay: ${String(e)}`, 'error');
    }
  }

  async dismissRelay(relayId: string): Promise<void> {
    await call('relay_dismiss', { relay: relayId }).catch(() => {});
    this.relays = this.relays.filter((r) => r.relay !== relayId);
  }

  // ---- M4: Context gauge, agy usage quota, Hand-off, Large sessions, Attention & Guidance ----

  async loadEarlierEvents(id: string): Promise<void> {
    const conv = this.conversations[id];
    if (!conv || !conv.truncated || conv.start <= 0) return;
    const maxBytes = this.historyChunkMB === 0 ? 25 * 1024 * 1024 : this.historyChunkMB * 1024 * 1024;
    const earlier = await call<{
      offset: number;
      start: number;
      size: number;
      events: ConvEvent[];
      truncated: boolean;
    }>('read_events', { id, before: conv.start, maxBytes }).catch(() => null);
    if (!earlier) return;
    this.conversations = {
      ...this.conversations,
      [id]: {
        ...conv,
        start: earlier.start,
        truncated: earlier.truncated,
        events: [...(earlier.events ?? []), ...conv.events],
      },
    };
  }

  async refreshContextUsage(targetIds?: string[]): Promise<void> {
    const ids = targetIds ?? this.tabs.filter((t) => t.kind === 'session').map((t) => t.id);
    if (ids.length === 0) return;
    const map = await call<Record<string, SessionContextReading>>('context_usage', { ids }).catch(
      () => null,
    );
    if (!map) return;
    this.contextMap = { ...this.contextMap, ...map };
    if (this.activeTabId && this.contextMap[this.activeTabId]) {
      this.activeContextPct = this.contextMap[this.activeTabId].pct;
    }
  }

  applyAccountStatus(st: AccountStatus | null): void {
    if (!st) return;
    this.accountLogin = st.signedIn ? (st.activeEmail ?? null) : null;
    this.accountLabel = st.signedIn ? (st.activeLabel ?? st.activeEmail ?? null) : null;
    this.accountAuthMethod = st.signedIn ? (st.activeAuthMethod ?? null) : null;
    this.activeAccountId = st.signedIn ? (st.activeId ?? null) : null;
    this.accountProfiles = Array.isArray(st.profiles) ? st.profiles : [];
  }

  async refreshAccounts(): Promise<void> {
    const st = await call<AccountStatus>('accounts_list').catch(() => null);
    this.applyAccountStatus(st);
  }

  async switchAccount(id: string): Promise<void> {
    if (this.accountBusy) return;
    this.accountBusy = true;
    this.closeAllMenus();
    try {
      const res = await call<{
        status?: AccountStatus;
        quota?: {
          available?: boolean;
          summary?: string | null;
          low?: boolean;
          entries?: QuotaBucketInfo[];
        };
        externalAgyPids?: number[];
      }>('account_switch', { id });
      if (res?.status) this.applyAccountStatus(res.status);
      if (res?.quota) this.applyQuotaPayload(res.quota);
      this.accountConflict = null;
      const label = this.accountLabel || this.accountLogin || id;
      const extPids = Array.isArray(res?.externalAgyPids) ? res.externalAgyPids : [];
      if (extPids.length > 0) {
        this.showToast(
          `Switched to ${label}, but external agy.exe (PID ${extPids.join(', ')}) is running and may overwrite this account on token refresh.`,
          'warn',
        );
      } else {
        this.showToast(`Switched active account to ${label}.`, 'ok');
      }
    } catch (e) {
      this.showToast(`Could not switch account: ${String(e)}`, 'error');
    } finally {
      this.accountBusy = false;
    }
  }

  async resolveAccountConflict(action: 'restore' | 'keep'): Promise<void> {
    if (this.accountBusy || !this.accountConflict) return;
    this.accountBusy = true;
    const conflict = this.accountConflict;
    try {
      const res = await call<{
        status?: AccountStatus;
        quota?: {
          available?: boolean;
          summary?: string | null;
          low?: boolean;
          entries?: QuotaBucketInfo[];
        };
      }>('account_resolve_conflict', { action, externalId: conflict.externalId });
      if (res?.status) this.applyAccountStatus(res.status);
      if (res?.quota) this.applyQuotaPayload(res.quota);
      this.accountConflict = null;
      this.showToast(
        action === 'restore'
          ? `Restored active account to ${conflict.previousLabel}.`
          : `Kept active account as ${conflict.externalLabel}.`,
        'ok',
      );
    } catch (e) {
      this.showToast(`Could not resolve account conflict: ${String(e)}`, 'error');
    } finally {
      this.accountBusy = false;
    }
  }

  async addAccount(label?: string): Promise<void> {
    this.closeAllMenus();
    try {
      await call('account_add_login', { label: label?.trim() || undefined });
      this.showToast('Complete Google sign-in in the Antigravity console window…', 'info');
    } catch (e) {
      this.showToast(`Could not launch sign-in: ${String(e)}`, 'error');
    }
  }

  async saveCurrentAccount(label?: string): Promise<void> {
    try {
      const st = await call<AccountStatus>('account_save_current', {
        label: label?.trim() || undefined,
      });
      this.applyAccountStatus(st);
      this.showToast('Saved current account profile.', 'ok');
    } catch (e) {
      this.showToast(`Could not save account: ${String(e)}`, 'error');
    }
  }

  async renameAccount(id: string, label: string): Promise<void> {
    try {
      const st = await call<AccountStatus>('account_rename', { id, label });
      this.applyAccountStatus(st);
      this.showToast('Updated account profile label.', 'ok');
    } catch (e) {
      this.showToast(`Could not rename profile: ${String(e)}`, 'error');
    }
  }

  async removeAccount(id: string, signOutIfActive = true): Promise<void> {
    try {
      const st = await call<AccountStatus>('account_remove', { id, signOutIfActive });
      this.applyAccountStatus(st);
      this.showToast('Removed account profile.', 'ok');
    } catch (e) {
      this.showToast(`Could not remove profile: ${String(e)}`, 'error');
    }
  }

  async signOutAccount(): Promise<void> {
    this.closeAllMenus();
    try {
      const st = await call<AccountStatus>('account_signout');
      this.applyAccountStatus(st);
      this.quotaSummary = null;
      this.quotaLow = false;
      this.quotaTooltip = '';
      this.quotaEntries = [];
      this.showToast('Signed out of active Antigravity account.', 'info');
    } catch (e) {
      this.showToast(`Could not sign out: ${String(e)}`, 'error');
    }
  }

  applyQuotaPayload(res: {
    available?: boolean;
    summary?: string | null;
    low?: boolean;
    entries?: QuotaBucketInfo[];
  }): void {
    if (!res.available) {
      this.quotaSummary = null;
      this.quotaLow = false;
      this.quotaTooltip = '';
      this.quotaEntries = [];
      return;
    }
    this.quotaSummary = res.summary ?? null;
    this.quotaLow = Boolean(res.low);
    this.quotaEntries = Array.isArray(res.entries) ? res.entries : [];
    if (this.quotaEntries.length > 0) {
      this.quotaTooltip = this.quotaEntries
        .map(
          (e) =>
            `${e.family} (${e.window}): ${e.remaining_pct}% left${e.resets_at ? ` · resets ${e.resets_at}` : ''}`,
        )
        .join('\n');
    }
  }

  async refreshQuota(force = false): Promise<void> {
    const res = await call<{
      available?: boolean;
      summary?: string | null;
      low?: boolean;
      entries?: QuotaBucketInfo[];
    }>('auth_quota', { refresh: force }).catch(() => null);
    if (!res) return;
    this.applyQuotaPayload(res);
    if (force) {
      void this.refreshAccounts();
    }
  }

  async startHandoff(id: string): Promise<void> {
    this.handoffSourceId = id;
    this.showToast('Generating hand-off summary…', 'info');
    await this.sendFromComposer(id, HANDOFF_PROMPT, 'send');
  }

  async completeHandoff(oldId: string, summary: string): Promise<void> {
    const oldTab = this.tabs.find((t) => t.id === oldId);
    const oldMeta = this.sessionMeta[oldId];
    const baseName = oldTab?.title || oldMeta?.name || 'Session';
    this.openNewDraft();
    const newId = this.activeTabId;
    if (!newId) return;
    const ds = this.draftSettings[newId];
    if (ds) {
      this.draftSettings = {
        ...this.draftSettings,
        [newId]: {
          ...ds,
          cwd: oldMeta?.cwd || ds.cwd,
          name: `${baseName} (cont.)`,
          nameEdited: true,
          policy: oldMeta?.policy || ds.policy,
          model: oldMeta?.model || ds.model,
          effort: oldMeta?.effort || ds.effort,
          engine: oldMeta?.engine || ds.engine,
        },
      };
    }
    this.addChip(newId, {
      kind: 'text',
      label: `Hand-off from ${baseName}`,
      value: summary,
    });
    await call('move_queue', { from: oldId, to: newId }).catch(() => {});
    this.showToast(`Hand-off ready in "${baseName} (cont.)".`, 'ok');
  }

  async releaseContextHold(id: string): Promise<void> {
    await call('release_hold', { id }).catch(() => {});
    this.showToast('Resumed queued prompts.', 'ok');
  }

  async notifyBackground(key: string, title: string, body: string): Promise<void> {
    await call('notify_show', { key, title, body }).catch(() => {});
  }

  async dismissSetupBanner(): Promise<void> {
    this.setupBannerVisible = false;
    await call('setup_banner_dismiss', { version: this.version }).catch(() => {});
  }

  getAttentionRows(): AttentionRow[] {
    const now = Date.now();
    const stalledIds = new Set<string>();
    const failedRetryable = new Set<string>();
    for (const t of this.tabs) {
      const conv = this.conversations[t.id];
      if (!conv) continue;
      if (t.running && conv.lastEventAt > 0 && now - conv.lastEventAt >= STALL_ATTENTION_MS) {
        stalledIds.add(t.id);
      }
      if (t.failed && conv.error?.transient) {
        failedRetryable.add(t.id);
      }
    }
    return buildAttentionRows({
      tabs: this.tabs,
      asks: this.openAsks,
      permissions: this.openPermissions,
      relays: this.relays,
      stalledIds,
      failedRetryable,
      newWorkTypes: Object.values(this.workNotifications).filter((n) => n.count > 0),
      nowMs: now,
    });
  }

  async runAttentionAction(row: AttentionRow): Promise<void> {
    this.attentionOpen = false;
    switch (row.actionKind) {
      case 'answer':
      case 'review':
      case 'open':
        this.selectTab(row.targetId);
        break;
      case 'retry':
        this.selectTab(row.targetId);
        await this.retryLastPrompt(row.targetId);
        break;
      case 'stop':
        await this.stopTurn(row.targetId);
        break;
      case 'open_relay':
        await this.openSession({ id: row.targetId, name: row.title });
        break;
      case 'open_work': {
        this.setLeftMode('work');
        if (this.leftRail) this.toggleLeftPane();
        const tid = row.targetId;
        const notif = this.workNotifications[tid];
        if (notif) {
          const next = { ...this.workNotifications };
          delete next[tid];
          this.workNotifications = next;
          await call('work_notify_opened', { typeId: tid }).catch(() => {});
          const wt = this.workTypes.find((w) => w.id === tid);
          if (wt && notif.newestId) {
            const st = this.workSections[tid];
            const found = st?.rows.find((r) => r.id === notif.newestId);
            if (found) {
              await this.openWorkItem(wt, found);
            }
          }
        }
        break;
      }
    }
  }

  getStartHereSteps(): StartHereStep[] {
    return buildStartHereSteps(this.startHereState);
  }

  async handleStartHereAction(step: StartHereStep): Promise<void> {
    this.startHereState = { ...this.startHereState, [step.id]: true };
    await this.runCommand(step.commandId);
  }

  getStartupHints() {
    return selectStartupHints(this.seenHints, 3);
  }

  markHintSeen(id: string): void {
    if (!this.seenHints.includes(id)) {
      this.seenHints = [...this.seenHints, id];
    }
  }

  dismissHints(dontShowAgain: boolean): void {
    this.hintsOpen = false;
    if (dontShowAgain) {
      this.hintsEnabled = false;
      this.scheduleSaveGlobal();
    }
  }

  // ---- M5: Right Pane Artifacts, Viewers & Link Interception (RPN-01..08, LNK-01..05) ----

  selectArtifact(art: ArtifactEntry): void {
    this.activeArtifact = art;
    this.rightTab = 'artifacts';
    this.artifactsUnseen = false;
    if (this.rightCollapsed) {
      this.rightCollapsed = false;
      this.afterPaneChange();
    }
  }

  openArtifact(art: Omit<ArtifactEntry, 'id'>): void {
    const existing = this.artifactList.find((a) => a.kind === art.kind && a.value === art.value);
    const entry: ArtifactEntry = existing
      ? { ...existing, ...art, id: existing.id }
      : { ...art, id: `art-${Date.now()}-${Math.random().toString(36).slice(2, 6)}` };
    if (existing) {
      this.artifactList = this.artifactList.map((a) => (a.id === entry.id ? entry : a));
    } else {
      this.artifactList = [entry, ...this.artifactList].slice(0, 30);
    }
    this.selectArtifact(entry);
  }

  async syncTurnArtifacts(sid: string): Promise<void> {
    const conv = this.conversations[sid];
    const label = this.tabs.find((t) => t.id === sid)?.title ?? 'Session';
    const cwd = this.sessionMeta[sid]?.cwd || this.workspace;
    const fromChat = conv
      ? extractTurnArtifacts(conv.events, label).map((a) => ({ ...a, cwd, sessionId: sid }))
      : [];
    const cid = this.sessionMeta[sid]?.conversationId || sid;
    const fromBrainRaw = await call<{ kind: string; label: string; value: string; origin: string }[]>(
      'list_brain_artifacts',
      { id: cid },
    ).catch(() => []);
    const fromBrain: ArtifactEntry[] = Array.isArray(fromBrainRaw)
      ? fromBrainRaw.map((b, i) => ({
          id: `brain-${cid.slice(0, 8)}-${i}`,
          kind: 'file',
          label: b.label,
          value: b.value,
          origin: b.origin || 'Antigravity artifact',
          cwd,
          sessionId: sid,
        }))
      : [];
    const merged: ArtifactEntry[] = [];
    const seen = new Set<string>();
    for (const item of [...fromBrain, ...fromChat]) {
      if (seen.has(item.value)) continue;
      seen.add(item.value);
      merged.push(item);
    }
    if (merged.length > 0) {
      this.artifactList = merged;
      if (!this.keepArtifactOpen && (!this.activeArtifact || this.rightTab !== 'artifacts')) {
        this.activeArtifact = merged[0];
        if (this.rightCollapsed || this.rightTab !== 'artifacts') {
          this.artifactsUnseen = true;
        }
      }
    }
  }

  openLink(href: string, label?: string, cwd?: string, sessionId?: string): void {
    const cls = classifyLink(href, cwd || this.workspace);
    if (cls.kind === 'url') {
      this.openArtifact({
        kind: 'url',
        label: label || cls.target,
        value: cls.target,
        origin: 'Link from conversation',
      });
      return;
    }
    if (cls.kind === 'file') {
      const base = cls.target.split(/[\\/]/).filter(Boolean).pop() || cls.target;
      this.openArtifact({
        kind: 'file',
        label: label || base,
        value: cls.target,
        origin: 'Link from conversation',
        cwd: cwd || this.workspace,
        sessionId,
      });
      return;
    }
    if (cls.kind === 'item' && cls.typeId && cls.itemId) {
      void this.openItemLink(cls.typeId, cls.itemId, label || cls.target);
      return;
    }
    if (cls.kind === 'session') {
      this.openSession({ id: cls.target, name: label || cls.target.slice(0, 8) });
      return;
    }
    this.confirmExternalLink(cls.target);
  }

  openLinkContextMenu(
    e: MouseEvent,
    href: string,
    label?: string,
    cwd?: string,
    sessionId?: string,
  ): void {
    e.preventDefault();
    e.stopPropagation();
    const vw = typeof window !== 'undefined' ? window.innerWidth : 1200;
    const vh = typeof window !== 'undefined' ? window.innerHeight : 800;
    const { x, y } = clampContextMenuPos(e.clientX, e.clientY, vw, vh, 220, 112, this.zoom);
    this.closeAllMenus();
    this.linkContextMenu = { x, y, href, label, cwd, sessionId };
  }

  closeLinkContextMenu(): void {
    this.linkContextMenu = null;
  }

  /**
   * Open a URL or local file outside Omega Agent via ShellExecuteW.
   * Normal http/https URLs and regular files open immediately; programs/scripts require confirmation.
   */
  openOutsideOfOmega(href: string, cwd?: string): void {
    const cls = classifyLink(href, cwd || this.workspace);
    const target = cls.target || href;
    if (!target) return;
    if (isProgramOrScriptPath(target)) {
      this.modal = {
        id: 'open-program-confirm',
        title: 'Open outside of Omega',
        body: `"${target}" is a program or script. Opening it outside of Omega may run it. Open it anyway?`,
        buttons: [
          { id: 'open', label: 'Open anyway', danger: true },
          { id: 'cancel', label: 'Cancel', defaultFocus: true },
        ],
        onResult: (btn) => {
          this.modal = null;
          if (btn === 'open') {
            call('open_external', { target }).catch((e) => {
              this.showToast(`Could not open outside of Omega: ${String(e)}`, 'error');
            });
          }
        },
      };
      return;
    }
    call('open_external', { target }).catch((e) => {
      this.showToast(`Could not open outside of Omega: ${String(e)}`, 'error');
    });
  }

  confirmExternalLink(url: string): void {
    this.modal = {
      id: 'open-external-link',
      title: 'Open outside of Omega?',
      body: url,
      buttons: [
        { id: 'open', label: 'Open outside of Omega', primary: true },
        { id: 'copy', label: 'Copy link' },
        { id: 'cancel', label: 'Cancel', defaultFocus: true },
      ],
      onResult: (btn) => {
        this.modal = null;
        if (btn === 'open') {
          call('open_external', { target: url }).catch((e) => {
            this.showToast(`Could not open outside of Omega: ${String(e)}`, 'error');
          });
        } else if (btn === 'copy') {
          navigator.clipboard?.writeText(url).catch(() => {});
          this.showToast('Link copied.', 'ok');
        }
      },
    };
  }

  setRightTab(tab: 'artifacts' | 'steps' | 'help'): void {
    this.rightTab = tab;
    if (tab === 'artifacts') {
      this.artifactsUnseen = false;
    }
    if (this.rightCollapsed) {
      this.rightCollapsed = false;
      this.afterPaneChange();
    } else {
      this.scheduleSaveWorkspace();
    }
  }

  cyclePolicy(): void {
    const order: ('allow-all' | 'scoped' | 'read-only')[] = ['allow-all', 'scoped', 'read-only'];
    const next = order[(order.indexOf(this.selectedPolicy) + 1) % order.length];
    this.setSessionPolicy(next);
  }

  setSessionPolicy(next: 'allow-all' | 'scoped' | 'read-only'): void {
    this.selectedPolicy = next;
    const tab = this.activeTab;
    if (tab?.kind === 'draft' && this.draftSettings[tab.id]) {
      const ds = this.draftSettings[tab.id];
      this.draftSettings = {
        ...this.draftSettings,
        [tab.id]: {
          ...ds,
          policy: next,
          engine: next === 'scoped' ? 'acp' : ds.engine,
        },
      };
    } else if (tab?.kind === 'session' && next === 'scoped') {
      // PRM-03: Choosing Scoped on a Stream session moves it to ACP permanently
      const prevMeta = this.sessionMeta[tab.id] ?? {};
      this.sessionMeta = {
        ...this.sessionMeta,
        [tab.id]: { ...prevMeta, policy: 'scoped', engine: 'acp' },
      };
      this.scheduleSaveGlobal();
    }
    const lbl = next === 'allow-all' ? 'Allow all' : next === 'scoped' ? 'Scoped' : 'Read only';
    this.showToast(`Permissions set to ${lbl}.`, 'info');
  }

  async retryLastPrompt(id: string): Promise<void> {
    const conv = this.conversations[id];
    if (!conv?.lastPrompt) return;
    await this.sendFromComposer(id, conv.lastPrompt, 'send');
  }

  async clearQueueWithUndo(id: string): Promise<void> {
    const prev = this.queues[id];
    if (!prev || prev.items.length === 0) return;
    const savedItems = [...prev.items];
    const snap = await call<QueueSnapshot>('clear_queue', { id }).catch(() => null);
    if (snap) {
      this.queues = { ...this.queues, [id]: snap };
      this.showToast(
        `Cleared ${savedItems.length} queued ${savedItems.length === 1 ? 'prompt' : 'prompts'}.`,
        'info',
        'Undo',
        async () => {
          const cur = this.queues[id];
          if (!cur) return;
          const restored = await call<QueueSnapshot>('set_queue', {
            id,
            version: cur.version,
            items: savedItems,
          }).catch(() => null);
          if (restored) this.queues = { ...this.queues, [id]: restored };
        },
      );
    }
  }

  async removeQueueItemWithUndo(id: string, index: number): Promise<void> {
    const cur = this.queues[id];
    if (!cur || index < 0 || index >= cur.items.length) return;
    const prevItems = [...cur.items];
    const nextItems = cur.items.filter((_, i) => i !== index);
    const snap = await call<QueueSnapshot>('set_queue', {
      id,
      version: cur.version,
      items: nextItems,
    }).catch(() => null);
    if (snap) {
      this.queues = { ...this.queues, [id]: snap };
      this.showToast('Removed queued prompt.', 'info', 'Undo', async () => {
        const latest = this.queues[id];
        if (!latest) return;
        const restored = await call<QueueSnapshot>('set_queue', {
          id,
          version: latest.version,
          items: prevItems,
        }).catch(() => null);
        if (restored) this.queues = { ...this.queues, [id]: restored };
      });
    }
  }

  async moveQueueItem(id: string, index: number, delta: -1 | 1): Promise<void> {
    const cur = this.queues[id];
    const target = index + delta;
    if (!cur || target < 0 || target >= cur.items.length) return;
    const nextItems = [...cur.items];
    const [moved] = nextItems.splice(index, 1);
    nextItems.splice(target, 0, moved);
    const snap = await call<QueueSnapshot>('set_queue', {
      id,
      version: cur.version,
      items: nextItems,
    }).catch(() => null);
    if (snap) this.queues = { ...this.queues, [id]: snap };
  }

  async updateQueueItem(id: string, index: number, newPrompt: string): Promise<void> {
    const cur = this.queues[id];
    if (!cur || index < 0 || index >= cur.items.length) return;
    const nextItems = cur.items.map((it, i) => (i === index ? { ...it, prompt: newPrompt } : it));
    const snap = await call<QueueSnapshot>('set_queue', {
      id,
      version: cur.version,
      items: nextItems,
    }).catch((e) => {
      this.showToast(String(e), 'warn');
      return null;
    });
    if (snap) this.queues = { ...this.queues, [id]: snap };
  }

  async runShellBlock(tabId: string, command: string): Promise<void> {
    const run = `sh-${Date.now()}-${Math.floor(Math.random() * 999)}`;
    const tab = this.tabs.find((t) => t.id === tabId);
    const cwd =
      tab?.kind === 'draft'
        ? this.draftSettings[tabId]?.cwd || this.defaultCwd || this.workspace
        : this.sessionMeta[tabId]?.cwd || this.workspace;

    const blk: ShellBlock = {
      run,
      cmd: command,
      cwd,
      output: '',
      code: null,
      ms: null,
      running: true,
      at: Date.now(),
    };
    this.shellRunToTab.set(run, tabId);
    const prev = this.shellBlocks[tabId] ?? [];
    this.shellBlocks = { ...this.shellBlocks, [tabId]: [...prev, blk] };

    try {
      await shellRun({ run, session: tabId, cwd, command });
    } catch (e) {
      this.onShellEvent({ kind: 'out', run, text: `ERROR: ${String(e)}\n`, err: true });
      this.onShellEvent({ kind: 'end', run, code: 1, ms: 0 });
    }
  }

  async stopShellBlock(run: string): Promise<void> {
    await shellStop(run).catch(() => {});
  }

  removeShellBlock(tabId: string, run: string): void {
    const next = (this.shellBlocks[tabId] ?? []).filter((b) => b.run !== run);
    this.shellBlocks = { ...this.shellBlocks, [tabId]: next };
    call('shell_blocks_save', { id: tabId, blocks: next }).catch(() => {});
  }

  addChip(tabId: string, chip: Omit<ContextChip, 'id'>): void {
    const prev = this.composerChips[tabId] ?? [];
    this.composerChips = {
      ...this.composerChips,
      [tabId]: [...prev, { ...chip, id: `chip-${Date.now()}-${prev.length}` }],
    };
  }

  removeChip(tabId: string, chipId: string): void {
    const prev = this.composerChips[tabId] ?? [];
    this.composerChips = {
      ...this.composerChips,
      [tabId]: prev.filter((c) => c.id !== chipId),
    };
  }

  // Speech synthesis (CNV-09 / CNV-10)
  speakText(msgId: string, rawText: string): void {
    if (typeof window === 'undefined' || !('speechSynthesis' in window)) return;
    if (this.speakingMsgId === msgId) {
      this.stopReading();
      return;
    }
    this.stopReading();
    const cleaned = rawText.replace(/```[\s\S]*?```/g, ' code block omitted ');
    const utt = new SpeechSynthesisUtterance(cleaned);
    utt.onend = () => {
      this.readingAloud = false;
      this.speakingMsgId = null;
    };
    utt.onerror = () => {
      this.readingAloud = false;
      this.speakingMsgId = null;
    };
    this.readingAloud = true;
    this.speakingMsgId = msgId;
    window.speechSynthesis.speak(utt);
  }

  stopReading(): void {
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
    this.readingAloud = false;
    this.speakingMsgId = null;
  }

  // Pin / Rename sessions globally (SES-04, TAB-05)
  togglePinSession(id: string): void {
    if (this.pinnedSessions.includes(id)) {
      this.pinnedSessions = this.pinnedSessions.filter((p) => p !== id);
    } else {
      this.pinnedSessions = [id, ...this.pinnedSessions];
    }
    this.tabs = this.tabs.map((t) =>
      t.id === id ? { ...t, pinned: this.pinnedSessions.includes(id) } : t,
    );
    this.scheduleSaveGlobal();
  }

  removeFromStartedHere(id: string): void {
    const meta = this.sessionMeta[id];
    if (!meta) return;
    this.sessionMeta = { ...this.sessionMeta, [id]: { ...meta, hosted: false } };
    this.scheduleSaveGlobal();
    this.refreshSessions();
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
    await embedAction('hide').catch(() => {});
    const applied = await setNativeZoom(factor).catch(() => factor);
    this.zoom = applied;
    this.applyDomTheme();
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
    if (mode === 'work') {
      void this.refreshWorkModeData(false);
    }
  }

  // ---- M7: Work mode, Git repos, My items & Connectors ----

  async refreshWorkTypes(): Promise<void> {
    const wts = await call<WorkTypeSummary[]>('work_types_list').catch(() => []);
    if (Array.isArray(wts)) {
      const hasMy = this.myItems.length > 0;
      this.workTypes = wts.map((w) => (w.id === 'other' ? { ...w, hasItems: hasMy } : w));
    }
    this.recomputeSourcesDown();
  }

  async refreshGitRepos(): Promise<void> {
    const repos = await call<GitRepoRow[]>('work_git_repos').catch(() => []);
    if (Array.isArray(repos)) {
      this.gitRepos = repos;
    }
  }

  async refreshMyItems(): Promise<void> {
    const items = await call<MyItemRow[]>('my_items_list').catch(() => []);
    if (Array.isArray(items)) {
      this.myItems = items;
      const hasMy = items.length > 0;
      this.workTypes = this.workTypes.map((w) => (w.id === 'other' ? { ...w, hasItems: hasMy } : w));
    }
  }

  async refreshWorkModeData(force = false): Promise<void> {
    await Promise.all([this.refreshWorkTypes(), this.refreshGitRepos(), this.refreshMyItems()]);
    for (const wt of this.workTypes) {
      if (wt.builtin || wt.enabled === false) continue;
      if (wt.placement === 'myItems' && !force) continue;
      const cur = this.workSections[wt.id];
      if (!force && cur && cur.lastGoodAt > 0) continue;
      void this.refreshWorkSection(wt.id, force);
    }
  }

  async refreshWorkSection(id: string, force = false): Promise<void> {
    const prev: WorkSectionState = this.workSections[id] ?? {
      reading: false,
      rows: [],
      lastGoodAt: 0,
      error: null,
      notices: [],
    };
    if (prev.reading) {
      // WRK-05 / CT-05: flash "still reading…" rather than spawning duplicate call
      this.workSections = {
        ...this.workSections,
        [id]: { ...prev, stillReadingFlash: true },
      };
      setTimeout(() => {
        const cur = this.workSections[id];
        if (cur?.stillReadingFlash) {
          this.workSections = {
            ...this.workSections,
            [id]: { ...cur, stillReadingFlash: false },
          };
        }
      }, 1500);
      return;
    }

    this.workSections = {
      ...this.workSections,
      [id]: { ...prev, reading: true, stillReadingFlash: false },
    };

    const wtDef = this.workTypes.find((w) => w.id === id);
    const listVerb = wtDef?.kind === 'messages' ? 'conversations' : 'list';

    try {
      const res = await call<{
        ok?: boolean;
        rows?: WorkSectionState['rows'];
        data?: unknown;
        cached?: boolean;
        cachedAt?: number;
        notices?: string[];
        error?: { code?: string; message?: string; retryable?: boolean; retryAfterSeconds?: number };
      }>('work_type_call', { id, verb: listVerb, refresh: force });

      if (res?.ok) {
        const rawData = res.data as Record<string, unknown> | unknown[] | undefined;
        let rows: WorkSectionState['rows'] = [];
        if (Array.isArray(res.rows)) {
          rows = res.rows;
        } else if (Array.isArray(rawData)) {
          rows = rawData as WorkSectionState['rows'];
        } else if (rawData && Array.isArray(rawData.rows)) {
          rows = rawData.rows as WorkSectionState['rows'];
        } else if (rawData && Array.isArray(rawData.items)) {
          rows = rawData.items as WorkSectionState['rows'];
        }
        // Normalize email/message rows so every row has `title`
        const normalizedRows = rows.map((r) => {
          const rec = r as unknown as Record<string, unknown>;
          return {
            ...r,
            id: String(rec.id ?? ''),
            title: String(rec.title ?? rec.subject ?? rec.id ?? ''),
            fields: (rec.fields as Record<string, unknown>) ?? rec,
          };
        });
        this.workSections = {
          ...this.workSections,
          [id]: {
            reading: false,
            rows: normalizedRows,
            lastGoodAt: res.cachedAt ?? Date.now(),
            error: null,
            notices: Array.isArray(res.notices) ? res.notices : [],
          },
        };
        this.workFailures = { ...this.workFailures, [id]: 0 };
        const existingTimer = this.workRetryTimers.get(id);
        if (existingTimer) {
          clearTimeout(existingTimer);
          this.workRetryTimers.delete(id);
        }
        // NT-01..09: observe new items for notifications & Attention Center Work group
        if (wtDef && !wtDef.builtin) {
          const notifyMode = String((wtDef.def as Record<string, unknown> | undefined)?.notify ?? (wtDef.kind === 'list' ? 'off' : 'unread'));
          if (notifyMode && notifyMode !== 'off') {
            const candidates = normalizedRows.map((r) => {
              const f = (r.fields ?? {}) as Record<string, unknown>;
              const from = (f.from ?? {}) as { name?: string };
              return {
                id: r.id,
                title: r.title,
                sender: String(from.name ?? ''),
                unread: f.unread !== undefined ? Boolean(f.unread) : true,
                isNoise: false,
                isTriaged: Boolean(this.triageEntries[`${id}/${r.id}`]),
                isOwn: false,
                filterMatched: true,
              };
            });
            const dec = await call<{
              attentionCount?: number;
              attentionLabel?: string;
              newestId?: string;
            }>('work_notify_observe', {
              typeId: id,
              label: wtDef.label,
              notify: notifyMode,
              masterEnabled: this.notifyWorkToasts,
              appInFront: typeof document !== 'undefined' ? !document.hidden : true,
              items: candidates,
            }).catch(() => null);
            if (dec && (dec.attentionCount ?? 0) > 0) {
              const latestRow = normalizedRows.find((r) => r.id === dec.newestId) ?? normalizedRows[0];
              this.workNotifications = {
                ...this.workNotifications,
                [id]: {
                  typeId: id,
                  label: wtDef.label,
                  count: dec.attentionCount ?? 0,
                  latestTitle: latestRow?.title ?? '',
                  latestAt: Date.now(),
                  newestId: dec.newestId,
                },
              };
            }
          }
        }
      } else {
        // WRK-05 / CT-09: preserve last-good rows while flagging failure
        const errCode = res?.error?.code ?? 'internal';
        const errMsg = res?.error?.message ?? 'Connector call failed.';
        const retryable = res?.error?.retryable ?? (errCode === 'unavailable' || errCode === 'timeout' || errCode === 'rate_limited');
        const fails = (this.workFailures[id] ?? 0) + 1;
        this.workFailures = { ...this.workFailures, [id]: fails };
        this.workSections = {
          ...this.workSections,
          [id]: {
            ...prev,
            reading: false,
            error: { code: errCode, message: errMsg, retryable },
          },
        };
        const delaySec = nextBackoffSeconds(fails, retryable, res?.error?.retryAfterSeconds ?? 0);
        if (delaySec !== null) {
          const prevTimer = this.workRetryTimers.get(id);
          if (prevTimer) clearTimeout(prevTimer);
          this.workRetryTimers.set(
            id,
            setTimeout(() => {
              this.workRetryTimers.delete(id);
              void this.refreshWorkSection(id, true);
            }, delaySec * 1000),
          );
        }
      }
    } catch (e) {
      this.workSections = {
        ...this.workSections,
        [id]: {
          ...prev,
          reading: false,
          error: { code: 'internal', message: String(e), retryable: true },
        },
      };
    }
    this.recomputeSourcesDown();
  }

  private recomputeSourcesDown(): void {
    const down: string[] = [];
    for (const wt of this.workTypes) {
      if (wt.builtin) continue;
      const st = this.workSections[wt.id];
      if (st?.error) down.push(wt.label);
    }
    this.sourcesDown = down;
  }

  addMyItemPrompt(): void {
    this.modal = {
      id: 'add-my-item',
      title: 'Add to My items',
      body: 'Enter a title or full path / URL (for example "Release checklist | https://example.com/plan" or a folder path):',
      inputLabel: 'Title or path',
      inputValue: '',
      buttons: [
        { id: 'add', label: 'Add', primary: true, defaultFocus: true },
        { id: 'cancel', label: 'Cancel' },
      ],
      onResult: async (btn, val) => {
        this.modal = null;
        if (btn !== 'add' || !val?.trim()) return;
        const raw = val.trim();
        const parts = raw.split('|').map((s) => s.trim());
        const title = parts[0] || raw;
        const target = parts[1] || raw;
        const kind = /^https?:\/\//i.test(target) ? 'link' : /^[a-zA-Z]:[\\/]/.test(target) ? 'path' : 'note';
        const items = await call<MyItemRow[]>('my_item_add', {
          item: { id: '', kind, title, target, note: '', pinned: false, addedAt: Date.now() },
        }).catch(() => null);
        if (Array.isArray(items)) {
          this.myItems = items;
          this.workTypes = this.workTypes.map((w) => (w.id === 'other' ? { ...w, hasItems: items.length > 0 } : w));
          this.showToast(`Added "${title}" to My items.`, 'ok');
        }
      },
    };
  }

  async pinWorkItemToMyItems(
    typeLabel: string,
    row: { id: string; title: string; url?: string },
  ): Promise<void> {
    const items = await call<MyItemRow[]>('my_item_add', {
      item: {
        id: `pin-${row.id}`,
        kind: row.url ? 'link' : 'item',
        title: row.title,
        target: row.url || row.id,
        note: typeLabel,
        pinned: true,
        addedAt: Date.now(),
      },
    }).catch(() => null);
    if (Array.isArray(items)) {
      this.myItems = items;
      this.workTypes = this.workTypes.map((w) => (w.id === 'other' ? { ...w, hasItems: items.length > 0 } : w));
      this.showToast(`Pinned "${row.title}" to My items.`, 'ok');
    }
  }

  async removeMyItem(id: string): Promise<void> {
    const items = await call<MyItemRow[]>('my_item_remove', { id }).catch(() => null);
    if (Array.isArray(items)) {
      this.myItems = items;
      this.workTypes = this.workTypes.map((w) => (w.id === 'other' ? { ...w, hasItems: items.length > 0 } : w));
    }
  }

  async startSessionOnWorkItem(
    typeId: string,
    typeLabel: string,
    row: { id: string; title: string; url?: string; fields?: Record<string, unknown> },
  ): Promise<void> {
    try {
      const snap = await call<{ folder: string; itemFile: string }>('work_item_snapshot', {
        typeId,
        itemId: row.id,
        title: row.title,
        item: row.fields ?? row,
      });
      const id = `new-${Date.now()}`;
      this.draftSettings = {
        ...this.draftSettings,
        [id]: {
          cwd: snap.folder,
          name: `${row.id} · ${row.title}`.slice(0, 64),
          nameEdited: true,
          policy: this.selectedPolicy,
          model: this.selectedModel || 'auto',
          effort: this.selectedEffort,
          agent: this.selectedAgent,
          engine: this.defaultEngine,
        },
      };
      this.composerChips = {
        ...this.composerChips,
        [id]: [{ id: `chip-${row.id}`, kind: 'file', label: `${typeLabel}: ${row.id}`, value: snap.itemFile }],
      };
      const tab: WorkspaceTab = {
        id,
        kind: 'draft',
        title: `${row.id} · ${row.title}`.slice(0, 48),
        edited: false,
      };
      this.tabs = [...this.tabs, tab];
      this.selectTab(id);
      this.startHereState = { ...this.startHereState, skillOrConnectorTried: true };
      this.scheduleSaveWorkspace();
      this.showToast(`Item snapshot saved to ${snap.itemFile}`, 'ok');
    } catch (e) {
      this.showToast(`Could not prepare item folder: ${String(e)}`, 'error');
    }
  }

  openWorkItemPreview(row: { id: string; title: string; url?: string }): void {
    if (row.url && /^https?:\/\//i.test(row.url)) {
      this.openArtifact({
        label: row.title,
        kind: 'url',
        value: row.url,
        origin: 'work',
      });
    }
  }

  async refreshTriage(): Promise<void> {
    const res = await call<{ entries?: Record<string, { state: string; setAt?: number }> }>('triage_get').catch(
      () => null,
    );
    if (res?.entries) {
      this.triageEntries = res.entries;
    }
  }

  async setItemTriage(typeId: string, itemId: string, state: string | null): Promise<void> {
    const res = await call<{ entries?: Record<string, { state: string; setAt?: number }> }>('triage_set', {
      typeId,
      itemId,
      state: state ?? 'clear',
    }).catch(() => null);
    if (res?.entries) {
      this.triageEntries = res.entries;
    }
  }

  async openWorkItem(
    wt: WorkTypeSummary,
    row: { id: string; title: string; url?: string; fields?: Record<string, unknown> },
  ): Promise<void> {
    if (wt.kind === 'list') {
      this.openWorkItemPreview(row);
      return;
    }

    if (wt.kind === 'email') {
      // WC-04: Instant reopen from DPAPI cache while live `get` refreshes in background
      const cached = await call<{ hit?: boolean; cachedAt?: number; payload?: Record<string, unknown> }>(
        'work_cache_read',
        { typeId: wt.id, itemId: row.id, isConv: false },
      ).catch(() => null);
      if (cached?.hit && cached.payload) {
        this.openArtifact({
          kind: 'email',
          label: String(cached.payload.subject ?? row.title),
          value: `item:${wt.id}/${row.id}`,
          origin: wt.label,
          data: {
            typeId: wt.id,
            typeLabel: wt.label,
            itemId: row.id,
            item: { ...(row.fields ?? {}), ...cached.payload },
            cachedAt: cached.cachedAt ?? null,
          },
        });
      }

      type EmailGetRes = {
        ok?: boolean;
        item?: Record<string, unknown>;
        cached?: boolean;
        cachedAt?: number;
        offlineError?: { message?: string };
        error?: { code?: string; message?: string };
      };
      const res: EmailGetRes = await call<EmailGetRes>('work_type_call', {
        id: wt.id,
        verb: 'get',
        params: { id: row.id },
      }).catch((e): EmailGetRes => ({
        ok: false,
        error: { code: 'internal', message: String(e) },
      }));

      if (res?.ok && res.item) {
        this.openArtifact({
          kind: 'email',
          label: String(res.item.subject ?? row.title),
          value: `item:${wt.id}/${row.id}`,
          origin: wt.label,
          data: {
            typeId: wt.id,
            typeLabel: wt.label,
            itemId: row.id,
            item: { ...(row.fields ?? {}), ...res.item },
            cachedAt: res.cached ? res.cachedAt ?? Date.now() : null,
            offlineReason: res.offlineError?.message ?? '',
          },
        });
      } else if (res?.error?.code === 'not_found') {
        this.showToast(`This message is no longer available from ${wt.label}.`, 'warn');
      } else if (!cached?.hit) {
        this.showToast(res?.error?.message ?? `Could not open message from ${wt.label}.`, 'error');
      }
      return;
    }

    if (wt.kind === 'messages') {
      type MsgRes = {
        ok?: boolean;
        rows?: unknown[];
        cached?: boolean;
        cachedAt?: number;
        offlineError?: { message?: string };
        error?: { message?: string };
      };
      const res: MsgRes = await call<MsgRes>('work_type_call', {
        id: wt.id,
        verb: 'messages',
        params: { convId: row.id },
      }).catch((e): MsgRes => ({
        ok: false,
        error: { message: String(e) },
      }));
      if (res?.ok) {
        this.openArtifact({
          kind: 'messages',
          label: row.title,
          value: `item:${wt.id}/${row.id}`,
          origin: wt.label,
          data: {
            typeId: wt.id,
            typeLabel: wt.label,
            convId: row.id,
            title: row.title,
            messages: Array.isArray(res.rows) ? res.rows : [],
            cachedAt: res.cached ? res.cachedAt ?? Date.now() : null,
            offlineReason: res.offlineError?.message ?? '',
          },
        });
      } else {
        this.showToast(res?.error?.message ?? 'Could not load conversation.', 'error');
      }
    }
  }

  async openItemLink(typeId: string, itemId: string, fallbackLabel: string): Promise<void> {
    type ResolveRes = {
      ok?: boolean;
      kind?: string;
      typeId?: string;
      label?: string;
      cached?: boolean;
      cachedAt?: number;
      item?: Record<string, unknown>;
      message?: string;
    };
    const res: ResolveRes = await call<ResolveRes>('work_item_resolve', {
      typeId,
      itemId,
    }).catch((e): ResolveRes => ({
      ok: false,
      message: String(e),
    }));
    if (!res?.ok) {
      this.showToast(res?.message ?? `Could not open item:${typeId}/${itemId}.`, 'warn');
      return;
    }
    if (res.kind === 'email') {
      this.openArtifact({
        kind: 'email',
        label: String(res.item?.subject ?? fallbackLabel),
        value: `item:${typeId}/${itemId}`,
        origin: res.label ?? typeId,
        data: {
          typeId,
          typeLabel: res.label ?? typeId,
          itemId,
          item: res.item ?? {},
          cachedAt: res.cached ? res.cachedAt ?? null : null,
        },
      });
    } else if (res.kind === 'messages') {
      const msgs = Array.isArray(res.item)
        ? res.item
        : Array.isArray((res.item as Record<string, unknown>)?.messages)
          ? ((res.item as Record<string, unknown>).messages as unknown[])
          : [];
      this.openArtifact({
        kind: 'messages',
        label: fallbackLabel,
        value: `item:${typeId}/${itemId}`,
        origin: res.label ?? typeId,
        data: {
          typeId,
          typeLabel: res.label ?? typeId,
          convId: itemId,
          title: fallbackLabel,
          messages: msgs,
          cachedAt: res.cached ? res.cachedAt ?? null : null,
        },
      });
    } else {
      this.openArtifact({
        kind: 'item',
        label: fallbackLabel,
        value: `item:${typeId}/${itemId}`,
        origin: res.label ?? typeId,
        data: res.item ?? {},
      });
    }
  }

  clearTypeWorkCachePrompt(typeId: string, label: string): void {
    this.modal = {
      id: 'clear-work-cache',
      title: `Clear cache for ${label}`,
      body: `Clear the cached items of ${label}? They are read again from the source when you open them.`,
      buttons: [
        { id: 'clear', label: 'Clear', danger: true },
        { id: 'cancel', label: 'Cancel', defaultFocus: true },
      ],
      onResult: async (btn) => {
        this.modal = null;
        if (btn === 'clear') {
          await call('work_cache_clear', { typeId }).catch(() => {});
          this.showToast(`Cleared cached items for ${label}.`, 'ok');
        }
      },
    };
  }

  setComposerHeight(px: number): void {
    this.composerH = px;
    this.scheduleSaveGlobal();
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
    this.linkContextMenu = null;
  }

  // Tab operations (TAB-01..TAB-09)
  openNewDraft(): void {
    const id = `new-${Date.now()}`;
    const now = new Date();
    const mm = String(now.getMonth() + 1).padStart(2, '0');
    const dd = String(now.getDate()).padStart(2, '0');
    const hh = String(now.getHours()).padStart(2, '0');
    const mi = String(now.getMinutes()).padStart(2, '0');
    const defaultFolder = this.defaultCwd || this.workspace;
    const folderLabel = defaultFolder.split(/[\\/]/).filter(Boolean).pop() || 'Session';
    this.draftSettings = {
      ...this.draftSettings,
      [id]: {
        cwd: defaultFolder,
        name: `${folderLabel} · ${mm}/${dd} ${hh}:${mi}`,
        nameEdited: false,
        policy: this.selectedPolicy,
        model: 'auto',
        effort: '',
        agent: '',
        engine: this.defaultEngine,
      },
    };
    const tab: WorkspaceTab = { id, kind: 'draft', title: 'New session', edited: false };
    this.tabs = [...this.tabs, tab];
    this.selectTab(id);
    this.scheduleSaveWorkspace();
  }

  openTerminalTab(
    kind: 'shell' | 'agy' | 'resume' | 'skill' = 'shell',
    cwd?: string,
    sessionId?: string,
    customTitle?: string,
  ): void {
    const targetCwd = cwd || this.workspace || this.defaultCwd;
    const folderLabel = targetCwd.split(/[\\/]/).filter(Boolean).pop() || 'Terminal';
    const title =
      customTitle ||
      (kind === 'agy'
        ? `agy (new): ${folderLabel}`
        : kind === 'resume'
          ? `agy: ${sessionId?.slice(0, 8) ?? folderLabel}`
          : `pwsh: ${folderLabel}`);
    const id = `term-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`;
    const tab: WorkspaceTab = {
      id,
      kind: 'terminal',
      title,
      terminalKind: kind,
      terminalCwd: targetCwd,
      terminalSessionId: sessionId,
    };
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
    this.tabs = this.tabs.map((t) => (t.id === id ? { ...t, unread: false } : t));
    const tab = this.tabs.find((t) => t.id === id);
    if (tab?.kind === 'session' && !this.conversations[id]) {
      this.loadSessionData(id);
    }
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

  async resumeInTui(tabId: string): Promise<void> {
    const tab = this.tabs.find((t) => t.id === tabId);
    if (!tab || tab.kind !== 'session') return;
    const meta = this.sessionMeta[tabId];
    const convId = meta?.conversationId || tabId;
    const cwd = meta?.cwd || this.workspace || this.defaultCwd;
    if (tab.running) {
      this.showToast('Wait for the running turn to finish or stop it before resuming in TUI.', 'warn');
      return;
    }
    await call('acp_close', { id: tabId }).catch(() => {});
    this.acpWarmIds = this.acpWarmIds.filter((w) => w !== tabId);
    this.openTerminalTab('resume', cwd, convId, `TUI: ${tab.title}`);
  }

  private doCloseTab(id: string): void {
    this.setComposerDraft(id, '');
    const idx = this.tabs.findIndex((t) => t.id === id);
    if (idx < 0) return;
    const [removed] = this.tabs.splice(idx, 1);
    this.tabs = [...this.tabs];
    this.closedTabs = pushClosedTab(this.closedTabs, removed);
    if (this.activeTabId === id) {
      const next = this.tabs[Math.min(idx, this.tabs.length - 1)] ?? null;
      this.activeTabId = next ? next.id : null;
    }
    if (removed.kind === 'session') {
      // ENG-09: closing a session tab ends its warm ACP process (now or after turn)
      call('acp_close', { id }).catch(() => {});
      this.acpWarmIds = this.acpWarmIds.filter((w) => w !== id);
    }
    if (removed.kind === 'terminal' && removed.ptyId) {
      // TRM-07: closing a terminal tab terminates its ConPTY job tree
      ptyClose(removed.ptyId).catch(() => {});
    }
    this.scheduleSaveWorkspace();
  }

  reopenClosedTab(): void {
    if (this.closedTabs.length === 0) return;
    const [tab, ...rest] = this.closedTabs;
    this.closedTabs = rest;
    this.tabs = [...this.tabs, tab];
    if (tab.kind === 'session') {
      call('acp_keep', { id: tab.id }).catch(() => {});
    }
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
    const curTitle = tab?.title ?? this.sessionMeta[id]?.name ?? '';
    this.modal = {
      id: 'rename-tab',
      title: 'Rename session',
      body: 'Enter a local display name for this session:',
      inputLabel: 'Name',
      inputValue: curTitle,
      buttons: [
        { id: 'save', label: 'Rename', primary: true, defaultFocus: true },
        { id: 'cancel', label: 'Cancel' },
      ],
      onResult: (btn, val) => {
        this.modal = null;
        if (btn === 'save' && val && val.trim()) {
          const clean = val.trim();
          this.tabs = this.tabs.map((t) => (t.id === id ? { ...t, title: clean } : t));
          this.sessionMeta = {
            ...this.sessionMeta,
            [id]: { ...(this.sessionMeta[id] ?? {}), name: clean },
          };
          this.sessions = this.sessions.map((s) => (s.id === id ? { ...s, name: clean } : s));
          this.scheduleSaveGlobal();
          this.scheduleSaveWorkspace();
        }
      },
    };
  }

  togglePinTab(id: string): void {
    this.togglePinSession(id);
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

  // PRJ-06: Open project folder modal (full path only)
  openProjectFolderDialog(): void {
    this.modal = {
      id: 'open-folder',
      title: 'Open project folder',
      body: 'Type a full path (for example C:\\work\\Project001) or click Browse…',
      inputLabel: 'Folder path',
      inputValue: '',
      buttons: [
        { id: 'browse', label: 'Browse…' },
        { id: 'open', label: 'Open', primary: true, defaultFocus: true },
        { id: 'cancel', label: 'Cancel' },
      ],
      onResult: async (btn, val) => {
        this.modal = null;
        if (btn === 'cancel') return;
        let target = (val ?? '').trim();
        if (btn === 'browse') {
          const picked = await pickDialog('folder', this.workspace, 'Open project folder');
          target = picked[0] ?? '';
        }
        if (!target) return;
        const isFull = /^[a-zA-Z]:[\\/]/.test(target) || /^\\\\[^\\]+\\[^\\]+/.test(target);
        if (!isFull) {
          this.showToast(
            'Type a full path (for example C:\\work\\Project001 …) or use Browse…',
            'warn',
          );
          return;
        }
        await call('open_workspace', { path: target }).catch((e) =>
          this.showToast(`Could not open folder: ${String(e)}`, 'error'),
        );
      },
    };
  }

  async copyActiveConversationMarkdown(): Promise<void> {
    if (!this.activeTab || this.activeTab.kind !== 'session') return;
    const conv = this.conversations[this.activeTab.id];
    if (!conv) return;
    const items = foldEvents(conv.events, conv.streamingDelta, Boolean(this.activeTab.running));
    const md = exportConversationMarkdown(this.activeTab.title, items);
    await navigator.clipboard?.writeText(md).catch(() => {});
    this.showToast('Conversation copied as Markdown.', 'ok');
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
        : 'Stream turns can keep running in the background; ACP turns stop either way.',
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

  openSettingsPage(page: SettingsPageId): void {
    this.settingsPage = page;
    this.openViewTab('settings', 'Settings');
  }

  saveInstructionCategory(cat: string, standing: string, startup: string): void {
    if (cat === 'global') {
      this.instructions = {
        ...this.instructions,
        global: { standing, startup },
      };
    } else {
      this.instructions = {
        ...this.instructions,
        categories: {
          ...this.instructions.categories,
          [cat]: { standing, startup },
        },
      };
    }
    this.scheduleSaveGlobal();
  }

  async exportProfileToClipboardOrFile(): Promise<void> {
    const prof = await call<Record<string, unknown>>('profile_export', {
      name: 'Omega Agent Profile',
    }).catch(() => null);
    if (!prof) return;
    const text = JSON.stringify(prof, null, 2);
    await navigator.clipboard?.writeText(text).catch(() => {});
    this.showToast('Profile JSON exported (zero secrets included) and copied to clipboard.', 'ok');
  }

  sendToAnotherSessionPrompt(): void {
    const cur = this.activeTab;
    if (!cur || cur.kind !== 'session') return;
    const conv = this.conversations[cur.id];
    const lastReply = conv
      ? [...conv.events]
          .reverse()
          .find((e) => e.type === 'assistant.message')?.data?.content
      : '';
    const others = this.tabs.filter((t) => t.kind === 'session' && t.id !== cur.id);
    if (others.length === 0) {
      this.showToast('Open another session tab first to Send to it.', 'info');
      return;
    }
    const target = others[0];
    this.modal = {
      id: 'send-to-session',
      title: `Send last reply to "${target.title}"`,
      body: 'Edit the text to send to the other session tab:',
      inputLabel: 'Prompt text',
      inputValue: String(lastReply || '').slice(0, 1500),
      buttons: [
        { id: 'send', label: 'Send', primary: true, defaultFocus: true },
        { id: 'cancel', label: 'Cancel' },
      ],
      onResult: async (btn, val) => {
        this.modal = null;
        if (btn === 'send' && val?.trim()) {
          this.selectTab(target.id);
          await this.sendFromComposer(target.id, val.trim(), 'send');
        }
      },
    };
  }

  async runCommand(id: string): Promise<void> {
    this.closeAllMenus();
    switch (id) {
      case 'session.new':
        this.openNewDraft();
        break;
      case 'window.console':
        this.openTerminalTab('shell');
        break;
      case 'terminal.agy':
        this.openTerminalTab('agy');
        break;
      case 'view.refresh':
        await this.refreshSessions();
        if (this.leftMode === 'work') {
          await this.refreshWorkModeData(true);
        }
        if (this.activeTab?.kind === 'session') {
          await this.loadSessionData(this.activeTab.id);
        }
        break;
      case 'file.add_work_type':
      case 'work.connectors':
        this.openViewTab('connectors', 'Connectors');
        break;
      case 'work.add_item':
        this.addMyItemPrompt();
        break;
      case 'file.open_folder':
        this.openProjectFolderDialog();
        break;
      case 'file.reveal_folder':
        if (this.workspace) {
          await call('reveal', { path: this.workspace }).catch(() => {});
        }
        break;
      case 'file.copy_md':
        await this.copyActiveConversationMarkdown();
        break;
      case 'session.stop':
        if (this.activeTabId) await this.stopTurn(this.activeTabId);
        break;
      case 'session.clear_queue':
        if (this.activeTabId) await this.clearQueueWithUndo(this.activeTabId);
        break;
      case 'session.copy_id':
        if (this.activeTabId) {
          await navigator.clipboard?.writeText(this.activeTabId).catch(() => {});
          this.showToast('Session ID copied.', 'ok');
        }
        break;
      case 'view.theme.light':
        await this.setTheme('light');
        break;
      case 'view.theme.dark':
        await this.setTheme('dark');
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
      case 'palette.open':
        this.paletteOpen = !this.paletteOpen;
        break;
      case 'automate.dialog':
      case 'automate.chain':
        this.automationsOpen = true;
        break;
      case 'automate.pause_all':
        await call('automations_pause_all', { paused: true }).catch(() => {});
        this.showToast('Paused all automations.', 'info');
        break;
      case 'automate.resume_all':
        await call('automations_pause_all', { paused: false }).catch(() => {});
        this.showToast('Resumed all automations.', 'ok');
        break;
      case 'session.send_to':
        this.sendToAnotherSessionPrompt();
        break;
      case 'file.profile_export':
        await this.exportProfileToClipboardOrFile();
        break;
      case 'file.profile_import':
        this.profileImportOpen = true;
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
      case 'help.updates':
        this.openViewTab('doctor', 'Doctor');
        break;
      case 'help.setup':
        this.setupWizardOpen = true;
        break;
      case 'file.backup':
      case 'file.restore':
        this.openViewTab('doctor', 'Doctor');
        break;
      case 'account.signin':
        await this.addAccount();
        break;
      case 'account.manage':
        this.openSettingsPage('accounts');
        break;
      case 'account.signout':
        await this.signOutAccount();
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
          title: 'About Omega Agent',
          body: `Omega Agent - Unified AI Session Manager (omega) v${this.version}\nBackend: ${this.backendLabel}\nEngine: ${this.engineName}${this.engineVersion ? ` ${this.engineVersion}` : ''}\nHome: ${this.shHome}\nWorkspace: ${this.workspace}`,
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
      case 'help.hints':
        this.hintsOpen = true;
        break;
      case 'help.whats_new':
        this.whatsNewOpen = true;
        break;
      case 'session.handoff':
        if (this.activeTab?.kind === 'session') {
          await this.startHandoff(this.activeTab.id);
        }
        break;
      case 'file.exit':
        await this.requestClose('exit');
        break;
      default:
        this.showToast(`Command "${id}" is scheduled for an upcoming milestone.`);
        break;
    }
  }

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

  showToast(
    text: string,
    severity: 'info' | 'ok' | 'warn' | 'error' = 'info',
    actionLabel?: string,
    onAction?: () => void,
  ): void {
    this.toast = { text, severity, actionLabel, onAction };
    this.announce(text);
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toast = null;
    }, actionLabel ? 10_000 : 4500);
  }

  dismissToast(): void {
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toast = null;
  }

  private afterPaneChange(): void {
    embedAction('hide').catch(() => {});
    this.scheduleSaveWorkspace();
  }

  private buildGlobalSnapshot(): Record<string, unknown> {
    return {
      ...this.rawGlobal,
      meta: this.sessionMeta,
      pinnedSessions: this.pinnedSessions,
      folderPresets: this.folderPresets,
      composerH: this.composerH,
      theme: this.theme,
      zoom: this.zoom,
      density: this.density,
      animations: this.animations,
      ribbonMode: this.ribbonMode,
      ribbonCollapsed: this.ribbonCollapsed,
      uiMode: this.uiMode,
      autoRead: this.autoRead,
      encourageParallelTools: this.encourageParallelTools,
      voiceEngine: this.voiceEngine,
      voicePythonPath: this.voicePythonPath,
      instructions: this.instructions,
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
