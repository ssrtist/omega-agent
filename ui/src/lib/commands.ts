import type { UiMode } from './uimode.ts';

export type CommandGroup =
  | 'Help'
  | 'Window'
  | 'Layout'
  | 'File'
  | 'Session'
  | 'Automate'
  | 'View'
  | 'Library'
  | 'Account'
  | 'Attention';

export interface CommandContext {
  uiMode: UiMode;
  theme: 'classic' | 'light' | 'dark' | 'hc';
  hasActiveSession: boolean;
  activeTurnRunning: boolean;
  queueLength: number;
  hasReportIssueUrl: boolean;
  hasUpdateUrl: boolean;
  signedIn: boolean;
  leftRail: boolean;
  rightCollapsed: boolean;
}

export interface AppCommand {
  id: string;
  label: string;
  shortLabel?: string;
  icon: string;
  group: CommandGroup;
  keys?: string;
  help: string;
  search?: string;
  palette: boolean;
  visible?: (ctx: CommandContext) => boolean;
  enabled?: (ctx: CommandContext) => boolean;
}

export function formatCommandTooltip(cmd: AppCommand): string {
  return cmd.keys ? `${cmd.label} (${cmd.keys})` : cmd.label;
}

/**
 * RIB-01: Single authoritative command registry read by QAT, Ribbon, File menu, Palette, and Keyboard shortcuts.
 */
