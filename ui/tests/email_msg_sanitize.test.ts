import assert from 'node:assert/strict';
import test from 'node:test';
// @ts-expect-error jsdom has no bundled TypeScript declarations
import { JSDOM } from 'jsdom';

// Provide a real DOM for DOMPurify in Node unit tests (matches WebView2 runtime path)
if (typeof globalThis.window === 'undefined') {
  const dom = new JSDOM('<!doctype html><html><body></body></html>');
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true });
  Object.defineProperty(globalThis, 'document', { value: dom.window.document, configurable: true });
}

import {
  buildNewMessagesChipPrompt,
  computeConversationUnread,
  DEFAULT_MAX_WATCHED,
  filterAndCountEmails,
  formatCachedLabel,
  groupEmailsByDay,
  nextConversationErrorCount,
  type EmailRow,
} from '../src/lib/email_msg.ts';
import {
  formatEmailAsPlainText,
  MAX_INLINE_IMAGE_BYTES,
  sanitizeConnectorHtml,
} from '../src/lib/sanitize.ts';

test('EM-04 / EM-05 / EM-06: HTML sanitiser strips XSS, CSS @import, blocks remote images, and enforces 1.5 MB cid cap', () => {
  const dirty =
    '<style>@import url(https://evil.test/a.css); .x { position: fixed; background: url(//evil.test/track.png); }</style>' +
    '<script>alert(1)</script><scr<script>ipt>alert(2)</script><iframe src="https://evil.test"></iframe><form><input /></form>' +
    '<img/onerror="alert(3)" src="x">' +
    '<div onclick="steal()"><a href="javascript:alert(1)" target="_blank">Bad</a>' +
    '<a href=javascript:alert(4)>BadUnquoted</a>' +
    '<a href="https://safe.example/doc" target="_blank">Good</a>' +
    '<img src="https://track.example/pixel.png" />' +
    '<img src="cid:small-1" /><img src="cid:huge-2" /><img src="cid:evil-mime" /></div>';

  const resBlocked = sanitizeConnectorHtml(dirty, {
    allowRemoteImages: false,
    inlineImages: [
      { cid: 'small-1', contentType: 'image/png', dataBase64: 'AAAA', size: 100 },
      { cid: 'huge-2', contentType: 'image/png', dataBase64: 'BBBB', size: MAX_INLINE_IMAGE_BYTES + 10 },
      { cid: 'evil-mime', contentType: 'image/png" onerror="alert(9)', dataBase64: 'CCCC', size: 10 },
    ],
  });

  assert.equal(resBlocked.hasBlockedImages, true);
  assert.equal(resBlocked.oversizedInlineCount, 2);
  assert.ok(!resBlocked.html.includes('<script'));
  assert.ok(!resBlocked.html.includes('<iframe'));
  assert.ok(!resBlocked.html.includes('<form'));
  assert.ok(!resBlocked.html.includes('onclick'));
  assert.ok(!resBlocked.html.includes('onerror'));
  assert.ok(!resBlocked.html.includes('target='));
  assert.ok(!resBlocked.html.includes('javascript:'));
  assert.ok(!resBlocked.html.includes('@import'));
  assert.ok(!resBlocked.html.includes('//evil.test'));
  assert.ok(resBlocked.html.includes('position: absolute'));
  assert.ok(resBlocked.html.includes('data:image/png;base64,AAAA'));
  assert.ok(resBlocked.html.includes('Image not shown (too large)'));
  assert.ok(resBlocked.html.includes('[Remote image blocked]'));
  assert.ok(resBlocked.html.includes('href="https://safe.example/doc"'));

  // After clicking Load images (EM-05)
  const resAllowed = sanitizeConnectorHtml(dirty, { allowRemoteImages: true });
  assert.equal(resAllowed.hasBlockedImages, false);
  assert.ok(resAllowed.html.includes('https://track.example/pixel.png'));
  assert.ok(resAllowed.html.includes('referrerpolicy="no-referrer"'));
});

