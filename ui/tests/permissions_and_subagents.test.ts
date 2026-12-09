import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  GET_READ_ONLY,
  commandStartsWithHarnessAsk,
  formatInlineMarkers,
  isDestructiveChoice,
  matchTypedChoice,
  parseReadOnlyFallbackQuestion,
} from '../src/lib/permissions.ts';
import { buildResumeWorkPrompt, deriveSubagents } from '../src/lib/subagents.ts';

test('PRM-05 / 03 §5.4: GET_READ_ONLY is pinned 1-to-1 to shellperm::CLASSIC_READ_ONLY (34 names)', () => {
  const rustPath = path.resolve(import.meta.dirname, '..', '..', 'src-tauri', 'src', 'shellperm.rs');
  const rustSrc = fs.readFileSync(rustPath, 'utf8');
  const block = rustSrc.split('pub const CLASSIC_READ_ONLY: &[&str] = &[')[1].split('];')[0];
  const rustNames = [...block.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.equal(rustNames.length, 34);
  assert.deepEqual([...GET_READ_ONLY], rustNames);
});

test('PRM-12 / ASK-04..06: parseReadOnlyFallbackQuestion, destructive guard, typed choices, inline markers', () => {
  const md = [
    'Before continuing, please confirm:',
    '```harness-question',
    'Which environment should we deploy to?',
    '- Staging (recommended)',
    '- Delete production DB',
    '```',
  ].join('\n');

  const ask = parseReadOnlyFallbackQuestion(md, 's1');
  assert.ok(ask);
  assert.equal(ask.fallback, true);
  assert.equal(ask.recommend, 1);
  assert.equal(ask.choices.length, 2);
  assert.equal(isDestructiveChoice(ask.choices[0]), false);
  assert.equal(isDestructiveChoice(ask.choices[1]), true);

  // Bare harness-question without fences
  const bare = parseReadOnlyFallbackQuestion('harness-question\nPick one?\n- A\n- B', 's2');
  assert.ok(bare);
  assert.equal(bare.choices.length, 2);

  assert.equal(matchTypedChoice('2', 3, '1.'), 1);
  assert.equal(matchTypedChoice('b', 3, 'a)'), 1);
  assert.equal(matchTypedChoice('b', 3, '1.'), null);

  const bulleted = formatInlineMarkers('Options: (a) Alpha (b) Beta (c) Gamma');
  assert.ok(bulleted.includes('- Alpha\n- Beta\n- Gamma'));
});

test('ASK-09: commandStartsWithHarnessAsk ignores quoted text and matches command position', () => {
  assert.equal(commandStartsWithHarnessAsk('harness-ask "Proceed?" Yes No'), true);
  assert.equal(commandStartsWithHarnessAsk('git status; harness-ask.exe --inbox'), true);
  assert.equal(commandStartsWithHarnessAsk('echo "harness-ask is a tool"'), false);
  assert.equal(commandStartsWithHarnessAsk("Write-Output 'harness-ask test'"), false);
});

test('SUB-01 / SUB-04: deriveSubagents tracks failed once, redacts credentials, and builds Resume prompt', () => {
  const subs = deriveSubagents([
    {
      id: '1',
      type: 'subagent.started',
      timestamp: '2026-12-08T10:00:00Z',
      data: { agentId: 'a1', agentName: 'Tester', description: 'Run e2e' },
    },
    {
      id: '2',
      type: 'subagent.failed',
      timestamp: '2026-12-08T10:01:00Z',
      data: { agentId: 'a1', error: 'HTTP 503 with token=ghp_1234567890abcdef' },
    },
    {
      id: '3',
      type: 'subagent.completed',
      timestamp: '2026-12-08T10:01:01Z',
      data: { agentId: 'a1', cancelled: true },
    },
  ]);

  assert.equal(subs.length, 1);
  assert.equal(subs[0].status, 'failed');
  assert.equal(subs[0].retriedNetwork, true);
  assert.ok(!subs[0].error?.includes('ghp_1234567890abcdef'));
  assert.ok(subs[0].error?.includes('[redacted]'));

  const resume = buildResumeWorkPrompt(subs[0]);
  assert.ok(resume.includes('Tester'));
  assert.ok(resume.includes('Do not repeat pushes'));
});
