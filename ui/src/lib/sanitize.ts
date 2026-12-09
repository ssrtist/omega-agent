/**
 * Strict HTML sanitiser for email bodies and message HTML (`04 §8.6`, `EM-04..06`).
 * Runs in both browser WebView2 and Node unit tests (zero external DOM dependency).
 */

export const MAX_INLINE_IMAGE_BYTES = Math.floor(1.5 * 1024 * 1024); // 1.5 MB (EM-04)
export const MAX_EMAIL_HTML_CHARS = 4_000_000;
export const MAX_MSG_HTML_CHARS = 200_000;

export interface InlineImage {
  cid: string;
  contentType?: string;
  dataBase64?: string;
  size?: number;
}

export interface SanitizeResult {
  html: string;
  hasBlockedImages: boolean;
  oversizedInlineCount: number;
}

const DROP_WITH_CONTENT_TAGS = [
  'script',
  'iframe',
  'frame',
  'frameset',
  'object',
  'embed',
  'applet',
  'svg',
  'math',
  'template',
  'form',
];

const DROP_TAG_ONLY = ['input', 'button', 'select', 'textarea', 'base', 'meta', 'link'];

const SAFE_IMAGE_DATA_RE = /^data:image\/(png|jpeg|jpg|gif|webp|bmp);base64,/i;

