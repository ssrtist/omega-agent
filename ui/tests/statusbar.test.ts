import assert from 'node:assert/strict';
import test from 'node:test';
import { buildAttentionSummary } from '../src/lib/statusbar.ts';

test('SB-01 / SB-03: zero counts never show, questions & permissions bold, tooltip shows maxConcurrent', () => {
  const idle = buildAttentionSummary({
    running: 0,
    questions: 0,
    permissions: 0,
    failed: 0,
    stalled: 0,
    finished: 0,
    maxConcurrent: 4,
  });
  assert.equal(idle.showRunningDot, false);
  assert.deepEqual(idle.segments, [{ text: 'Nothing running' }]);
  assert.equal(idle.tooltip, 'Turns running: 0 of at most 4 at once');

  const active = buildAttentionSummary({
    running: 2,
    questions: 1,
    permissions: 1,
    failed: 1,
    stalled: 0,
    finished: 3,
    maxConcurrent: 4,
  });
  assert.equal(active.showRunningDot, true);
  assert.deepEqual(active.segments, [
    { text: '2 running' },
    { text: '1 question', bold: true },
    { text: '1 permission', bold: true },
    { text: '1 failed' },
  ]);
});
