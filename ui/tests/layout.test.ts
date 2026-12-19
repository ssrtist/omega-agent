import assert from 'node:assert/strict';
import test from 'node:test';
import {
  applyLayoutPreset,
  CENTER_KEEP,
  clampContextMenuPos,
  clampLeftWidth,
  computeLayout,
  cycleLayoutPreset,
  DEFAULT_LEFT_WIDTH,
  DEFAULT_RIGHT_WIDTH,
  getBreakpoint,
  stepZoom,
  toEmbeddedWebviewBounds,
} from '../src/lib/layout.ts';
import { isFeatureVisible, isWorkTypeVisibleInMode } from '../src/lib/uimode.ts';

test('WIN-01: Simple hides Power features unless in use; Git repos always shows', () => {
  assert.equal(isFeatureVisible('simple', 'ribbon.automate'), false);
  assert.equal(isFeatureVisible('simple', 'ribbon.automate', true), true);
  assert.equal(isFeatureVisible('power', 'ribbon.automate'), true);

  assert.equal(isWorkTypeVisibleInMode('simple', { id: 'repos' }), true);
  assert.equal(isWorkTypeVisibleInMode('simple', { id: 'other', hasItems: false }), false);
  assert.equal(isWorkTypeVisibleInMode('simple', { id: 'other', hasItems: true }), true);
  assert.equal(
    isWorkTypeVisibleInMode('simple', { id: 'chat', kind: 'messages', visibleInSimple: true, hasWatched: false }),
    false,
  );
  assert.equal(
    isWorkTypeVisibleInMode('power', { id: 'chat', kind: 'messages', visibleInSimple: false, hasWatched: false }),
    true,
  );
});

test('WIN-05 / WIN-06: responsive breakpoints and CENTER_KEEP >= 480', () => {
  assert.equal(getBreakpoint(1600), 'wide');
  assert.equal(getBreakpoint(1440), 'wide');
  assert.equal(getBreakpoint(1439), 'medium');
  assert.equal(getBreakpoint(1100), 'medium');
  assert.equal(getBreakpoint(1099), 'narrow');

  const wide = computeLayout(1600, 960, DEFAULT_LEFT_WIDTH, DEFAULT_RIGHT_WIDTH, false, false);
  assert.equal(wide.leftInGrid, true);
  assert.equal(wide.rightInGrid, true);
  assert.equal(wide.forceSimplifiedRibbon, false);

  const med = computeLayout(1200, 800, 300, 480, false, false);
  assert.equal(med.leftInGrid, true);
  assert.equal(med.rightInGrid, false);
  assert.equal(med.rightAsDrawer, true);

  const narrow = computeLayout(1000, 580, 300, 480, false, false);
  assert.equal(narrow.leftInGrid, false);
  assert.equal(narrow.leftAsDrawer, true);
  assert.equal(narrow.rightAsDrawer, true);
  assert.equal(narrow.forceSimplifiedRibbon, true);

  const clamped = clampLeftWidth(900, 1000);
  assert.ok(1000 - clamped >= CENTER_KEEP);
});

test('WIN-10: Alt+1..4 sets layout and same key within 5 s restores previous; Alt+` cycles', () => {
  const start = { leftRail: false, rightCollapsed: true }; // LC
  let mem = { lastPreset: null as null | 'C' | 'LCR' | 'LC' | 'CR', lastAt: 0, prevPanes: null as typeof start | null };

  const first = applyLayoutPreset('C', start, mem, 1000);
  assert.deepEqual(first.next, { leftRail: true, rightCollapsed: true });

  // Repeat within 5 s restores previous LC
  const second = applyLayoutPreset('C', first.next, first.memory, 3500);
  assert.deepEqual(second.next, start);

  // Cycle C -> LCR -> LC -> CR -> C
  assert.deepEqual(cycleLayoutPreset({ leftRail: true, rightCollapsed: true }), {
    leftRail: false,
    rightCollapsed: false,
  });
  assert.deepEqual(cycleLayoutPreset({ leftRail: true, rightCollapsed: true }, true), {
    leftRail: true,
    rightCollapsed: false,
  });
});

test('THM-04: zoom steps stay within 80%..175%', () => {
  assert.equal(stepZoom(1.0, 1), 1.1);
  assert.equal(stepZoom(1.0, -1), 0.9);
  assert.equal(stepZoom(0.8, -1), 0.8);
  assert.equal(stepZoom(1.75, 1), 1.75);
});

test('Zoom-aware coordinate conversion for embedded WebView2 bounds and context menu anchor', () => {
  // At zoom=0.9, a logical 1600x960 window has DOM viewport ~1777.8x1066.7 CSS px.
  // A right pane at logical (1150, 180, 450, 750) reports getBoundingClientRect / 0.9.
  const b09 = toEmbeddedWebviewBounds(
    { left: 1150 / 0.9, top: 180 / 0.9, width: 450 / 0.9, height: 750 / 0.9 },
    0.9,
  );
  assert.deepEqual(b09, { x: 1150, y: 180, w: 450, h: 750 });

  const b125 = toEmbeddedWebviewBounds({ left: 800, top: 120, width: 320, height: 600 }, 1.25);
  assert.deepEqual(b125, { x: 1000, y: 150, w: 400, h: 750 });

  const b100 = toEmbeddedWebviewBounds({ left: 900, top: 150, width: 400, height: 700 }, 1.0);
  assert.deepEqual(b100, { x: 900, y: 150, w: 400, h: 700 });

  // Context menu anchor stays directly at cursor when away from viewport edges
  const mid = clampContextMenuPos(900, 600, 1778, 1067, 220, 112, 0.9);
  assert.deepEqual(mid, { x: 900, y: 600 });

  // Near right/bottom edge at zoom=0.9, effective menu footprint is 220/0.9 ≈ 244.4 x 112/0.9 ≈ 124.4
  const edge = clampContextMenuPos(1760, 1050, 1778, 1067, 220, 112, 0.9);
  assert.equal(edge.x, Math.round(1778 - 220 / 0.9 - 8));
  assert.equal(edge.y, Math.round(1067 - 112 / 0.9 - 8));
});
