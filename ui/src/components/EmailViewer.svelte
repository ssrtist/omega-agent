<script lang="ts">
  import { call } from '../lib/api.ts';
  import { formatCachedLabel } from '../lib/email_msg.ts';
  import { formatEmailAsPlainText, sanitizeConnectorHtml, type InlineImage } from '../lib/sanitize.ts';
  import { store } from '../lib/store.svelte.ts';

  interface EmailAttachment {
    id: string;
    name: string;
    size?: number;
    contentType?: string;
    url?: string;
  }

  interface Props {
    typeId: string;
    typeLabel: string;
    itemId: string;
    item: Record<string, unknown>;
    cachedAt?: number | null;
    offlineReason?: string;
  }

  let { typeId, typeLabel, itemId, item, cachedAt = null, offlineReason = '' }: Props = $props();

  let allowRemoteImages = $state(false);
  let shadowHost: HTMLDivElement | undefined = $state();

  let subject = $derived(String(item.subject ?? item.title ?? '(no subject)'));
  let fromObj = $derived((item.from ?? {}) as { name?: string; address?: string });
  let toList = $derived(Array.isArray(item.to) ? (item.to as { name?: string; address?: string }[]) : []);
  let received = $derived(String(item.received ?? ''));
  let rawHtml = $derived(String(item.html ?? ''));
  let rawText = $derived(String(item.text ?? ''));
  let inlineImages = $derived(Array.isArray(item.inline) ? (item.inline as InlineImage[]) : []);
  let attachments = $derived(Array.isArray(item.attachments) ? (item.attachments as EmailAttachment[]) : []);
  let triageState = $derived(store.triageEntries[`${typeId}/${itemId}`]?.state ?? null);

  let sanitized = $derived(
    rawHtml
      ? sanitizeConnectorHtml(rawHtml, { allowRemoteImages, inlineImages })
      : { html: '', hasBlockedImages: false, oversizedInlineCount: 0 },
  );

  // Render sanitised HTML inside an open Shadow Root so email CSS cannot affect the app (EM-06)
  $effect(() => {
    if (!shadowHost || !rawHtml) return;
    const root = shadowHost.shadowRoot ?? shadowHost.attachShadow({ mode: 'open' });
    root.innerHTML = `<style>:host{display:block;font-family:system-ui,sans-serif;font-size:13px;line-height:1.5;word-break:break-word;} .sh-img-ph{display:inline-block;padding:2px 6px;border:1px dashed currentColor;opacity:0.7;font-size:11.5px;}</style>${sanitized.html}`;
    const onClick = (e: Event) => {
      const a = (e.target as HTMLElement | null)?.closest('a');
      if (!a) return;
      e.preventDefault();
      const href = a.getAttribute('href') || '';
      if (/^(https?:|mailto:)/i.test(href)) {
        store.openLink(href);
      } else {
        store.showToast(`Not opened (unsupported link): ${href.slice(0, 60)}`, 'warn');
      }
    };
    const onContextMenu = (e: Event) => {
      const me = e as MouseEvent;
      const a = (me.target as HTMLElement | null)?.closest('a');
      if (!a) return;
      const href = a.getAttribute('href') || '';
      if (/^(https?:|mailto:)/i.test(href)) {
        store.openLinkContextMenu(me, href, a.textContent?.trim() || undefined);
      }
    };
    root.addEventListener('click', onClick);
    root.addEventListener('contextmenu', onContextMenu);
    return () => {
      root.removeEventListener('click', onClick);
      root.removeEventListener('contextmenu', onContextMenu);
    };
  });

  async function saveAsText() {
    const txt = formatEmailAsPlainText({
      subject,
      from: fromObj,
      to: toList,
      received,
      text: rawText,
      html: rawHtml,
    });
    const res = await call<{ path?: string }>('download_artifact', {
      kind: 'text',
      value: txt,
      name: `${subject.slice(0, 40) || 'email'}.txt`,
    }).catch((e) => {
      store.showToast(`Save failed: ${String(e)}`, 'error');
      return null;
    });
    if (res?.path) {
      store.showToast(`Saved as text: ${res.path}`, 'ok');
    }
  }

  async function openAttachment(att: EmailAttachment) {
    type AttRes = { ok?: boolean; path?: string; error?: { message?: string } };
    const res: AttRes = await call<AttRes>(
      'work_type_call',
      {
        id: typeId,
        verb: 'attachment',
        params: { id: itemId, attId: att.id, name: att.name, attUrl: att.url ?? '' },
      },
    ).catch((e): AttRes => ({ ok: false, error: { message: String(e) } }));
    if (res?.ok && res.path) {
      store.showToast(`Saved attachment: ${res.path}`, 'ok');
      store.openArtifact({ kind: 'file', label: att.name, value: res.path, origin: 'work' });
    } else {
      store.showToast(res?.error?.message ?? 'Could not fetch attachment.', 'error');
    }
  }

  async function setTriage(state: string | null) {
    await store.setItemTriage(typeId, itemId, state);
  }
