import DOMPurify from 'dompurify';
import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import jsonLang from 'highlight.js/lib/languages/json';
import powershell from 'highlight.js/lib/languages/powershell';
import python from 'highlight.js/lib/languages/python';
import rust from 'highlight.js/lib/languages/rust';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';
import { Marked } from 'marked';

hljs.registerLanguage('powershell', powershell);
hljs.registerLanguage('ps1', powershell);
hljs.registerLanguage('pwsh', powershell);
hljs.registerLanguage('bash', bash);
hljs.registerLanguage('sh', bash);
hljs.registerLanguage('python', python);
hljs.registerLanguage('py', python);
hljs.registerLanguage('json', jsonLang);
hljs.registerLanguage('yaml', yaml);
hljs.registerLanguage('yml', yaml);
hljs.registerLanguage('xml', xml);
hljs.registerLanguage('html', xml);
hljs.registerLanguage('rust', rust);
hljs.registerLanguage('rs', rust);
hljs.registerLanguage('typescript', typescript);
hljs.registerLanguage('ts', typescript);
hljs.registerLanguage('javascript', typescript);
hljs.registerLanguage('js', typescript);

const MAX_HIGHLIGHT_BYTES = 200_000;
const MAX_HIGHLIGHT_LINES = 5000;

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function highlightCode(code: string, lang?: string): { html: string; plainNote?: string } {
  if (code.length > MAX_HIGHLIGHT_BYTES || code.split('\n').length > MAX_HIGHLIGHT_LINES) {
    return {
      html: escapeHtml(code),
      plainNote: 'Large code block shown as plain text',
    };
  }
  const cleanLang = (lang || '').trim().toLowerCase();
  if (cleanLang && hljs.getLanguage(cleanLang)) {
    try {
      return { html: hljs.highlight(code, { language: cleanLang }).value };
    } catch {
      return { html: escapeHtml(code) };
    }
  }
  return { html: escapeHtml(code) };
}

const marked = new Marked({
  gfm: true,
  breaks: false,
  renderer: {
    code({ text, lang }) {
      const { html, plainNote } = highlightCode(text, lang);
      const langTag = lang ? `<span class="code-lang">${escapeHtml(lang)}</span>` : '';
      const note = plainNote ? `<div class="code-note">${escapeHtml(plainNote)}</div>` : '';
      return `<div class="code-wrap"><div class="code-bar">${langTag}<button type="button" class="code-copy" data-copy-code="1">Copy</button></div><pre><code class="hljs">${html}</code></pre>${note}</div>`;
    },
  },
});

const LINKABLE_EXTS =
  'mp4|webm|mov|mkv|avi|mp3|wav|ogg|m4a|flac|aac|png|jpe?g|gif|webp|bmp|svg|ico|pdf|md|markdown|txt|csv|tsv|json|ya?ml|toml|xml|html?|css|scss|sql|ts|tsx|js|jsx|svelte|rs|py|ps1|psm1|bat|cmd|sh|lrc|ass|srt|log|ini|cfg';

const WIN_PATH_IN_TEXT_RE = new RegExp(
  `(?<![A-Za-z0-9_])([A-Za-z]:\\\\(?:[^\\\\/:*?"<>|\\r\\n\`]+\\\\)*[^\\\\/:*?"<>|\\r\\n\`]+?\\.(?:${LINKABLE_EXTS})|[A-Za-z]:\\\\(?:[^\\\\/:*?"<>|\\r\\n\`\\s]+\\\\)*[^\\\\/:*?"<>|\\r\\n\`\\s]+)(?=$|[\\s),;:\\]'"!?]|&[lg]t;)`,
  'gi',
);
const REL_PATH_IN_TEXT_RE = new RegExp(
  `(?<![A-Za-z0-9_:/\\\\])((?:\\.\\.?[\\\\/])?(?:[A-Za-z0-9_.-]+[\\\\/])+[A-Za-z0-9_.-]+\\.(?:${LINKABLE_EXTS}))(?=$|[\\s),;:\\]'"!?]|&[lg]t;)`,
  'gi',
);
const COLON_FILE_IN_TEXT_RE = new RegExp(
  `(?<=:\\s)([A-Za-z0-9_(][^\\r\\n<>|*?"\\t:]{0,160}?\\.(?:${LINKABLE_EXTS}))(?=$|[\\s),;\\]]|&[lg]t;)`,
  'gi',
);
const BARE_FILE_IN_TEXT_RE = new RegExp(
  `(?<![A-Za-z0-9_./\\\\-])([A-Za-z0-9_][A-Za-z0-9_.-]*\\.(?:${LINKABLE_EXTS}))(?=$|[\\s),;:\\]'"!?]|&[lg]t;)`,
  'gi',
);
const CODE_PATH_RE = new RegExp(
  `^(?:[A-Za-z]:[\\\\/].+|\\\\\\\\[^\\\\]+\\\\.+|(?:\\.\\.?[\\\\/])?(?:[A-Za-z0-9_.-]+[\\\\/])+[A-Za-z0-9_ ()\\[\\]'.,&-]+|[A-Za-z0-9_][A-Za-z0-9_ ()\\[\\]'.,&-]{0,160}\\.(?:${LINKABLE_EXTS}))$`,
  'i',
);

