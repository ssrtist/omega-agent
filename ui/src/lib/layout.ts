export const DEFAULT_LEFT_WIDTH = 300;
export const DEFAULT_RIGHT_WIDTH = 480;
export const MIN_LEFT_WIDTH = 220;
export const MIN_RIGHT_WIDTH = 260;
export const CENTER_KEEP = 480;
export const RAIL_WIDTH = 40;
export const COLLAPSED_RIGHT_EDGE = 22;
export const SPLITTER_WIDTH = 4;

export const WIDE_BREAKPOINT = 1440;
export const MEDIUM_BREAKPOINT = 1100;
export const SIMPLIFIED_RIBBON_HEIGHT = 600;

export const ZOOM_STEPS = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75] as const;

export type Breakpoint = 'wide' | 'medium' | 'narrow';
export type LayoutPreset = 'C' | 'LCR' | 'LC' | 'CR';

export const LAYOUT_CYCLE: readonly LayoutPreset[] = ['C', 'LCR', 'LC', 'CR'];

export interface PaneState {
  leftRail: boolean;
  rightCollapsed: boolean;
}

export interface ComputedLayout {
  breakpoint: Breakpoint;
  leftWidth: number;
  rightWidth: number;
  leftInGrid: boolean;
  rightInGrid: boolean;
  leftAsDrawer: boolean;
  rightAsDrawer: boolean;
  forceSimplifiedRibbon: boolean;
}

export function getBreakpoint(windowWidth: number): Breakpoint {
  if (windowWidth >= WIDE_BREAKPOINT) return 'wide';
  if (windowWidth >= MEDIUM_BREAKPOINT) return 'medium';
  return 'narrow';
}

export function clampLeftWidth(saved: number, windowWidth: number): number {
  const maxByPct = Math.floor(windowWidth * 0.4);
  const maxByCenter = windowWidth - (CENTER_KEEP + SPLITTER_WIDTH);
  const maxAllowed = Math.max(MIN_LEFT_WIDTH, Math.min(maxByPct, maxByCenter));
  return Math.max(MIN_LEFT_WIDTH, Math.min(Math.round(saved), maxAllowed));
}

export function clampRightWidth(saved: number, windowWidth: number): number {
  const maxByPct = Math.floor(windowWidth * 0.6);
  const maxAllowed = Math.max(MIN_RIGHT_WIDTH, maxByPct);
  return Math.max(MIN_RIGHT_WIDTH, Math.min(Math.round(saved), maxAllowed));
}

export function computeLayout(
  windowWidth: number,
  windowHeight: number,
  savedLeft: number,
  savedRight: number,
  leftRail: boolean,
  rightCollapsed: boolean,
): ComputedLayout {
  const breakpoint = getBreakpoint(windowWidth);
  const leftWidth = clampLeftWidth(savedLeft, windowWidth);
  const rightWidth = clampRightWidth(savedRight, windowWidth);
  const forceSimplifiedRibbon = windowHeight < SIMPLIFIED_RIBBON_HEIGHT;

  if (breakpoint === 'narrow') {
    return {
      breakpoint,
      leftWidth: Math.max(MIN_LEFT_WIDTH, Math.min(savedLeft, windowWidth - 48)),
      rightWidth: Math.max(MIN_RIGHT_WIDTH, Math.min(savedRight, windowWidth - 48)),
      leftInGrid: false,
      rightInGrid: false,
      leftAsDrawer: !leftRail,
      rightAsDrawer: !rightCollapsed,
      forceSimplifiedRibbon,
    };
  }

  if (breakpoint === 'medium') {
    return {
      breakpoint,
      leftWidth,
      rightWidth: Math.max(MIN_RIGHT_WIDTH, Math.min(savedRight, windowWidth - 48)),
      leftInGrid: !leftRail,
      rightInGrid: false,
      leftAsDrawer: false,
      rightAsDrawer: !rightCollapsed,
      forceSimplifiedRibbon,
    };
  }

  // Wide >= 1440: right becomes drawer if room left is under 260 px (02 §2.6)
  const effectiveLeft = leftRail ? RAIL_WIDTH : leftWidth;
  const roomForRight = windowWidth - effectiveLeft - (CENTER_KEEP + SPLITTER_WIDTH * 2);
  const rightFitsInGrid = roomForRight >= MIN_RIGHT_WIDTH;

  return {
    breakpoint,
    leftWidth,
    rightWidth: rightFitsInGrid
      ? Math.min(rightWidth, roomForRight)
      : Math.max(MIN_RIGHT_WIDTH, Math.min(savedRight, windowWidth - 48)),
    leftInGrid: !leftRail,
    rightInGrid: !rightCollapsed && rightFitsInGrid,
    leftAsDrawer: false,
    rightAsDrawer: !rightCollapsed && !rightFitsInGrid,
    forceSimplifiedRibbon,
  };
}

