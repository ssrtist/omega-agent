<script lang="ts">
  import { formatCachedLabel, type ChatMessage } from '../lib/email_msg.ts';
  import { store } from '../lib/store.svelte.ts';

  interface Props {
    typeId: string;
    typeLabel: string;
    convId: string;
    title: string;
    messages: ChatMessage[];
    cachedAt?: number | null;
    offlineReason?: string;
  }

  let { typeId, typeLabel, convId, title, messages, cachedAt = null, offlineReason = '' }: Props = $props();

  function initials(name: string): string {
    return (
      name
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((w) => w[0]?.toUpperCase() ?? '')
        .join('') || '?'
    );
  }
</script>

<!-- MS-09: Read-only messaging transcript; intentionally zero reply input -->
<div class="mv-wrap" aria-label="Conversation transcript">
  <header class="mv-head">
    <div class="mv-row">
      <h3>{title}</h3>
      {#if cachedAt}
        <span class="mv-cached" title={offlineReason || 'Loaded from encrypted local cache'}>
          {formatCachedLabel(cachedAt)}
        </span>
      {/if}
    </div>
    <div class="mv-acts">
      <span class="dim">{typeLabel} · Read-only transcript</span>
      <button
        type="button"
        class="mv-btn primary"
        onclick={() =>
          store.startSessionOnWorkItem(typeId, typeLabel, {
            id: convId,
            title,
            fields: { convId, title, messages },
          })}
      >
        ▶ Start session
      </button>
    </div>
  </header>

  <div class="mv-scroll">
    {#if messages.length === 0}
      <div class="mv-empty">No messages loaded for this conversation yet.</div>
    {:else}
      {#each messages as msg (msg.id)}
        <article class="mv-msg">
          <div class="mv-avatar" aria-hidden="true">{initials(msg.from?.name ?? '?')}</div>
          <div class="mv-content">
            <div class="mv-meta">
              <strong>{msg.from?.name || 'Unknown'}</strong>
              <span class="dim">{msg.time}</span>
            </div>
            <div class="mv-text">{msg.text || ''}</div>
          </div>
        </article>
      {/each}
    {/if}
  </div>
</div>

<style>
  .mv-wrap {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
  }
  .mv-head {
    padding: 10px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .mv-row,
  .mv-acts {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .mv-head h3 {
    margin: 0;
    font-size: 13.5px;
  }
  .mv-cached {
    font-size: 11px;
    color: var(--dim);
  }
  .mv-btn {
    padding: 3px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    border-radius: 3px;
  }
  .mv-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .mv-scroll {
    flex: 1;
    overflow: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .mv-msg {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }
  .mv-avatar {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: var(--sel);
    color: var(--fg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    font-weight: 600;
    flex-shrink: 0;
  }
  .mv-content {
    flex: 1;
    min-width: 0;
  }
  .mv-meta {
    display: flex;
    gap: 8px;
    font-size: 11.5px;
    margin-bottom: 2px;
  }
  .mv-text {
    font-size: 12.5px;
    line-height: 1.45;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .mv-empty {
    font-size: 12px;
    color: var(--dim);
    font-style: italic;
  }
</style>
