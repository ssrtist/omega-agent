import assert from 'node:assert/strict';
import test from 'node:test';
import {
  splitChoiceLabelAndDetail,
  splitQuestionAndDescription,
} from '../src/lib/permissions.ts';
import {
  applyVoiceFinal,
  applyVoicePartial,
  createDictationAnchor,
  renderDictationText,
  RightCtrlController,
} from '../src/lib/voice.ts';

test('QuestionCard formatting: explicit description, legacy single-line split, and choice detail split', () => {
  const res = splitQuestionAndDescription(
    '[2/5] How should Omega handle external locks?',
    'When an external agy.exe holds a lock, Omega disables sending.',
  );
  assert.equal(res.progress, '2/5');
  assert.equal(res.title, 'How should Omega handle external locks?');
  assert.equal(res.description, 'When an external agy.exe holds a lock, Omega disables sending.');

  const legacy = splitQuestionAndDescription(
    '[4/5] Streaming dictation engine: WebView2 fails in Windows Tauri and Online Speech is off on this PC. Which engine should power the mic button?',
  );
  assert.equal(legacy.progress, '4/5');
  assert.equal(legacy.title, 'Which engine should power the mic button?');
  assert.ok(legacy.description.includes('WebView2 fails in Windows Tauri'));

  const a = splitChoiceLabelAndDetail(
    'Hybrid offline chain \u2014 local faster-whisper streaming with Windows offline fallback',
  );
  assert.equal(a.title, 'Hybrid offline chain');
  assert.equal(a.detail, 'local faster-whisper streaming with Windows offline fallback');

  const b = splitChoiceLabelAndDetail(
    'Both GEMINI.md and global.json - protects both CLI and Omega tabs',
  );
  assert.equal(b.title, 'Both GEMINI.md and global.json');
  assert.equal(b.detail, 'protects both CLI and Omega tabs');

  const short = splitChoiceLabelAndDetail('Yes');
  assert.equal(short.title, 'Yes');
  assert.equal(short.detail, '');
});

test('Streaming dictation anchor merges partials and finals cleanly without duplication', () => {
  let a = createDictationAnchor('Hello world.', 6, 6);
  a = applyVoicePartial(a, 'beautiful');
  assert.equal(renderDictationText(a).text, 'Hello beautiful world.');

  a = applyVoicePartial(a, 'beautiful sunny');
  assert.equal(renderDictationText(a).text, 'Hello beautiful sunny world.');

  a = applyVoiceFinal(a, 'beautiful sunny');
  assert.equal(renderDictationText(a).text, 'Hello beautiful sunny world.');

  a = applyVoicePartial(a, 'morning');
  assert.equal(renderDictationText(a).text, 'Hello beautiful sunny morning world.');
});

test('RightCtrlController: hold activates PTT, release stops; double-tap toggles hands-free; combos ignored', async () => {
  const starts: string[] = [];
  let stops = 0;
  const ctrl = new RightCtrlController(
    {
      onStart: (m) => starts.push(m),
      onStop: () => {
        stops += 1;
      },
    },
    { holdMs: 40, doubleTapMs: 250 },
  );

  // Hold >= 40ms -> PTT
  ctrl.onKeyDown('ControlRight', false, 1000);
  assert.deepEqual(starts, []);
  await new Promise((r) => setTimeout(r, 70));
  assert.deepEqual(starts, ['ptt']);
  assert.equal(ctrl.mode, 'ptt');

  ctrl.onKeyUp('ControlRight', 1100);
  assert.equal(stops, 1);
  assert.equal(ctrl.mode, 'idle');

  // Double-tap -> hands-free, stays active on keyup, single tap stops
  ctrl.onKeyDown('ControlRight', false, 2000);
  ctrl.onKeyUp('ControlRight', 2020);
  ctrl.onKeyDown('ControlRight', false, 2120);
  assert.deepEqual(starts, ['ptt', 'hands-free']);
  assert.equal(ctrl.mode, 'hands-free');
  ctrl.onKeyUp('ControlRight', 2140);
  assert.equal(stops, 1);

  ctrl.onKeyDown('ControlRight', false, 3000);
  assert.equal(stops, 2);
  assert.equal(ctrl.mode, 'idle');
  ctrl.onKeyUp('ControlRight', 3020);

  // Ctrl+C combo must NOT trigger PTT or arm double-tap
  ctrl.onKeyDown('ControlRight', false, 4000);
  ctrl.onKeyDown('KeyC', false, 4010);
  await new Promise((r) => setTimeout(r, 70));
  assert.deepEqual(starts, ['ptt', 'hands-free']);
  ctrl.onKeyUp('ControlRight', 4080);
  ctrl.onKeyDown('ControlRight', false, 4120);
  assert.deepEqual(starts, ['ptt', 'hands-free']);
  ctrl.destroy();
});

test('RightCtrlController with AltRight (macOS Right Option): hold PTT, double-tap hands-free, ignores ControlRight & combos', async () => {
  const starts: string[] = [];
  let stops = 0;
  const ctrl = new RightCtrlController(
    {
      onStart: (m) => starts.push(m),
      onStop: () => {
        stops += 1;
      },
    },
    { holdMs: 40, doubleTapMs: 250, hotkeyCode: 'AltRight' },
  );

  // ControlRight must be ignored when configured for AltRight
  ctrl.onKeyDown('ControlRight', false, 500);
  await new Promise((r) => setTimeout(r, 60));
  assert.deepEqual(starts, []);
  ctrl.onKeyUp('ControlRight', 570);

  // Hold AltRight >= 40ms -> PTT
  ctrl.onKeyDown('AltRight', false, 1000);
  await new Promise((r) => setTimeout(r, 70));
  assert.deepEqual(starts, ['ptt']);
  assert.equal(ctrl.mode, 'ptt');
  ctrl.onKeyUp('AltRight', 1100);
  assert.equal(stops, 1);
  assert.equal(ctrl.mode, 'idle');

  // Double-tap AltRight -> hands-free, single tap stops
  ctrl.onKeyDown('AltRight', false, 2000);
  ctrl.onKeyUp('AltRight', 2020);
  ctrl.onKeyDown('AltRight', false, 2120);
  assert.deepEqual(starts, ['ptt', 'hands-free']);
  assert.equal(ctrl.mode, 'hands-free');
  ctrl.onKeyUp('AltRight', 2140);
  assert.equal(stops, 1);

  ctrl.onKeyDown('AltRight', false, 3000);
  assert.equal(stops, 2);
  assert.equal(ctrl.mode, 'idle');
  ctrl.onKeyUp('AltRight', 3020);

  // Option+ArrowRight combo cancels PTT
  ctrl.onKeyDown('AltRight', false, 4000);
  ctrl.onKeyDown('ArrowRight', false, 4010);
  await new Promise((r) => setTimeout(r, 70));
  assert.deepEqual(starts, ['ptt', 'hands-free']);
  ctrl.onKeyUp('AltRight', 4080);
  ctrl.destroy();
});
