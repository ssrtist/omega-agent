import test from 'node:test';
import assert from 'node:assert/strict';
import {
  STEER_PREFIX,
  formatPromptWithChips,
  stripAttachedHeaderForDisplay,
  foldEvents,
  exportConversationMarkdown,
  formatAge,
  normalizeModelAndEffort,
  type ConvEvent,
  type ContextChip,
  type ModelOption,
} from '../src/lib/model.ts';
import { classifyError } from '../src/lib/errors.ts';

test('CMP-03 / CNV-03: formatPromptWithChips prefixes attached chips and stripAttachedHeaderForDisplay removes them', () => {
  const chips: ContextChip[] = [
    { id: '1', kind: 'file', label: 'notes.md', value: 'C:\\work\\notes.md' },
    { id: '2', kind: 'text', label: 'Pasted snippet', value: 'hello world' },
  ];
  const wire = formatPromptWithChips('Please review this', chips);
  assert.ok(wire.startsWith('Context items attached by the user:\n'));
  assert.ok(wire.includes('#1 [file] C:\\work\\notes.md'));
  assert.ok(wire.includes('#2 [text] hello world'));
  assert.ok(wire.endsWith('Please review this'));

  const stripped = stripAttachedHeaderForDisplay(wire);
  assert.equal(stripped, 'Please review this');
  assert.equal(stripAttachedHeaderForDisplay('Plain user prompt'), 'Plain user prompt');
});

test('CNV-05 / CNV-06 / TRN-06: foldEvents groups tools into working steps and detects steer messages', () => {
  const events: ConvEvent[] = [
    {
      id: 'e1',
      type: 'user.message',
      timestamp: '2026-12-08T12:00:00Z',
      data: { content: 'Inspect Cargo.toml' },
    },
    {
      id: 'e2',
      type: 'tool.execution_start',
      timestamp: '2026-12-08T12:00:02Z',
      data: { toolCallId: 'tc-1', toolName: 'read_file', arguments: '{"path":"Cargo.toml"}' },
    },
    {
      id: 'e3',
      type: 'tool.execution_complete',
      timestamp: '2026-12-08T12:00:03Z',
      data: { toolCallId: 'tc-1', toolName: 'read_file', output: '[package]\nname = "harness"', ok: true },
    },
    {
      id: 'e4',
      type: 'assistant.message',
      timestamp: '2026-12-08T12:00:04Z',
      data: { content: 'The crate is named **harness**.', model: 'gemini-4-hydrogen-low' },
    },
    {
      id: 'e5',
      type: 'user.message',
      timestamp: '2026-12-08T12:00:05Z',
      data: { content: `${STEER_PREFIX}: Check dependencies too.` },
    },
  ];

  const items = foldEvents(events, '', false);
  assert.equal(items.length, 4);
  assert.equal(items[0].kind, 'user');
  if (items[0].kind === 'user') {
    assert.equal(items[0].isSteer, false);
    assert.equal(items[0].content, 'Inspect Cargo.toml');
  }
  assert.equal(items[1].kind, 'steps');
  if (items[1].kind === 'steps') {
    assert.equal(items[1].tools.length, 1);
    assert.equal(items[1].tools[0].pending, false);
    assert.equal(items[1].errorCount, 0);
  }
  assert.equal(items[2].kind, 'assistant');
  if (items[2].kind === 'assistant') {
    assert.equal(items[2].model, 'gemini-4-hydrogen-low');
    assert.ok(items[2].content.includes('harness'));
  }
  assert.equal(items[3].kind, 'user');
  if (items[3].kind === 'user') {
    assert.equal(items[3].isSteer, true);
    assert.ok(items[3].content.includes('Check dependencies too.'));
  }
});

test('CNV-02 / CNV-14: foldEvents appends live streaming delta and exportConversationMarkdown formats transcript', () => {
  const items = foldEvents(
    [{ id: 'u1', type: 'user.message', data: { content: 'Say hi' } }],
    'Hello from Antigravity',
    true,
  );
  assert.equal(items.length, 2);
  assert.equal(items[1].kind, 'assistant');
  if (items[1].kind === 'assistant') {
    assert.equal(items[1].streaming, true);
    assert.equal(items[1].content, 'Hello from Antigravity');
  }

  const md = exportConversationMarkdown('Demo session', items);
  assert.ok(md.includes('# Demo session'));
  assert.ok(md.includes('## You'));
  assert.ok(md.includes('Say hi'));
  assert.ok(md.includes('## Antigravity'));
  assert.ok(md.includes('Hello from Antigravity'));
});

test('ERR-01 / ERR-02 / ENG-22: classifyError categorizes auth, quota, transient network, missing binary, and permission', () => {
  const auth = classifyError('401 Unauthorized: token expired');
  assert.equal(auth.code, 'auth');
  assert.equal(auth.transient, false);
  assert.equal(auth.actionLabel, 'Sign in…');

  const quota = classifyError('quota limit reached on model');
  assert.equal(quota.code, 'quota');
  assert.equal(quota.transient, false);

  const rate = classifyError('HTTP 429 Too Many Requests');
  assert.equal(rate.code, 'transient_network');
  assert.equal(rate.transient, true);

  const net = classifyError('ECONNRESET while talking to backend');
  assert.equal(net.code, 'transient_network');
  assert.equal(net.transient, true);

  const missing = classifyError('agy.exe not found in PATH');
  assert.equal(missing.code, 'not_installed');
  assert.equal(missing.transient, false);

  const perm = classifyError('permission denied on C:\\Windows');
  assert.equal(perm.code, 'permission');
  assert.equal(perm.transient, false);
});

test('formatAge produces concise relative timestamps', () => {
  const now = 1_750_000_000_000;
  assert.equal(formatAge(now - 10_000, now), 'now');
  assert.equal(formatAge(now - 35_000, now), '35s');
  assert.equal(formatAge(now - 5 * 60_000, now), '5m');
  assert.equal(formatAge(now - 3 * 3600_000, now), '3h');
  assert.equal(formatAge(now - 2 * 86400_000, now), '2d');
});

test('ENG-15: normalizeModelAndEffort maps legacy suffixed IDs and non-effort models cleanly', () => {
  const models: ModelOption[] = [
    { id: 'auto', label: 'Auto (default)', group: 'top', price: '', efforts: [], defaultEffort: '' },
    { id: 'gemini-4-neon', label: 'Gemini 4 Neon', group: 'top', price: 'hi', efforts: ['low', 'medium', 'high'], defaultEffort: 'high' },
    { id: 'gemini-pro-orchestrator-neon', label: 'Orchestrator (Neon)', group: 'more', price: 'mid', efforts: [], defaultEffort: '' },
  ];
  assert.deepEqual(normalizeModelAndEffort('gemini-4-neon-low', '', models), {
    model: 'gemini-4-neon',
    effort: 'low',
  });
  assert.deepEqual(normalizeModelAndEffort('gemini-4-neon', 'medium', models), {
    model: 'gemini-4-neon',
    effort: 'medium',
  });
  assert.deepEqual(normalizeModelAndEffort('gemini-pro-orchestrator-neon', 'high', models), {
    model: 'gemini-pro-orchestrator-neon',
    effort: '',
  });
});
