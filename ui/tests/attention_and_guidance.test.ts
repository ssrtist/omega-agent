import test from 'node:test';
import assert from 'node:assert/strict';
import {
  buildAttentionRows,
  filterAttentionRows,
  nextJumpableIndex,
} from '../src/lib/attention.ts';
import {
  GLOSSARY_TERMS,
  HANDOFF_PROMPT,
  WHATS_NEW_ITEMS,
  buildStartHereSteps,
  formatCacheChip,
  selectStartupHints,
} from '../src/lib/guidance.ts';

test('ATT-01..03: buildAttentionRows prioritizes Needs you, avoids duplicating running sessions, and skips New work items in Ctrl+J', () => {
  const rows = buildAttentionRows({
    tabs: [
      { id: 's1', kind: 'session', title: 'Alpha', running: true },
      { id: 's2', kind: 'session', title: 'Beta', running: true },
      { id: 's3', kind: 'session', title: 'Gamma', running: false, failed: true },
    ],
    asks: [
      {
        rid: 'r1',
        sid: 's1',
        question: 'Deploy now?',
        choices: ['Yes', 'No'],
        from: '',
        pid: 1,
        created: 1000,
        timeout: 60,
      },
    ],
    permissions: [],
    relays: [],
    stalledIds: new Set(),
    failedRetryable: new Set(['s3']),
    newWorkTypes: [
      { typeId: 'mail', label: 'Inbox', count: 3, latestTitle: 'Hi', latestAt: 2000 },
    ],
    nowMs: 5000,
  });

  // s1 is in Needs you (Question) so it must NOT be repeated under Running
  assert.equal(rows.filter((r) => r.targetId === 's1').length, 1);
  assert.equal(rows[0].chip, '? Question');
  assert.equal(rows[0].actionLabel, 'Answer');
  assert.equal(rows[1].chip, '✕ Failed');
  assert.equal(rows[1].actionLabel, 'Retry');
  assert.equal(rows[2].chip, '◐ Turn');
  assert.equal(rows[3].chip, '● New');
  assert.equal(rows[3].jumpable, false);

  assert.equal(filterAttentionRows(rows, 'needs_you').length, 2);
  assert.equal(filterAttentionRows(rows, 'running').length, 1);
  assert.equal(filterAttentionRows(rows, 'work').length, 1);

  // Ctrl+J wraps over indices 0, 1, 2 and skips index 3 (New work item)
  assert.equal(nextJumpableIndex(rows, -1, false), 0);
  assert.equal(nextJumpableIndex(rows, 2, false), 0);
  assert.equal(nextJumpableIndex(rows, 0, true), 2);
});

test('CTX-03 / CTX-04: HANDOFF_PROMPT and formatCacheChip states (active, warm countdown, cold)', () => {
  assert.ok(HANDOFF_PROMPT.includes('hand-off summary'));
  assert.equal(formatCacheChip(undefined, true, false)?.label, '● active');
  assert.equal(formatCacheChip(undefined, false, true)?.label, '● active');

  const now = 1_000_000;
  const warm = formatCacheChip(
    {
      id: 's1',
      tokens: 120_000,
      limit: 1_000_000,
      pct: 12,
      level: 'green',
      model: 'gemini-4-neon',
      tier: 'long_context',
      measured: true,
      cacheReadTokens: 80_000,
      cacheExpiresAt: now + 192_000,
      cacheTtlSec: 300,
      coldRewrites: 0,
      totalRequests: 2,
      largestTools: [],
    },
    false,
    false,
    now,
  );
  assert.equal(warm?.state, 'warm');
  assert.equal(warm?.label, '🔥 Warm 3:12');

  const cold = formatCacheChip(
    {
      id: 's1',
      tokens: 120_000,
      limit: 1_000_000,
      pct: 12,
      level: 'green',
      model: 'gemini-4-neon',
      tier: 'long_context',
      measured: true,
      cacheReadTokens: 0,
      cacheExpiresAt: now - 5_000,
      cacheTtlSec: 300,
      coldRewrites: 1,
      totalRequests: 2,
      largestTools: [],
    },
    false,
    false,
    now,
  );
  assert.equal(cold?.state, 'cold');
  assert.equal(cold?.label, '❄ Cold');
});

test('HNT-01 / STH-01 / WNW-01 / TRMS-01: startup hints prioritize unseen, Start here has 6 steps, What\'s new has 5 bullets', () => {
  const hints = selectStartupHints(['acp-warm', 'bang-shell'], 3);
  assert.equal(hints.length, 3);
  assert.equal(hints[0].id, 'ctrl-j');

  const steps = buildStartHereSteps({
    signedIn: true,
    policyChosen: true,
    projectOpened: false,
    sessionStarted: false,
    skillOrConnectorTried: false,
    automationCreated: false,
  });
  assert.equal(steps.length, 6);
  assert.equal(steps.filter((s) => s.done).length, 2);
  assert.equal(steps[1].keepActionWhenDone, true);

  assert.equal(WHATS_NEW_ITEMS.length, 5);
  assert.ok(GLOSSARY_TERMS.scoped.length > 10);
});