export function presetToPanes(preset: LayoutPreset): PaneState {
  switch (preset) {
    case 'C':
      return { leftRail: true, rightCollapsed: true };
    case 'LCR':
      return { leftRail: false, rightCollapsed: false };
    case 'LC':
      return { leftRail: false, rightCollapsed: true };
    case 'CR':
      return { leftRail: true, rightCollapsed: false };
  }
}

export function panesToPreset(panes: PaneState): LayoutPreset {
  if (panes.leftRail && panes.rightCollapsed) return 'C';
  if (!panes.leftRail && !panes.rightCollapsed) return 'LCR';
  if (!panes.leftRail && panes.rightCollapsed) return 'LC';
  return 'CR';
}

export interface LayoutHotkeyMemory {
  lastPreset: LayoutPreset | null;
  lastAt: number;
  prevPanes: PaneState | null;
}

/**
 * WIN-10: Alt+1..4 sets C / LCR / LC / CR; pressing the same Alt+n again within 5 s restores previous layout.
 */
export function applyLayoutPreset(
  preset: LayoutPreset,
  current: PaneState,
  memory: LayoutHotkeyMemory,
  nowMs: number,
): { next: PaneState; memory: LayoutHotkeyMemory } {
  if (memory.lastPreset === preset && memory.prevPanes && nowMs - memory.lastAt <= 5000) {
    return {
      next: { ...memory.prevPanes },
      memory: { lastPreset: null, lastAt: 0, prevPanes: null },
    };
  }
  return {
    next: presetToPanes(preset),
    memory: {
      lastPreset: preset,
      lastAt: nowMs,
      prevPanes: { ...current },
    },
  };
}

export function cycleLayoutPreset(current: PaneState, backwards = false): PaneState {
  const cur = panesToPreset(current);
  const idx = LAYOUT_CYCLE.indexOf(cur);
  const delta = backwards ? -1 : 1;
  const nextIdx = (idx + delta + LAYOUT_CYCLE.length) % LAYOUT_CYCLE.length;
  return presetToPanes(LAYOUT_CYCLE[nextIdx]);
}

export function stepZoom(current: number, dir: 1 | -1): number {
  let best = 0;
  let bestDist = Infinity;
  ZOOM_STEPS.forEach((z, idx) => {
    const d = Math.abs(z - current);
    if (d < bestDist) {
      bestDist = d;
      best = idx;
    }
  });
  const next = Math.min(ZOOM_STEPS.length - 1, Math.max(0, best + dir));
  return ZOOM_STEPS[next];
}

/**
 * Convert an element's DOM `getBoundingClientRect()` (in zoomed viewport CSS pixels)
 * to Tauri window logical DIP coordinates for `LogicalPosition` / `LogicalSize`.
 * When native WebView2 zoom is `z`, `1` DOM CSS pixel equals `z` window logical DIPs.
 */
export function toEmbeddedWebviewBounds(
  rect: { left: number; top: number; width: number; height: number },
  zoom: number,
): { x: number; y: number; w: number; h: number } {
  const z = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
  return {
    x: Math.round(rect.left * z),
    y: Math.round(rect.top * z),
    w: Math.max(1, Math.round(rect.width * z)),
    h: Math.max(1, Math.round(rect.height * z)),
  };
}

/**
 * Clamp a `position: fixed` anchor in unzoomed viewport CSS pixels so an inner `.cz`
 * (`zoom: 1 / appZoom`) menu of logical size `menuW × menuH` stays inside the viewport
 * while anchoring its top-left corner directly at `(clientX, clientY)`.
 */
export function clampContextMenuPos(
  clientX: number,
  clientY: number,
  viewportW: number,
  viewportH: number,
  menuW: number,
  menuH: number,
  zoom: number,
  margin = 8,
): { x: number; y: number } {
  const z = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
  const effW = menuW / z;
  const effH = menuH / z;
  const maxX = Math.max(margin, viewportW - effW - margin);
  const maxY = Math.max(margin, viewportH - effH - margin);
  return {
    x: Math.round(Math.max(margin, Math.min(clientX, maxX))),
    y: Math.round(Math.max(margin, Math.min(clientY, maxY))),
  };
}
