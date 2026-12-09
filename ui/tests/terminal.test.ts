import test from 'node:test';
import assert from 'node:assert/strict';
import { filterRestorableTabs } from '../src/lib/tabs.ts';
import {
  CAMPBELL_THEME,
  HC_TERMINAL_THEME,
  POWERSHELL5_THEME,
  buildTerminalChatPrompt,
  parseOsc52Clipboard,
  parseTerminalChatReply,
  pickTerminalTheme,
  wrapMultilinePowerShell,
} from '../src/lib/terminal.ts';

test('TRM-03 / TRM-05: terminal palettes follow shell default and OSC 52 refuses reads', () => {
  assert.equal(pickTerminalTheme('pwsh', 'light').background, CAMPBELL_THEME.background);
  assert.equal(pickTerminalTheme('powershell', 'dark').background, POWERSHELL5_THEME.background);
  assert.equal(pickTerminalTheme('pwsh', 'hc').background, HC_TERMINAL_THEME.background);

  const b64 = Buffer.from('hello clipboard', 'utf8').toString('base64');
  assert.equal(parseOsc52Clipboard(`c;${b64}`), 'hello clipboard');
  assert.equal(parseOsc52Clipboard('c;?'), null);
});

test('TCH-03 / TCH-06: wrapMultilinePowerShell, reply extraction, and prompt builder', () => {
  assert.equal(wrapMultilinePowerShell('Get-Date'), 'Get-Date');
  assert.equal(
    wrapMultilinePowerShell('$x = 1\nWrite-Host $x\n'),
    '. {\r$x = 1\rWrite-Host $x\r}',
  );

  const parsed = parseTerminalChatReply(
    'Try this:\n```powershell\nGet-ChildItem\n```\nLook at:\n```hl\nERROR: missing file\n```',
  );
  assert.equal(parsed.codeBlocks.length, 1);
  assert.equal(parsed.codeBlocks[0].code, 'Get-ChildItem');
  assert.deepEqual(parsed.highlightLines, ['ERROR: missing file']);

  const prompt = buildTerminalChatPrompt('Why did it fail?', {
    cwd: 'C:\\work',
    shell: 'pwsh',
    lastCommand: { cmd: 'cargo test', exitCode: 101 },
    tailText: 'error[E0425]',
  });
  assert.ok(prompt.includes('exit 101'));
  assert.ok(prompt.includes('error[E0425]'));
});

test('TRM-08: filterRestorableTabs keeps up to 20 shell tabs and drops agy/resume tabs', () => {
  const tabs = [
    { id: 't1', kind: 'terminal' as const, title: 'pwsh: a', terminalKind: 'shell' as const, ptyId: 'p1' },
    { id: 't2', kind: 'terminal' as const, title: 'agy: a', terminalKind: 'agy' as const, ptyId: 'p2' },
    { id: 't3', kind: 'terminal' as const, title: 'agy: s', terminalKind: 'resume' as const, ptyId: 'p3' },
  ];
  const kept = filterRestorableTabs(tabs);
  assert.equal(kept.length, 1);
  assert.equal(kept[0].id, 't1');
  assert.equal(kept[0].ptyId, undefined);
});
