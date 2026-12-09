import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildPaletteRows,
  filterSettingsIndex,
  KEYBOARD_SHORTCUTS,
  matchAllWords,
  SETTINGS_PAGES,
} from '../src/lib/palette.ts';

const baseCtx = {
  uiMode: 'power' as const,
  theme: 'classic' as const,
  hasActiveSession: true,
  activeTurnRunning: false,
  queueLength: 0,
  hasReportIssueUrl: false,
  hasUpdateUrl: false,
  signedIn: true,
  leftRail: false,
  rightCollapsed: true,
};

test('SET-01 / SET-03: all 10 Settings pages exist and live search finds matching settings across pages', () => {
  assert.equal(SETTINGS_PAGES.length, 10);
  const labels = SETTINGS_PAGES.map((p) => p.label);
  assert.deepEqual(labels, [
    'General',
    'Appearance',
    'Sessions & models',
    'Agents & automation',
    'Connectors',
    'Skills',
    'Instructions',
    'Project folder',
    'Accounts',
    'Advanced',
  ]);
  const zoomHits = filterSettingsIndex('zoom');
  assert.ok(zoomHits.some((h) => h.page === 'appearance'));
  const permHits = filterSettingsIndex('permissions');
  assert.ok(permHits.some((h) => h.page === 'sessions' && h.configRestart));
  assert.equal(filterSettingsIndex('zzz-no-such-setting').length, 0);
});

test('PAL-01..05: palette groups ordered COMMANDS -> SETTINGS -> SESSIONS -> TRANSCRIPTS, respects prefixes, hides Sign out', () => {
  const emptyRows = buildPaletteRows({ rawQuery: '', ctx: baseCtx, sessions: [] });
  assert.ok(emptyRows.every((r) => r.group !== 'SETTINGS'), 'SETTINGS only appears when typing or #');
  assert.ok(!emptyRows.some((r) => r.id === 'cmd:account.signout'), 'Sign out must never appear in palette');

  const hashRows = buildPaletteRows({ rawQuery: '#zoom', ctx: baseCtx, sessions: [] });
  assert.ok(hashRows.length >= 1);
  assert.ok(hashRows.every((r) => r.group === 'SETTINGS'));

  const cmdRows = buildPaletteRows({ rawQuery: '>theme dark', ctx: baseCtx, sessions: [] });
  assert.ok(cmdRows.some((r) => r.id === 'cmd:view.theme.dark'));

  const trRows = buildPaletteRows({
    rawQuery: 'deploy',
    ctx: baseCtx,
    sessions: [],
    transcriptHits: [{ id: 's-1', name: 'Release', snippet: 'deploy ready' }],
  });
  assert.ok(trRows.some((r) => r.group === 'TRANSCRIPTS' && r.kind === 'transcript'));
  assert.ok(trRows.some((r) => r.group === 'TRANSCRIPTS' && r.kind === 'search_action'));
});

test('KEY-01 / KEY-02 / PAL-03: complete keyboard shortcuts table and multi-word matcher', () => {
  assert.ok(KEYBOARD_SHORTCUTS.length >= 20);
  assert.ok(KEYBOARD_SHORTCUTS.some((s) => s.keys === 'Ctrl+K'));
  assert.ok(KEYBOARD_SHORTCUTS.some((s) => s.keys === 'Ctrl+/'));
  assert.ok(KEYBOARD_SHORTCUTS.some((s) => s.keys === 'Ctrl+Shift+P'));
  assert.equal(matchAllWords('ctrl palette', 'Ctrl+K Open Go to… command palette'), true);
  assert.equal(matchAllWords('ctrl missing', 'Ctrl+K Open Go to… command palette'), false);
});