function sanitizeCss(css: string, allowRemoteImages: boolean): string {
  // Remove @import rules (EM-06)
  let out = css.replace(/@import\b[^;]*;?/gi, '');
  // Rewrite position: fixed -> position: absolute
  out = out.replace(/position\s*:\s*fixed/gi, 'position: absolute');
  // Strip remote url(...) unless images are loaded
  if (!allowRemoteImages) {
    out = out.replace(/url\(\s*['"]?\s*https?:\/\/[^)]+\)/gi, 'none');
  }
  return out;
}

function estimateBase64Bytes(b64: string): number {
  const clean = b64.replace(/\s+/g, '');
  return Math.floor((clean.length * 3) / 4);
}

/**
 * Sanitise untrusted email or message HTML (`04 §8.6`, `EM-04`, `EM-05`, `EM-06`).
 */
export function sanitizeConnectorHtml(
  rawHtml: string,
  opts: {
    allowRemoteImages?: boolean;
    inlineImages?: InlineImage[];
    maxChars?: number;
  } = {},
): SanitizeResult {
  const allowRemote = Boolean(opts.allowRemoteImages);
  const maxChars = opts.maxChars ?? MAX_EMAIL_HTML_CHARS;
  let html = (rawHtml || '').slice(0, maxChars);

  // 1. Remove forbidden container elements and their inner content
  for (const tag of DROP_WITH_CONTENT_TAGS) {
    const pairRe = new RegExp(`<${tag}\\b[^>]*>[\\s\\S]*?<\\/${tag}>`, 'gi');
    const singleRe = new RegExp(`<${tag}\\b[^>]*\\/?>`, 'gi');
    html = html.replace(pairRe, '').replace(singleRe, '');
  }

  // 2. Remove forbidden void/control tags
  for (const tag of DROP_TAG_ONLY) {
    const re = new RegExp(`<\\/?${tag}\\b[^>]*>`, 'gi');
    html = html.replace(re, '');
  }

  // 3. Sanitise <style> blocks
  html = html.replace(/<style\b[^>]*>([\s\S]*?)<\/style>/gi, (_m, inner: string) => {
    return `<style>${sanitizeCss(inner, allowRemote)}</style>`;
  });

  // 4. Strip event handlers (on*) and forbidden attributes (target, srcset, ping, formaction)
  html = html.replace(/\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '');
  html = html.replace(/\s+(?:target|srcset|ping|formaction)\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '');

  // 5. Neutralise javascript:/vbscript:/data: in href attributes
  html = html.replace(
    /(\bhref\s*=\s*)(["'])\s*([^"']*)\2/gi,
    (_m, pre: string, q: string, val: string) => {
      const low = val.trim().toLowerCase();
      if (low.startsWith('http://') || low.startsWith('https://') || low.startsWith('mailto:') || low.startsWith('#')) {
        return `${pre}${q}${val}${q}`;
      }
      return `${pre}${q}#blocked${q}`;
    },
  );

  // 6. Handle <img> tags: inline cid: (within 1.5 MB cap) and remote http(s) blocking
  const inlineMap = new Map<string, InlineImage>();
  for (const img of opts.inlineImages ?? []) {
    if (img.cid) {
      inlineMap.set(img.cid.replace(/^<|>$/g, '').toLowerCase(), img);
    }
  }

  let inlineUsedBytes = 0;
  let hasBlockedImages = false;
  let oversizedInlineCount = 0;

  html = html.replace(/<img\b[^>]*>/gi, (tag) => {
    const srcMatch = /\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i.exec(tag);
    const src = (srcMatch?.[1] ?? srcMatch?.[2] ?? srcMatch?.[3] ?? '').trim();
    const low = src.toLowerCase();

    if (low.startsWith('cid:')) {
      const cidKey = src.slice(4).replace(/^<|>$/g, '').toLowerCase();
      const found = inlineMap.get(cidKey);
      if (!found || !found.dataBase64) {
        oversizedInlineCount += 1;
        return '<span class="sh-img-ph">[Image not shown (too large)]</span>';
      }
      const bytes = found.size ?? estimateBase64Bytes(found.dataBase64);
      if (inlineUsedBytes + bytes > MAX_INLINE_IMAGE_BYTES) {
        oversizedInlineCount += 1;
        return '<span class="sh-img-ph">[Image not shown (too large)]</span>';
      }
      inlineUsedBytes += bytes;
      const mime = found.contentType || 'image/png';
      return `<img src="data:${mime};base64,${found.dataBase64}" referrerpolicy="no-referrer" />`;
    }

    if (low.startsWith('http://') || low.startsWith('https://')) {
      if (!allowRemote) {
        hasBlockedImages = true;
        return '<span class="sh-img-ph">[Remote image blocked]</span>';
      }
      const safeTag = tag.replace(/\s+referrerpolicy\s*=\s*["'][^"']*["']/gi, '');
      return safeTag.replace(/\/?>$/, ' referrerpolicy="no-referrer" />');
    }

    if (SAFE_IMAGE_DATA_RE.test(src)) {
      return tag;
    }

    return '<span class="sh-img-ph">[Blocked image]</span>';
  });

  // 7. Inline style attributes: strip remote url() and position: fixed
  html = html.replace(/\bstyle\s*=\s*(["'])([\s\S]*?)\1/gi, (_m, q: string, css: string) => {
    return `style=${q}${sanitizeCss(css, allowRemote)}${q}`;
  });

  return { html, hasBlockedImages, oversizedInlineCount };
}

/**
 * Format an email message as plain UTF-8 `.txt` for Save as text (`HOOK-EM-05`).
 */
export function formatEmailAsPlainText(email: {
  subject?: string;
  from?: { name?: string; address?: string };
  to?: { name?: string; address?: string }[];
  received?: string;
  text?: string;
  html?: string;
}): string {
  const fromStr = email.from
    ? [email.from.name, email.from.address ? `<${email.from.address}>` : ''].filter(Boolean).join(' ')
    : '';
  const toStr = (email.to ?? [])
    .map((r) => [r.name, r.address ? `<${r.address}>` : ''].filter(Boolean).join(' '))
    .filter(Boolean)
    .join(', ');
  const body =
    email.text?.trim() ||
    (email.html ? email.html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim() : '');
  return [
    `Subject: ${email.subject || '(no subject)'}`,
    fromStr ? `From: ${fromStr}` : '',
    toStr ? `To: ${toStr}` : '',
    email.received ? `Date: ${email.received}` : '',
    '',
    body,
  ]
    .filter((l, i) => i >= 4 || Boolean(l))
    .join('\n');
}
