import assert from 'node:assert/strict';
import test from 'node:test';
import {
  CLOSED_TABS_LIMIT,
  cycleActiveTab,
  filterRestorableTabs,
  moveActiveTab,
  pushClosedTab,
  reorderTabs,
  selectTabByDigit,
  type WorkspaceTab,
} from '../src/lib/tabs.ts';

const sample: WorkspaceTab[] = [
  { id: 's1', kind: 'session', title: 'Alpha' },
  { id: 's2', kind: 'session', title: 'Beta' },
  { id: 't1', kind: 'terminal', title: 'pwsh' },
  { id: 'v1', kind: 'view', viewId: 'settings', title: 'Settings' },
  { id: 'd1', kind: 'draft', title: 'New session', edited: false },
  { id: 'd2', kind: 'draft', title: 'Draft prompt', edited: true },
];

test('TAB-06 / TAB-07: reorder, Ctrl+Tab cycle, Ctrl+1..9 selection, closed stack cap 10', () => {
  const reordered = reorderTabs(sample.slice(0, 3), 0, 2);
  assert.deepEqual(reordered.map((t) => t.id), ['s2', 't1', 's1']);

  const moved = moveActiveTab(sample.slice(0, 3), 's2', -1);
  assert.deepEqual(moved.map((t) => t.id), ['s2', 's1', 't1']);

  assert.equal(cycleActiveTab(sample.slice(0, 3), 't1', 1), 's1');
  assert.equal(cycleActiveTab(sample.slice(0, 3), 's1', -1), 't1');

  assert.equal(selectTabByDigit(sample, 1), 's1');
  assert.equal(selectTabByDigit(sample, 3), 't1');
  assert.equal(selectTabByDigit(sample, 9), 'd2'); // Ctrl+9 = last tab

  let stack: WorkspaceTab[] = [];
  for (let i = 0; i < 15; i++) {
    stack = pushClosedTab(stack, { id: `c${i}`, kind: 'session', title: `S${i}` });
  }
  assert.equal(stack.length, CLOSED_TABS_LIMIT);
  assert.equal(stack[0].id, 'c14');
});

test('WIN-13: resume at launch drops view tabs and unedited drafts and resets transient running flags', () => {
  const withRunning: WorkspaceTab[] = [
    { ...sample[0], running: true, waitingSubAgents: 2, questionPending: true, warmAcp: true },
    ...sample.slice(1),
  ];
  const restored = filterRestorableTabs(withRunning);
  assert.deepEqual(restored.map((t) => t.id), ['s1', 's2', 't1', 'd2']);
  assert.equal(restored[0].running, false);
  assert.equal(restored[0].waitingSubAgents, 0);
  assert.equal(restored[0].questionPending, false);
  assert.equal(restored[0].warmAcp, false);
});
