import test from 'node:test';
import assert from 'node:assert/strict';
// @ts-expect-error jsdom has no bundled TypeScript declarations
import { JSDOM } from 'jsdom';
import {
  GUIDE_SECTIONS,
  classifyLink,
  extractTurnArtifacts,
  isProgramOrScriptPath,
} from '../src/lib/artifacts.ts';
import { renderMarkdown } from '../src/lib/md.ts';

test('LNK-01..05: classifyLink routes http(s), file:///, Windows paths, relative paths, item:, session:, and external schemes', () => {
  assert.deepEqual(classifyLink('https://example.com/docs'), {
    kind: 'url',
    target: 'https://example.com/docs',
  });
  assert.deepEqual(classifyLink('file:///C:/work/notes.md'), {
    kind: 'file',
    target: 'C:\\work\\notes.md',
  });
  assert.deepEqual(classifyLink('docs/spec.md', 'C:\\repo'), {
    kind: 'file',
    target: 'C:\\repo\\docs\\spec.md',
  });
  assert.deepEqual(classifyLink('item:tickets/T-42'), {
    kind: 'item',
    target: 'item:tickets/T-42',
    typeId: 'tickets',
    itemId: 'T-42',
  });
  assert.deepEqual(classifyLink('session:abc-123'), {
    kind: 'session',
    target: 'abc-123',
  });
  assert.deepEqual(classifyLink('mailto:someone@example.com'), {
    kind: 'external',
    target: 'mailto:someone@example.com',
  });
});

test('RPN-04 / LNK-03: extractTurnArtifacts extracts file paths, URLs, and item citations without trailing punctuation', () => {
  const arts = extractTurnArtifacts(
    [
      {
        id: '1',
        type: 'assistant.message',
        data: {
          content:
            'Updated C:\\work\\src\\main.rs. See https://example.org/guide, and [Bug 7](item:bugs/7).',
        },
      },
    ],
    'Turn 1',
  );
  assert.equal(arts.length, 3);
  assert.equal(arts[0].kind, 'item');
  assert.equal(arts[0].value, 'item:bugs/7');
  assert.equal(arts[1].kind, 'url');
  assert.equal(arts[1].value, 'https://example.org/guide');
  assert.equal(arts[2].kind, 'file');
  assert.equal(arts[2].value, 'C:\\work\\src\\main.rs');
});

test('FVW-01..02 / RPN-08: program/script detection and 5-part Help Guide with Glossary', () => {
  assert.equal(isProgramOrScriptPath('C:\\tools\\app.exe'), true);
  assert.equal(isProgramOrScriptPath('deploy.ps1'), true);
  assert.equal(isProgramOrScriptPath('notes.md'), false);
  assert.equal(GUIDE_SECTIONS.length, 5);
  assert.ok(GUIDE_SECTIONS[3].body.includes('Glossary:'));
});

test('LNK-06: renderMarkdown preserves file:/// links, auto-linkifies paths/filenames, and strips javascript: XSS', () => {
  const dom = new JSDOM('<!doctype html><html><body></body></html>');
  const prevWindow = (globalThis as unknown as { window?: unknown }).window;
  const prevDoc = (globalThis as unknown as { document?: unknown }).document;
  (globalThis as unknown as { window?: unknown }).window = dom.window;
  (globalThis as unknown as { document?: unknown }).document = dom.window.document;
  try {
    const md = [
      '* **New Video**: [We Are the World (Michael Jackson) - Metro Skyline Stanza Karaoke.mp4](file:///C:/working/projects/lyric-videos/output/We%20Are%20the%20World%20(Michael%20Jackson)%20-%20Metro%20Skyline%20Stanza%20Karaoke.mp4)',
      '* Plain video: We Are the World (Michael Jackson) - Metro Skyline Stanza Karaoke.mp4',
      '* Image: `metro_skyline_starry_night.png`',
      '* Audio: `We Are the World (Michael Jackson).mp3`',
      '* [bad](javascript:alert(1))',
    ].join('\n');
    const html = renderMarkdown(md);
    assert.ok(html.includes('href="file:///C:/working/projects/lyric-videos/output/We%20Are%20the%20World%20(Michael%20Jackson)%20-%20Metro%20Skyline%20Stanza%20Karaoke.mp4"'));
    assert.ok(html.includes('href="We%20Are%20the%20World%20(Michael%20Jackson)%20-%20Metro%20Skyline%20Stanza%20Karaoke.mp4"'));
    assert.ok(html.includes('href="metro_skyline_starry_night.png"'));
    assert.ok(html.includes('href="We%20Are%20the%20World%20(Michael%20Jackson).mp3"'));
    assert.ok(!html.includes('javascript:alert'));

    const arts = extractTurnArtifacts(
      [{ id: 'a1', type: 'assistant.message', data: { content: md } }],
      'Turn 1',
    );
    assert.ok(
      arts.some((a) =>
        a.kind === 'file' &&
        a.value.endsWith('We Are the World (Michael Jackson) - Metro Skyline Stanza Karaoke.mp4'),
      ),
    );
  } finally {
    (globalThis as unknown as { window?: unknown }).window = prevWindow;
    (globalThis as unknown as { document?: unknown }).document = prevDoc;
  }
});

test('RPN-04 ReDoS regression: FILE_LINK_RE handles valid parens, rejects empty file:///, and fails fast on truncated links', () => {
  const validMd =
    'See [Song (Remastered 2009).mp4](file:///C:/working/projects/lyric-videos/output/Song%20(Remastered%202009).mp4) and [empty](file:///).';
  const validArts = extractTurnArtifacts(
    [{ id: 'r1', type: 'assistant.message', data: { content: validMd } }],
    'Turn 1',
  );
  assert.ok(
    validArts.some(
      (a) => a.kind === 'file' && a.value.endsWith('Song (Remastered 2009).mp4'),
    ),
  );
  assert.ok(!validArts.some((a) => a.label === 'empty'));

  const malformedSamples = [
    '[Here Comes the Sun - Retro Sunshine Stanza Karaoke.mp4](file:///C:/working/projects/lyric-videos/output/Here%20Comes%20the%20S <truncated 975 bytes>...',
    `[huge](file:///C:/${'a'.repeat(500)} <truncated>`,
    '[store.svelte.ts](file:///C:/working/git-repos/agent-omega/ui/src/lib/store.svelte\n)',
  ];
  const t0 = performance.now();
  for (let i = 0; i < malformedSamples.length; i += 1) {
    extractTurnArtifacts(
      [{ id: `m${i}`, type: 'assistant.message', data: { content: malformedSamples[i] } }],
      'Turn 1',
    );
  }
  const elapsedMs = performance.now() - t0;
  assert.ok(elapsedMs < 100, `Expected < 100 ms, took ${elapsedMs.toFixed(1)} ms`);
});