export const APP_COMMANDS: readonly AppCommand[] = [
  {
    id: 'session.new',
    label: 'New session',
    icon: 'add',
    group: 'Session',
    keys: 'Ctrl+N',
    help: 'Start a new Antigravity session in a tab',
    search: 'chat prompt start create',
    palette: true,
  },
  {
    id: 'file.open_folder',
    label: 'Open project folder…',
    shortLabel: 'Open folder…',
    icon: 'window_new',
    group: 'File',
    help: 'Open another project folder in a new Simple Harness window',
    search: 'workspace directory switch',
    palette: true,
  },
  {
    id: 'file.reveal_folder',
    label: 'Go to the project folder',
    shortLabel: 'Explorer',
    icon: 'folder_open',
    group: 'File',
    help: 'Reveal the current project folder in File Explorer',
    search: 'explorer reveal workspace',
    palette: true,
  },
  {
    id: 'palette.open',
    label: 'Go to…',
    icon: 'search',
    group: 'Window',
    keys: 'Ctrl+K',
    help: 'Search commands, settings, sessions and transcripts',
    search: 'command palette find jump',
    palette: false,
  },
  {
    id: 'view.refresh',
    label: 'Refresh',
    icon: 'arrow_sync',
    group: 'View',
    keys: 'F5',
    help: 'Refresh the active lists and session state',
    search: 'reload sync',
    palette: true,
  },
  {
    id: 'session.stop',
    label: 'Stop',
    icon: 'stop',
    group: 'Session',
    keys: 'Esc Esc',
    help: 'Stop the running turn in the active tab',
    search: 'cancel abort halt',
    palette: true,
    enabled: (ctx) => ctx.activeTurnRunning,
  },
  {
    id: 'session.clear_queue',
    label: 'Clear queue',
    icon: 'delete',
    group: 'Session',
    help: 'Remove all queued prompts from the active session',
    palette: true,
    enabled: (ctx) => ctx.queueLength > 0,
  },
  {
    id: 'session.send_to',
    label: 'Send to…',
    icon: 'arrow_forward',
    group: 'Session',
    help: 'Send the last reply to another session tab',
    palette: true,
    enabled: (ctx) => ctx.hasActiveSession,
  },
  {
    id: 'automate.chain',
    label: 'Chain to another session…',
    icon: 'flow',
    group: 'Automate',
    help: 'Automatically send output to another session when a turn finishes',
    palette: true,
    visible: (ctx) => ctx.uiMode === 'power',
  },
  {
    id: 'window.console',
    label: 'Console',
    icon: 'window_console',
    group: 'Window',
    help: 'Open a PowerShell or Antigravity CLI terminal tab',
    search: 'terminal powershell agy shell',
    palette: true,
  },
  {
    id: 'library.skills',
    label: 'Skills',
    icon: 'puzzle_piece',
    group: 'Library',
    help: 'Open the Skills hub',
    palette: true,
  },
  {
    id: 'library.agents',
    label: 'Custom agents',
    icon: 'bot',
    group: 'Library',
    help: 'Inspect and configure custom agents',
    palette: true,
    visible: (ctx) => ctx.uiMode === 'power',
  },
  {
    id: 'session.rename',
    label: 'Rename…',
    icon: 'rename',
    group: 'Session',
    help: 'Rename the active session locally',
    palette: true,
    enabled: (ctx) => ctx.hasActiveSession,
  },
  {
    id: 'session.copy_id',
    label: 'Copy ID',
    icon: 'copy',
    group: 'Session',
    help: 'Copy the active session identifier',
    palette: true,
    enabled: (ctx) => ctx.hasActiveSession,
  },
  {
    id: 'session.close_tab',
    label: 'Close tab',
    icon: 'dismiss',
    group: 'Window',
    keys: 'Ctrl+Q',
    help: 'Close the current tab',
    palette: false,
  },
  {
    id: 'session.reopen_tab',
    label: 'Reopen closed tab',
    icon: 'arrow_undo',
    group: 'Window',
    keys: 'Ctrl+Shift+T',
    help: 'Reopen the most recently closed tab',
    palette: true,
  },
  {
    id: 'session.pin',
    label: 'Pin',
    icon: 'pin',
    group: 'Session',
    help: 'Pin or unpin the active session',
    palette: true,
    enabled: (ctx) => ctx.hasActiveSession,
  },
  {
    id: 'automate.dialog',
    label: 'Automations',
    icon: 'calendar_clock',
    group: 'Automate',
    help: 'Manage scheduled and chained automations',
    palette: true,
    visible: (ctx) => ctx.uiMode === 'power',
  },
  {
    id: 'automate.pause_all',
    label: 'Pause all',
    icon: 'pause',
    group: 'Automate',
    help: 'Pause all scheduled automations in this project folder',
    palette: true,
    visible: (ctx) => ctx.uiMode === 'power',
  },
  {
    id: 'automate.resume_all',
    label: 'Resume all',
    icon: 'play',
    group: 'Automate',
    help: 'Resume paused automations in this project folder',
    palette: true,
    visible: (ctx) => ctx.uiMode === 'power',
  },
  {
    id: 'view.theme.classic',
    label: 'Theme: Classic',
    shortLabel: 'Classic',
    icon: 'color',
    group: 'View',
    help: 'Switch to the Classic theme',
    palette: true,
    enabled: (ctx) => ctx.theme !== 'classic',
  },
  {
    id: 'view.theme.light',
    label: 'Theme: Light',
    shortLabel: 'Light',
    icon: 'color',
    group: 'View',
    help: 'Switch to the Light theme',
    palette: true,
    enabled: (ctx) => ctx.theme !== 'light',
  },
  {
    id: 'view.theme.dark',
    label: 'Theme: Dark',
    shortLabel: 'Dark',
    icon: 'color',
    group: 'View',
    help: 'Switch to the Dark theme',
    palette: true,
    enabled: (ctx) => ctx.theme !== 'dark',
  },
  {
    id: 'view.theme.hc',
    label: 'Theme: High contrast',
    shortLabel: 'High contrast',
    icon: 'color',
    group: 'View',
    help: 'Switch to the High contrast theme',
    palette: true,
    enabled: (ctx) => ctx.theme !== 'hc',
  },
  {
    id: 'layout.left_pane',
    label: 'Left pane',
    icon: 'panel_left',
    group: 'Layout',
    keys: 'Ctrl+B',
    help: 'Expand or collapse the left pane to a rail',
    palette: true,
  },
  {
    id: 'layout.right_pane',
    label: 'Right pane',
    icon: 'panel_right',
    group: 'Layout',
    keys: 'Ctrl+Alt+B',
    help: 'Show or hide the right pane',
    palette: true,
  },
  {
    id: 'layout.maximize',
    label: 'Maximize the conversation',
    icon: 'maximize',
    group: 'Layout',
    keys: 'Ctrl+Shift+M',
    help: 'Collapse side panes to maximize the centre conversation',
    palette: true,
  },
  {
    id: 'layout.reset',
    label: 'Reset layout',
    icon: 'layout_column_three',
    group: 'Layout',
    help: 'Reset pane widths to 300 and 480 px and show both panes',
    palette: true,
  },
  {
    id: 'layout.simple',
    label: 'Simple layout',
    shortLabel: 'Simple',
    icon: 'text_bullet_list_square',
    group: 'Layout',
    help: 'Show everyday controls only',
    palette: true,
    enabled: (ctx) => ctx.uiMode !== 'simple',
  },
  {
    id: 'layout.power',
    label: 'Power layout',
    shortLabel: 'Power',
    icon: 'apps',
    group: 'Layout',
    help: 'Show all controls and indicators',
    palette: true,
    enabled: (ctx) => ctx.uiMode !== 'power',
  },
  {
    id: 'view.autoread',
    label: 'Auto-read',
    icon: 'speaker_2',
    group: 'View',
    help: 'Read completed assistant replies aloud',
    palette: true,
  },
  {
    id: 'view.ribbon_collapse',
    label: 'Collapse the ribbon',
    icon: 'layout_row_two',
    group: 'View',
    keys: 'Ctrl+F1',
    help: 'Collapse or expand the ribbon body',
    palette: true,
  },
  {
    id: 'attention.open',
    label: 'Attention Center',
    icon: 'warning',
    group: 'Attention',
    keys: 'Ctrl+J',
    help: 'Open the Attention Center or jump to the next item that needs you',
    palette: true,
  },
  {
    id: 'file.settings',
    label: 'Settings…',
    shortLabel: 'Settings',
    icon: 'settings',
    group: 'File',
    keys: 'Ctrl+,',
    help: 'Open Settings',
    palette: true,
  },
  {
    id: 'file.copy_md',
    label: 'Copy conversation as Markdown',
    icon: 'copy',
    group: 'File',
    help: 'Copy the active conversation as Markdown',
    palette: true,
    enabled: (ctx) => ctx.hasActiveSession,
  },
  {
    id: 'file.profile_import',
    label: 'Import profile…',
    icon: 'arrow_import',
    group: 'File',
    help: 'Import settings and work types from a profile JSON',
    palette: true,
  },
  {
    id: 'file.profile_export',
    label: 'Export profile…',
    icon: 'arrow_export',
    group: 'File',
    help: 'Export settings and work types (without secrets) to a profile JSON',
    palette: true,
  },
  {
    id: 'file.backup',
    label: 'Backup state…',
    icon: 'arrow_download',
    group: 'File',
    help: 'Create a zip backup of Simple Harness state',
    palette: true,
  },
  {
    id: 'file.restore',
    label: 'Restore state…',
    icon: 'arrow_upload',
    group: 'File',
    help: 'Restore Simple Harness state from a zip backup',
    palette: true,
  },
  {
    id: 'file.add_work_type',
    label: 'Add work type…',
    icon: 'plug_connected',
    group: 'File',
    help: 'Configure a new custom work type',
    palette: true,
  },
  {
    id: 'account.signin',
    label: 'Add account…',
    icon: 'person_circle',
    group: 'Account',
    help: 'Sign in to another Antigravity CLI account',
    palette: true,
  },
  {
    id: 'account.manage',
    label: 'Manage accounts…',
    icon: 'person_circle',
    group: 'Account',
    help: 'Switch or manage saved Antigravity account profiles',
    palette: true,
  },
  {
    id: 'account.signout',
    label: 'Sign out…',
    icon: 'sign_out',
    group: 'Account',
    help: 'Sign out of the active Antigravity CLI account',
    palette: false,
  },
  {
    id: 'account.secrets',
    label: 'Connector secrets…',
    icon: 'key',
    group: 'Account',
    help: 'Manage connector secrets in Settings Accounts',
    palette: true,
  },
  {
    id: 'help.getting_started',
    label: 'Getting started',
    icon: 'rocket',
    group: 'Help',
    help: 'Open the Getting started section in the Help tab',
    palette: true,
  },
  {
    id: 'help.guide',
    label: 'User guide',
    icon: 'document',
    group: 'Help',
    keys: 'F1',
    help: 'Open the User guide in the Help tab',
    palette: true,
  },
  {
    id: 'help.shortcuts',
    label: 'Keyboard shortcuts',
    icon: 'keyboard',
    group: 'Help',
    keys: 'Ctrl+/',
    help: 'Open the Keyboard shortcuts view',
    palette: true,
  },
  {
    id: 'help.hints',
    label: 'Hints…',
    icon: 'sparkle',
    group: 'Help',
    help: 'Show startup hint cards',
    palette: true,
  },
  {
    id: 'help.whats_new',
    label: "What's new",
    icon: 'gift',
    group: 'Help',
    help: "Show the What's new summary",
    palette: true,
  },
  {
    id: 'help.doctor',
    label: 'Doctor',
    icon: 'shield',
    group: 'Help',
    help: 'Check prerequisites and connector health',
    palette: true,
  },
  {
    id: 'help.report_issue',
    label: 'Report issue',
    icon: 'ticket_diagonal',
    group: 'Help',
    help: 'Open the configured issue tracker',
    palette: true,
    visible: (ctx) => ctx.hasReportIssueUrl,
  },
  {
    id: 'help.updates',
    label: 'Updates',
    icon: 'arrow_clockwise',
    group: 'Help',
    help: 'Check for Simple Harness updates',
    palette: true,
    visible: (ctx) => ctx.hasUpdateUrl,
  },
  {
    id: 'help.about',
    label: 'About Simple Harness',
    shortLabel: 'About',
    icon: 'info',
    group: 'Help',
    help: 'Show Simple Harness version and paths',
    palette: true,
  },
  {
    id: 'file.exit',
    label: 'Exit',
    icon: 'sign_out',
    group: 'File',
    help: 'Close this Simple Harness window',
    palette: true,
  },
];

export function getCommand(id: string): AppCommand | undefined {
  return APP_COMMANDS.find((c) => c.id === id);
}