const ALLOWED_URI_RE =
  /^(?:(?:https?|mailto|tel|file|item|session):|[A-Za-z]:[\\/]|[^a-z]|[a-z+.-]+(?:[^a-z+.-:]|$))/i;

function encodeFileHref(target: string): string {
  const clean = target.trim();
  if (/^[A-Za-z]:[\\/]/.test(clean)) {
    const posix = clean.replace(/\\/g, '/');
    return `file:///${encodeURI(posix).replace(/#/g, '%23').replace(/\?/g, '%3F')}`;
  }
  return encodeURI(clean).replace(/#/g, '%23').replace(/\?/g, '%3F');
}

function unescapeHtmlEntities(raw: string): string {
  return raw
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'");
}

function linkifyTextSegment(seg: string): string {
  if (!seg || (!seg.includes('.') && !seg.includes('\\'))) return seg;
  // Collect non-overlapping matches in priority order
  const spans: { start: number; end: number; target: string }[] = [];
  const overlaps = (s: number, e: number) =>
    spans.some((sp) => Math.max(sp.start, s) < Math.min(sp.end, e));

  for (const re of [WIN_PATH_IN_TEXT_RE, REL_PATH_IN_TEXT_RE, COLON_FILE_IN_TEXT_RE, BARE_FILE_IN_TEXT_RE]) {
    re.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = re.exec(seg)) !== null) {
      const val = m[1] ?? m[0];
      const start = m.index + m[0].indexOf(val);
      const end = start + val.length;
      if (!val || overlaps(start, end)) continue;
      spans.push({ start, end, target: unescapeHtmlEntities(val) });
    }
  }
  if (spans.length === 0) return seg;
  spans.sort((a, b) => a.start - b.start);

  let out = '';
  let cursor = 0;
  for (const sp of spans) {
    out += seg.slice(cursor, sp.start);
    const href = escapeHtml(encodeFileHref(sp.target));
    out += `<a href="${href}" class="file-ref" data-file-ref="1">${seg.slice(sp.start, sp.end)}</a>`;
    cursor = sp.end;
  }
  out += seg.slice(cursor);
  return out;
}

export function linkifyFileRefsInHtml(html: string): string {
  const parts = html.split(/(<[^>]+>)/g);
  let aDepth = 0;
  let preDepth = 0;
  let btnDepth = 0;
  const out: string[] = [];

  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (!part) continue;
    if (part.startsWith('<') && part.endsWith('>')) {
      const tag = part.toLowerCase();
      if (tag.startsWith('<a ') || tag === '<a>') aDepth += 1;
      else if (tag.startsWith('</a')) aDepth = Math.max(0, aDepth - 1);
      else if (tag.startsWith('<pre') && !tag.startsWith('<prev')) preDepth += 1;
      else if (tag.startsWith('</pre')) preDepth = Math.max(0, preDepth - 1);
      else if (tag.startsWith('<button')) btnDepth += 1;
      else if (tag.startsWith('</button')) btnDepth = Math.max(0, btnDepth - 1);

      // Linkify standalone inline <code>filename.ext</code> outside <a>, <pre>, <button>
      if (
        aDepth === 0 &&
        preDepth === 0 &&
        btnDepth === 0 &&
        (tag === '<code>' || tag.startsWith('<code ')) &&
        i + 2 < parts.length &&
        parts[i + 2].toLowerCase() === '</code>'
      ) {
        const inner = parts[i + 1];
        const decoded = unescapeHtmlEntities(inner).trim();
        if (decoded && !decoded.includes('\n') && CODE_PATH_RE.test(decoded)) {
          const href = escapeHtml(encodeFileHref(decoded));
          out.push(`<a href="${href}" class="file-ref" data-file-ref="1">${part}${inner}${parts[i + 2]}</a>`);
          i += 2;
          continue;
        }
      }
      out.push(part);
    } else if (aDepth === 0 && preDepth === 0 && btnDepth === 0) {
      out.push(linkifyTextSegment(part));
    } else {
      out.push(part);
    }
  }
  return out.join('');
}

const renderCache = new Map<string, string>();

export function renderMarkdown(raw: string): string {
  const cached = renderCache.get(raw);
  if (cached !== undefined) return cached;
  const html = linkifyFileRefsInHtml(marked.parse(raw) as string);
  let purifier: typeof DOMPurify | null = null;
  if (typeof window !== 'undefined') {
    if (typeof DOMPurify?.sanitize === 'function') {
      purifier = DOMPurify;
    } else if (typeof DOMPurify === 'function') {
      purifier = (DOMPurify as unknown as (w: Window) => typeof DOMPurify)(window);
    }
  }
  const safe =
    purifier && typeof purifier.sanitize === 'function'
      ? purifier.sanitize(html, {
          ADD_ATTR: ['data-copy-code', 'data-file-ref'],
          ALLOWED_URI_REGEXP: ALLOWED_URI_RE,
        })
      : html;
  if (renderCache.size > 400) renderCache.clear();
  renderCache.set(raw, safe);
  return safe;
}