test('EM-01 / EM-02 / EM-03 / EM-09: day groups, unread count, include chips, noise rules & Not noise override', () => {
  const rows: EmailRow[] = [
    { id: 'm-1', subject: 'Q1 plan', received: '2026-12-08T14:00:00Z', unread: true },
    { id: 'm-2', subject: 'Automatic reply: OOO', received: '2026-12-08T12:00:00Z', unread: true },
    { id: 'm-3', subject: 'FYIs', received: '2026-12-08T11:00:00Z', unread: true, ccOnly: true },
    { id: 'm-4', subject: 'Old read', received: '2026-12-07T09:00:00Z', unread: false },
    { id: 'm-5', subject: 'Triaged', received: '2026-12-07T08:00:00Z', unread: true },
  ];

  const rules = [{ field: 'subject' as const, pattern: '^(automatic reply)' }];
  const triage = { 'team-mail/m-5': { state: 'done' } };

  // Default Power chips hide read, ccOnly, noise, triaged
  const r1 = filterAndCountEmails(rows, {
    typeId: 'team-mail',
    include: { showRead: false, showCcOnly: false, showNoise: false, showTriaged: false },
    triageEntries: triage,
    noiseRules: rules,
    notNoiseIds: new Set(),
  });
  assert.equal(r1.visible.length, 1);
  assert.equal(r1.visible[0].id, 'm-1');
  // Unread non-noise non-triaged = m-1 and m-3 (2)
  assert.equal(r1.badgeCount, 2);

  // EM-03: Not noise override wins
  const r2 = filterAndCountEmails(rows, {
    typeId: 'team-mail',
    include: { showRead: false, showCcOnly: false, showNoise: false, showTriaged: false },
    triageEntries: triage,
    noiseRules: rules,
    notNoiseIds: new Set(['m-2']),
  });
  assert.equal(r2.visible.length, 2);

  const groups = groupEmailsByDay(rows);
  assert.equal(groups.length, 2);
  assert.equal(groups[0].day, '2026-12-08');
  assert.equal(groups[1].day, '2026-12-07');
});

test('HOOK-EM-05: Save as text formats plain UTF-8 email headers and body', () => {
  const txt = formatEmailAsPlainText({
    subject: 'Roadmap',
    from: { name: 'Ada', address: 'ada@example.test' },
    received: '2026-12-08T14:00:00Z',
    text: 'Ship M8 cleanly.',
  });
  assert.ok(txt.includes('Subject: Roadmap'));
  assert.ok(txt.includes('From: Ada <ada@example.test>'));
  assert.ok(txt.includes('Ship M8 cleanly.'));
});

test('MS-01 / MS-02 / MS-04 / MS-06 / WC-03: maxWatched=50, watermark unread, 3-error unreadable, n-new prompt & Cached label', () => {
  assert.equal(DEFAULT_MAX_WATCHED, 50);

  const msgs = [
    { id: '1', time: '2026-12-08T10:00:00Z', from: { id: 'u-2', name: 'Ada' }, text: 'Hi' },
    { id: '2', time: '2026-12-08T10:05:00Z', from: { id: 'u-me', name: 'Kenny' }, text: 'Hey' },
    { id: '3', time: '2026-12-08T10:06:00Z', from: { id: 'u-3', name: 'Lin' }, text: 'Ready?' },
  ];

  // First read baseline -> 0 unread
  const first = computeConversationUnread(msgs.slice(0, 1), null, 'u-me');
  assert.equal(first.unread, 0);
  assert.equal(first.latestTime, '2026-12-08T10:00:00Z');

  // Next read adds 1 own + 1 other -> 1 unread
  const next = computeConversationUnread(msgs, first.latestTime, 'u-me');
  assert.equal(next.unread, 1);

  // MS-04: 3 consecutive errors -> unreadable, success resets
  assert.equal(nextConversationErrorCount(2, false), 3);
  assert.equal(nextConversationErrorCount(3, true), 0);

  // MS-06: "n new" chip fills composer text
  const prompt = buildNewMessagesChipPrompt('Release Room', [msgs[2]]);
  assert.ok(prompt.includes('Release Room'));
  assert.ok(prompt.includes('Lin'));

  // WC-03: Cached M/D h:mm formatting
  const label = formatCachedLabel(new Date(2026, 11, 8, 14, 5).getTime());
  assert.equal(label, 'Cached 12/8 2:05');
});
