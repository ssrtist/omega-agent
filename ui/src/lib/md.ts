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

const renderCache = new Map<string, string>();

export function renderMarkdown(raw: string): string {
  const cached = renderCache.get(raw);
  if (cached !== undefined) return cached;
  const html = marked.parse(raw) as string;
  const safe =
    typeof window !== 'undefined' && typeof DOMPurify?.sanitize === 'function'
      ? DOMPurify.sanitize(html, {
          ADD_ATTR: ['data-copy-code'],
        })
      : html;
  if (renderCache.size > 400) renderCache.clear();
  renderCache.set(raw, safe);
  return safe;
}
