/**
 * Strict DOMPurify + DOM-backed HTML sanitiser for email bodies and message HTML (`04 §8.6`, `EM-04..06`).
 * Uses DOMPurify with real HTML parsing whenever a DOM (`window` / `document`) is available (WebView2 & jsdom tests).
 */

import DOMPurify from 'dompurify';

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

const FORBID_TAGS = [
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
  'input',
  'button',
  'select',
  'textarea',
  'base',
  'meta',
  'link',
  'noscript',
];

const FORBID_ATTR = ['target', 'srcset', 'ping', 'formaction', 'autofocus', 'autoplay'];

const SAFE_IMAGE_MIME_RE = /^image\/(png|jpeg|jpg|gif|webp|bmp)$/i;
const SAFE_IMAGE_DATA_RE = /^data:image\/(png|jpeg|jpg|gif|webp|bmp);base64,[a-z0-9+/=\s]+$/i;
const SAFE_BASE64_RE = /^[A-Za-z0-9+/=\s]+$/;

function sanitizeCss(css: string, allowRemoteImages: boolean): string {
  // Strip @import, legacy IE expression()/behavior:, and comment obfuscation
  let out = css.replace(/\/\*[\s\S]*?\*\//g, '');
  out = out.replace(/@import\b[^;{}]*;?/gi, '');
  out = out.replace(/expression\s*\([^)]*\)/gi, 'none');
  out = out.replace(/behavior\s*:[^;{}]*;?/gi, '');
  out = out.replace(/-moz-binding\s*:[^;{}]*;?/gi, '');
  // Rewrite position: fixed -> position: absolute
  out = out.replace(/position\s*:\s*fixed/gi, 'position: absolute');
  // Strip remote and protocol-relative url(...) unless remote images are explicitly enabled
  if (!allowRemoteImages) {
    out = out.replace(/url\(\s*['"]?\s*(?:https?:)?\/\/[^)]+\)/gi, 'none');
  }
  // Always strip javascript:/vbscript:/data:text/html in CSS url()
  out = out.replace(/url\(\s*['"]?\s*(?:javascript|vbscript|data\s*:\s*(?!image\/(png|jpeg|jpg|gif|webp|bmp);base64,))[^)]*\)/gi, 'none');
  return out;
}

function estimateBase64Bytes(b64: string): number {
  const clean = b64.replace(/\s+/g, '');
  return Math.floor((clean.length * 3) / 4);
}

function isSafeHref(raw: string): boolean {
  const low = raw.trim().toLowerCase();
  return (
    low.startsWith('http://') ||
    low.startsWith('https://') ||
    low.startsWith('mailto:') ||
    low.startsWith('#')
  );
}

function makePlaceholder(doc: Document, text: string): HTMLSpanElement {
  const span = doc.createElement('span');
  span.className = 'sh-img-ph';
  span.textContent = text;
  return span;
}

function getPurifier(): typeof DOMPurify | null {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return null;
  }
  const dp = DOMPurify as unknown as
    | ((win: Window) => typeof DOMPurify)
    | typeof DOMPurify;
  if (typeof (dp as typeof DOMPurify).sanitize === 'function') {
    return dp as typeof DOMPurify;
  }
  if (typeof dp === 'function') {
    return dp(window);
  }
  return null;
}

function escapePlainText(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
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
  const input = (rawHtml || '').slice(0, maxChars);

  const purifier = getPurifier();
  if (!purifier || typeof document === 'undefined') {
    // Fail-closed plain-text fallback if invoked without any DOM environment
    return {
      html: `<pre>${escapePlainText(input)}</pre>`,
      hasBlockedImages: false,
      oversizedInlineCount: 0,
    };
  }

  // 1. Parse and sanitize through DOMPurify with strict tag/attribute denylists.
  // Allow cid: temporarily so we can resolve inline attachments on the sanitized DOM.
  const cleanHtml = purifier.sanitize(input, {
    FORBID_TAGS,
    FORBID_ATTR,
    ADD_TAGS: ['style'],
    FORCE_BODY: true,
    WHOLE_DOCUMENT: false,
    ALLOW_UNKNOWN_PROTOCOLS: false,
    ALLOWED_URI_REGEXP: /^(?:(?:https?|mailto|cid):|data:image\/(?:png|jpeg|jpg|gif|webp|bmp);base64,|#)/i,
  });

  const tpl = document.createElement('template');
  tpl.innerHTML = cleanHtml;
  const root = tpl.content;

  // 2. Sanitize <style> blocks and inline style attributes
  for (const styleEl of Array.from(root.querySelectorAll('style'))) {
    styleEl.textContent = sanitizeCss(styleEl.textContent ?? '', allowRemote);
  }
  for (const el of Array.from(root.querySelectorAll('[style]'))) {
    const val = el.getAttribute('style') ?? '';
    el.setAttribute('style', sanitizeCss(val, allowRemote));
  }

  // 3. Enforce strict href allowlist on anchors
  for (const a of Array.from(root.querySelectorAll('a'))) {
    const href = a.getAttribute('href');
    if (href !== null && !isSafeHref(href)) {
      a.setAttribute('href', '#blocked');
    }
    a.removeAttribute('target');
  }

  // 4. Process <img> elements: inline cid: (strict MIME/base64 + 1.5 MB cap), remote blocking, safe data URIs
  const inlineMap = new Map<string, InlineImage>();
  for (const img of opts.inlineImages ?? []) {
    if (img.cid) {
      inlineMap.set(img.cid.replace(/^<|>$/g, '').toLowerCase(), img);
    }
  }

  let inlineUsedBytes = 0;
  let hasBlockedImages = false;
  let oversizedInlineCount = 0;

  for (const imgEl of Array.from(root.querySelectorAll('img'))) {
    const src = (imgEl.getAttribute('src') ?? '').trim();
    const low = src.toLowerCase();

    if (low.startsWith('cid:')) {
      const cidKey = src.slice(4).replace(/^<|>$/g, '').toLowerCase();
      const found = inlineMap.get(cidKey);
      const b64 = found?.dataBase64?.replace(/\s+/g, '') ?? '';
      const mime = (found?.contentType ?? 'image/png').split(';')[0].trim().toLowerCase();

      if (!found || !b64 || !SAFE_BASE64_RE.test(b64) || !SAFE_IMAGE_MIME_RE.test(mime)) {
        oversizedInlineCount += 1;
        imgEl.replaceWith(makePlaceholder(document, '[Image not shown (too large)]'));
        continue;
      }
      const bytes = found.size ?? estimateBase64Bytes(b64);
      if (inlineUsedBytes + bytes > MAX_INLINE_IMAGE_BYTES) {
        oversizedInlineCount += 1;
        imgEl.replaceWith(makePlaceholder(document, '[Image not shown (too large)]'));
        continue;
      }
      inlineUsedBytes += bytes;
      imgEl.setAttribute('src', `data:${mime};base64,${b64}`);
      imgEl.setAttribute('referrerpolicy', 'no-referrer');
      continue;
    }

    if (low.startsWith('http://') || low.startsWith('https://')) {
      if (!allowRemote) {
        hasBlockedImages = true;
        imgEl.replaceWith(makePlaceholder(document, '[Remote image blocked]'));
        continue;
      }
      imgEl.setAttribute('referrerpolicy', 'no-referrer');
      continue;
    }

    if (SAFE_IMAGE_DATA_RE.test(src)) {
      imgEl.setAttribute('referrerpolicy', 'no-referrer');
      continue;
    }

    imgEl.replaceWith(makePlaceholder(document, '[Blocked image]'));
  }

  return {
    html: tpl.innerHTML,
    hasBlockedImages,
    oversizedInlineCount,
  };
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
