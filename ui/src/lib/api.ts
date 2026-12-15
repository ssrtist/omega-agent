import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

export interface ShEvent {
  kind: string;
  [key: string]: unknown;
}

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function mediaSrc(filePath: string): string {
  if (!filePath || !isTauriEnv()) return '';
  return convertFileSrc(filePath, 'omega-media');
}

export async function call<T = unknown>(
  cmd: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  if (!isTauriEnv()) {
    return mockCall<T>(cmd, args);
  }
  return invoke<T>('call', { cmd, args });
}

export async function setTitlebarTheme(theme: string): Promise<void> {
  if (!isTauriEnv()) return;
  await invoke('titlebar', { theme });
}

export async function setNativeZoom(factor: number): Promise<number> {
  const clamped = Math.min(1.75, Math.max(0.5, factor));
  if (!isTauriEnv()) return clamped;
  return invoke<number>('zoom', { factor: clamped });
}

export async function pickDialog(
  mode: 'folder' | 'file' | 'files' | 'folders' | 'zip',
  start?: string,
  title?: string,
): Promise<string[]> {
  if (!isTauriEnv()) return [];
  return invoke<string[]>('pick', { mode, start, title });
}

export async function embedAction(
  action: string,
  args: Record<string, unknown> = {},
): Promise<unknown> {
  if (!isTauriEnv()) return { ok: true };
  return invoke('embed', { action, args });
}

export async function closeWindow(): Promise<void> {
  if (!isTauriEnv()) return;
  await getCurrentWindow().destroy();
}

export async function minimizeWindow(): Promise<void> {
  if (!isTauriEnv()) return;
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeWindow(): Promise<boolean> {
  if (!isTauriEnv()) return false;
  const win = getCurrentWindow();
  await win.toggleMaximize();
  return win.isMaximized();
}

export async function isWindowMaximized(): Promise<boolean> {
  if (!isTauriEnv()) return false;
  return getCurrentWindow().isMaximized();
}

export async function onWindowResized(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriEnv()) return () => {};
  return getCurrentWindow().onResized(() => handler());
}

export async function onCloseRequested(
  handler: (event: { preventDefault: () => void }) => void | Promise<void>,
): Promise<UnlistenFn> {
  if (!isTauriEnv()) return () => {};
  return getCurrentWindow().onCloseRequested(handler);
}

export interface ShellEvent {
  kind: 'out' | 'end';
  run: string;
  text?: string;
  err?: boolean;
  code?: number;
  ms?: number;
}

export async function shellRun(args: {
  run: string;
  session: string;
  cwd: string;
  command: string;
}): Promise<{ run: string; pid: number; shell: string; shellPath: string; cwd: string }> {
  if (!isTauriEnv()) {
    return { run: args.run, pid: 0, shell: 'pwsh', shellPath: 'pwsh.exe', cwd: args.cwd };
  }
  return invoke('shell_run', { args });
}

export async function shellStop(run: string): Promise<void> {
  if (!isTauriEnv()) return;
  await invoke('shell_stop', { run });
}

export async function listenShell(handler: (ev: ShellEvent) => void): Promise<UnlistenFn> {
  if (!isTauriEnv()) return () => {};
  return listen<ShellEvent>('sh-shell', (ev) => handler(ev.payload));
}

export async function ptyOpen(
  args: { kind: string; cwd?: string; sessionId?: string; cols?: number; rows?: number },
  onBytes: (chunk: Uint8Array) => void,
): Promise<{ id: string; kind: string; shell: string; folder: string; pid: number }> {
  if (!isTauriEnv()) {
    return { id: `mock-pty-${Date.now()}`, kind: args.kind, shell: 'pwsh', folder: args.cwd ?? '', pid: 0 };
  }
  const ch = new Channel<ArrayBuffer>();
  ch.onmessage = (msg) => {
    if (msg instanceof ArrayBuffer) {
      onBytes(new Uint8Array(msg));
    } else if (ArrayBuffer.isView(msg)) {
      onBytes(new Uint8Array((msg as ArrayBufferView).buffer));
    }
  };
  return invoke('pty_open', { args, onData: ch });
}

export async function ptyWrite(id: string, data: string): Promise<void> {
  if (!isTauriEnv()) return;
  await invoke('pty_write', { id, data });
}

export async function ptyResize(id: string, cols: number, rows: number): Promise<void> {
  if (!isTauriEnv()) return;
  await invoke('pty_resize', { id, cols, rows });
}

export async function ptyClose(id: string): Promise<void> {
  if (!isTauriEnv()) return;
  await invoke('pty_close', { id });
}

