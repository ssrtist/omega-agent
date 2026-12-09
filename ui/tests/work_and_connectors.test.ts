import assert from 'node:assert/strict';
import test from 'node:test';
import {
  BACKOFF_LADDER_SEC,
  errorHeaderTag,
  nextBackoffSeconds,
  shouldScheduleTimer,
} from '../src/lib/work.ts';

test('CT-07: retryable failure follows 1 -> 2 -> 5 -> 15 min backoff ladder and respects Retry-After', () => {
  assert.deepEqual([...BACKOFF_LADDER_SEC], [60, 120, 300, 900]);
  assert.equal(nextBackoffSeconds(1, true), 60);
  assert.equal(nextBackoffSeconds(2, true), 120);
  assert.equal(nextBackoffSeconds(3, true), 300);
  assert.equal(nextBackoffSeconds(4, true), 900);
  assert.equal(nextBackoffSeconds(9, true), 900);
  assert.equal(nextBackoffSeconds(1, true, 420), 420);
});

test('CT-08: non-retryable failure returns null (no automatic retries)', () => {
  assert.equal(nextBackoffSeconds(1, false), null);
  assert.equal(nextBackoffSeconds(2, false, 60), null);
});

test('CT-10 / CL-08: refreshMinutes=0 and placement=myItems never schedule automatic timers', () => {
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 0,
      placement: 'section',
      windowMinimized: false,
      canNotify: true,
      sectionOpen: true,
      refreshWhileClosed: true,
    }),
    false,
  );
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 15,
      placement: 'myItems',
      windowMinimized: false,
      canNotify: false,
      sectionOpen: true,
      refreshWhileClosed: true,
    }),
    false,
  );
});

test('CT-11: timers pause while minimized unless canNotify is true, and respect sectionOpen/refreshWhileClosed', () => {
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 15,
      placement: 'section',
      windowMinimized: true,
      canNotify: false,
      sectionOpen: true,
      refreshWhileClosed: true,
    }),
    false,
  );
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 15,
      placement: 'section',
      windowMinimized: true,
      canNotify: true,
      sectionOpen: false,
      refreshWhileClosed: false,
    }),
    true,
  );
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 15,
      placement: 'section',
      windowMinimized: false,
      canNotify: false,
      sectionOpen: false,
      refreshWhileClosed: false,
    }),
    false,
  );
  assert.equal(
    shouldScheduleTimer({
      refreshMinutes: 15,
      placement: 'section',
      windowMinimized: false,
      canNotify: false,
      sectionOpen: true,
      refreshWhileClosed: false,
    }),
    true,
  );
});

test('CT-09 / 04 §6.4: connector error header tags map accurately', () => {
  assert.equal(errorHeaderTag('secret_missing'), '⊘ Needs a secret');
  assert.equal(errorHeaderTag('auth'), '⊘ Sign-in needed');
  assert.equal(errorHeaderTag('unavailable'), '⊘ Unavailable');
  assert.equal(errorHeaderTag('timeout'), '⊘ Unavailable');
  assert.equal(errorHeaderTag('rate_limited'), '⊘ Unavailable');
  assert.equal(errorHeaderTag('bad_config'), '⊘ Error');
});
