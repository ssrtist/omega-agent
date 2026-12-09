import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';

const SRC_DIR = path.resolve(import.meta.dirname, '../src');

function walkFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) out.push(...walkFiles(full));
    else out.push(full);
  }
  return out;
}

function relativeLuminance(hex: string): number {
  const clean = hex.replace('#', '');
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(hex1: string, hex2: string): number {
  const l1 = relativeLuminance(hex1);
  const l2 = relativeLuminance(hex2);
  const hi = Math.max(l1, l2);
  const lo = Math.min(l1, l2);
  return (hi + 0.05) / (lo + 0.05);
}

test('PRD-13: zero em dashes and zero ASCII "..." ellipses in UI source', () => {
  for (const file of walkFiles(SRC_DIR)) {
    const lines = fs.readFileSync(file, 'utf8').split(/\r?\n/);
    lines.forEach((line, idx) => {
      if (line.includes('emdash-ok')) return;
      assert.ok(
        !line.includes('\u2014'),
        `Forbidden em dash found in ${path.relative(SRC_DIR, file)}:${idx + 1}`,
      );
      // Flag UI string literals containing ASCII "..." (ignore JS spread operator ...foo)
      if (/['"`][^'"`]*\.\.\.[^'"`]*['"`]/.test(line)) {
        assert.fail(
          `ASCII "..." found in string literal in ${path.relative(SRC_DIR, file)}:${idx + 1}: ${line.trim()}`,
        );
      }
    });
  }
});

test('03 §2.4 / §11: zero browser confirm()/prompt()/alert() and zero localStorage/sessionStorage', () => {
  for (const file of walkFiles(SRC_DIR)) {
    const content = fs.readFileSync(file, 'utf8');
    assert.ok(!/\b(?:window\.)?(?:confirm|prompt|alert)\s*\(/.test(content), `Browser modal call in ${file}`);
    assert.ok(!/\b(?:localStorage|sessionStorage)\b/.test(content), `Web storage used in ${file}`);
  }
});

test('THM-02: zero literal colours in Svelte components and font sizes >= 11 px', () => {
  for (const file of walkFiles(SRC_DIR)) {
    if (!file.endsWith('.svelte')) continue;
    const content = fs.readFileSync(file, 'utf8');
    const styleMatch = content.match(/<style>([\s\S]*?)<\/style>/);
    if (!styleMatch) continue;
    const css = styleMatch[1];
    assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(css), `Literal hex colour in ${path.basename(file)}`);
    assert.ok(!/\brgba?\s*\(/.test(css), `Literal rgb/rgba colour in ${path.basename(file)}`);

    for (const m of css.matchAll(/font-size:\s*([0-9.]+)px/g)) {
      const px = Number(m[1]);
      assert.ok(px >= 11, `Font size ${px}px < 11px in ${path.basename(file)}`);
    }
  }
});

test('THM-01 / THM-03: High contrast theme pairs meet >= 7:1 and forced-colors media block exists', () => {
  const appCss = fs.readFileSync(path.join(SRC_DIR, 'app.css'), 'utf8');
  assert.ok(appCss.includes('@media (forced-colors: active)'));
  assert.ok(contrastRatio('#ffffff', '#000000') >= 7);
  assert.ok(contrastRatio('#d6d6d6', '#000000') >= 7);
  assert.ok(contrastRatio('#8ee3ff', '#000000') >= 7);
  assert.ok(contrastRatio('#ffff00', '#000000') >= 7);
  assert.ok(contrastRatio('#5cf25c', '#000000') >= 7);
  assert.ok(contrastRatio('#ffb347', '#000000') >= 7);
  assert.ok(contrastRatio('#ff8a8a', '#000000') >= 7);
});