</script>

<div class="em-wrap">
  <header class="em-head">
    <div class="em-title-row">
      <h3>{subject}</h3>
      {#if cachedAt}
        <span class="em-cached" title={offlineReason || 'Loaded from encrypted local cache'}>
          {formatCachedLabel(cachedAt)}
        </span>
      {/if}
    </div>
    <div class="em-meta dim">
      {#if fromObj.name || fromObj.address}
        <div>From: {fromObj.name ?? ''} {fromObj.address ? `<${fromObj.address}>` : ''}</div>
      {/if}
      {#if received}
        <div>Date: {received}</div>
      {/if}
      <div>Source: {typeLabel}</div>
    </div>

    <div class="em-actions">
      <button
        type="button"
        class="em-btn primary"
        onclick={() =>
          store.startSessionOnWorkItem(typeId, typeLabel, {
            id: itemId,
            title: subject,
            fields: item,
          })}
      >
        ▶ Start session
      </button>
      <button type="button" class="em-btn" onclick={saveAsText}>Save as text (.txt)</button>
    </div>

    <!-- Triage chips (WRK-11, EM-09) -->
    <div class="em-triage" aria-label="Triage">
      {#each [
        ['done', 'Done'],
        ['not-mine', 'Not mine'],
        ['no-action', 'No action needed'],
        ['ignore', 'Ignore'],
      ] as [code, label]}
        <button
          type="button"
          class="tr-chip"
          class:active={triageState === code}
          onclick={() => setTriage(code)}
        >
          {label}
        </button>
      {/each}
      {#if triageState}
        <button type="button" class="tr-chip" onclick={() => setTriage('clear')}>Clear</button>
      {/if}
    </div>
  </header>

  {#if sanitized.hasBlockedImages && !allowRemoteImages}
    <div class="em-img-bar">
      <span>Remote images are blocked.</span>
      <button type="button" class="em-btn" onclick={() => (allowRemoteImages = true)}>
        Load images
      </button>
    </div>
  {/if}

  {#if attachments.length > 0}
    <div class="em-atts">
      <span class="dim">Attachments:</span>
      {#each attachments as att (att.id)}
        <button type="button" class="em-btn" onclick={() => openAttachment(att)}>
          📎 {att.name}
        </button>
      {/each}
    </div>
  {/if}

  <div class="em-body">
    {#if rawHtml}
      <div class="em-shadow" bind:this={shadowHost}></div>
    {:else}
      <pre class="em-plain">{rawText || '(empty message)'}</pre>
    {/if}
  </div>
</div>

<style>
  .em-wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
  }
  .em-head {
    padding: 10px 12px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--panel);
  }
  .em-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .em-head h3 {
    margin: 0;
    font-size: 13.5px;
  }
  .em-cached {
    font-size: 11px;
    color: var(--dim);
    white-space: nowrap;
  }
  .em-meta {
    font-size: 11.5px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .em-actions,
  .em-triage,
  .em-atts {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    align-items: center;
  }
  .em-atts {
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    font-size: 11.5px;
  }
  .em-img-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 12px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
    font-size: 11.5px;
  }
  .em-btn,
  .tr-chip {
    padding: 3px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    border-radius: 3px;
  }
  .em-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .tr-chip.active {
    background: var(--sel);
    border-color: var(--acc);
  }
  .em-body {
    flex: 1;
    overflow: auto;
    padding: 12px;
  }
  .em-plain {
    margin: 0;
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 12.5px;
    line-height: 1.5;
  }
</style>