export async function ptyAttach(
  id: string,
  onBytes: (chunk: Uint8Array) => void,
): Promise<{ snapshot: string; dropped: number; exit: number | null }> {
  if (!isTauriEnv()) return { snapshot: '', dropped: 0, exit: null };
  const ch = new Channel<ArrayBuffer>();
  ch.onmessage = (msg) => {
    if (msg instanceof ArrayBuffer) {
      onBytes(new Uint8Array(msg));
    } else if (ArrayBuffer.isView(msg)) {
      onBytes(new Uint8Array((msg as ArrayBufferView).buffer));
    }
  };
  return invoke('pty_attach', { id, onData: ch });
}

export async function ptyList(): Promise<{ id: string; kind: string; shell: string; folder: string; pid: number }[]> {
  if (!isTauriEnv()) return [];
  return invoke('pty_list');
}

export async function listenSh(handler: (events: ShEvent[]) => void): Promise<UnlistenFn> {
  if (!isTauriEnv()) return () => {};
  return listen<ShEvent[]>('sh', (ev) => {
    const payload = Array.isArray(ev.payload) ? ev.payload : [ev.payload];
    handler(payload);
  });
}

// Lightweight fallback for browser-only dev preview and jsdom unit tests
function mockCall<T>(cmd: string, _args: Record<string, unknown>): T {
  switch (cmd) {
    case 'get_config':
      return {
        backend: 'rust',
        engineId: 'agy',
        engineName: 'Antigravity CLI',
        agyPath: 'agy',
        shHome: '~\\.omega',
        workspace: 'C:\\working\\demo',
        workspaceName: 'demo',
        defaultCwd: 'C:\\working\\demo',
        maxConcurrent: 4,
        version: '1.0.0',
        engine: {
          name: 'Antigravity CLI',
          found: true,
          version: '1.5.27',
          version_ok: true,
        },
      } as T;
    case 'get_global':
      return {
        theme: 'classic',
        zoom: 1.0,
        density: 'comfortable',
        animations: 'on',
        ribbonMode: 'full',
        ribbonCollapsed: false,
        uiMode: 'simple',
        autoRead: false,
        viewDefaults: {
          toolCalls: true,
          skillLoads: true,
          subAgents: true,
          notifications: true,
          sessionEvents: false,
          compactTools: false,
        },
        workTypes: [],
        myItems: { pinned: [], connectors: [] },
        pinnedSessions: [],
      } as T;
    case 'get_workspace':
      return {
        tabs: [],
        active: null,
        widths: { left: 300, right: 480 },
        leftRail: false,
        rightCollapsed: true,
        leftMode: 'sessions',
      } as T;
    case 'list_workspaces':
      return { last: 'C:\\working\\demo', recent: [] } as T;
    case 'about_static':
      return {
        productName: 'Omega Agent',
        fullName: 'Omega Agent - Unified AI Session Manager',
        shortName: 'omega',
        version: '1.0.0',
        backend: 'Tauri · Rust',
        engineName: 'Antigravity CLI',
        shHome: '~\\.omega',
      } as T;
    case 'work_types_list':
      return [
        { id: 'repos', label: 'Git repos', icon: 'branch', kind: 'list', source: 'builtin', visibleInSimple: true, builtin: true, health: { state: 'ok' } },
        { id: 'other', label: 'My items', icon: 'bookmark', kind: 'list', source: 'builtin', visibleInSimple: false, builtin: true, health: { state: 'ok' } },
      ] as T;
    case 'models_list':
      return {
        models: [
          { id: 'auto', label: 'Auto (default)', group: 'top', price: '', efforts: [], defaultEffort: '' },
          {
            id: 'gemini-4-neon',
            label: 'Gemini 4 Neon',
            group: 'top',
            price: 'hi',
            efforts: ['low', 'medium', 'high', 'xhigh'],
            defaultEffort: 'high',
          },
          {
            id: 'gemini-4-hydrogen',
            label: 'Gemini 4 Hydrogen',
            group: 'top',
            price: 'low',
            efforts: ['low', 'medium', 'high', 'xhigh'],
            defaultEffort: 'high',
          },
        ],
        efforts: ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'],
        source: 'mock',
      } as T;
    case 'list_sessions':
      return { sessions: [], total: 0 } as T;
    case 'read_events':
      return { offset: 0, start: 0, size: 0, events: [], truncated: false } as T;
    case 'get_queue':
      return { id: String(_args.id ?? ''), items: [], version: 0, running: false, held: false } as T;
    case 'shell_blocks_get':
      return [] as T;
    default:
      return { ok: true } as T;
  }
}
