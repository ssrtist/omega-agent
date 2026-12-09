import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

export interface ShEvent {
  kind: string;
  [key: string]: unknown;
}

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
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

export async function onCloseRequested(
  handler: (event: { preventDefault: () => void }) => void | Promise<void>,
): Promise<UnlistenFn> {
  if (!isTauriEnv()) return () => {};
  return getCurrentWindow().onCloseRequested(handler);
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
        shHome: '~\\.simple-harness',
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
        version: '1.0.0',
        backend: 'Tauri · Rust',
        engineName: 'Antigravity CLI',
        shHome: '~\\.simple-harness',
      } as T;
    case 'work_types_list':
      return [
        { id: 'repos', label: 'Git repos', icon: 'branch', kind: 'list', source: 'builtin', visibleInSimple: true, builtin: true, health: { state: 'ok' } },
        { id: 'other', label: 'My items', icon: 'bookmark', kind: 'list', source: 'builtin', visibleInSimple: false, builtin: true, health: { state: 'ok' } },
      ] as T;
    default:
      return { ok: true } as T;
  }
}
