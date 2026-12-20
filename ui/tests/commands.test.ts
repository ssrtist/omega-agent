import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import {
  APP_COMMANDS,
  formatCommandTooltip,
  getCommand,
  isMacPlatform,
  type CommandContext,
} from '../src/lib/commands.ts';

const baseCtx: CommandContext = {
  uiMode: 'simple',
  theme: 'light',
  hasActiveSession: false,
  activeTurnRunning: false,
  queueLength: 0,
  hasReportIssueUrl: false,
  hasUpdateUrl: false,
  signedIn: false,
  leftRail: false,
  rightCollapsed: true,
};

test('RIB-01: all command IDs are unique and every icon resolves in @fluentui/svg-icons', () => {
  const iconsDir = path.resolve(import.meta.dirname, '../node_modules/@fluentui/svg-icons/icons');
  const seen = new Set<string>();
  for (const cmd of APP_COMMANDS) {
    assert.ok(!seen.has(cmd.id), `Duplicate command id: ${cmd.id}`);
    seen.add(cmd.id);
    const regular = path.join(iconsDir, `${cmd.icon}_20_regular.svg`);
    const filled = path.join(iconsDir, `${cmd.icon.replace(/_filled$/, '')}_20_filled.svg`);
    assert.ok(
      fs.existsSync(regular) || fs.existsSync(filled),
      `Icon "${cmd.icon}" referenced by command "${cmd.id}" does not exist`,
    );
  }
});

test('RIB-01 / WIN-01: tooltips include keys, signout is excluded from palette, Simple hides Power commands', () => {
  const newCmd = getCommand('session.new');
  assert.ok(newCmd);
  assert.equal(
    formatCommandTooltip(newCmd),
    isMacPlatform() ? 'New session (⌘N)' : 'New session (Ctrl+N)',
  );

  const signout = getCommand('account.signout');
  assert.ok(signout);
  assert.equal(signout.palette, false);

  const manageAcc = getCommand('account.manage');
  assert.ok(manageAcc);
  assert.equal(manageAcc.palette, true);

  const automate = getCommand('automate.dialog');
  assert.ok(automate?.visible);
  assert.equal(automate.visible(baseCtx), false);
  assert.equal(automate.visible({ ...baseCtx, uiMode: 'power' }), true);
});
