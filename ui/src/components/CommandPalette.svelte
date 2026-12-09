<script lang="ts">
  import { call } from '../lib/api.ts';
  import { buildPaletteRows, type PaletteRow, type SettingsPageId } from '../lib/palette.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { SessionInfo } from '../lib/model.ts';

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();

  let query = $state('');
  let selectedIdx = $state(0);
  let inputEl: HTMLInputElement | undefined = $state();
  let transcriptHits = $state<{ id: string; name: string; snippet: string }[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  let rows = $derived(
    buildPaletteRows({
      rawQuery: query,
      ctx: store.commandContext,
      sessions: store.sessions,
      transcriptHits,
    }),
  );

  let grouped = $derived.by(() => {
    const order: PaletteRow['group'][] = ['COMMANDS', 'SETTINGS', 'SESSIONS', 'TRANSCRIPTS'];
    return order
      .map((g) => ({
        group: g,
        items: rows
          .map((row, idx) => ({ row, idx }))
          .filter((x) => x.row.group === g),
      }))
      .filter((g) => g.items.length > 0);
  });

  $effect(() => {
    inputEl?.focus();
  });

  $effect(() => {
    if (selectedIdx >= rows.length) selectedIdx = Math.max(0, rows.length - 1);
  });

  $effect(() => {
    const trimmed = query.trim();
    const clean = trimmed.startsWith('?') ? trimmed.slice(1).trim() : trimmed;
    if (searchTimer) clearTimeout(searchTimer);
    if (clean.length < 3 || trimmed.startsWith('>') || trimmed.startsWith('#') || trimmed.startsWith('@')) {
      transcriptHits = [];
      return;
    }
    searchTimer = setTimeout(async () => {
      const hits = await call<{ id: string; name: string; matches?: { snippet?: string }[] }[]>(
        'search_sessions',
        { query: clean, limit: 20 },
      ).catch(() => []);
      transcriptHits = Array.isArray(hits)
        ? hits.map((h) => ({
            id: h.id,
            name: h.name,
            snippet: h.matches?.[0]?.snippet ?? '',
          }))
        : [];
    }, 250);
  });

  function applyPrefix(p: string) {
    query = `${p} `;
    selectedIdx = 0;
    inputEl?.focus();
  }

  function executeRow(row: PaletteRow) {
    if (row.disabled) return;
    onClose();
    if (row.kind === 'command') {
      store.runCommand(String(row.payload.commandId));
    } else if (row.kind === 'setting') {
      store.openSettingsPage(row.payload.page as SettingsPageId);
    } else if (row.kind === 'session') {
      store.openSession(row.payload.session as SessionInfo);
    } else if (row.kind === 'transcript') {
      store.openSession({ id: String(row.payload.sessionId), name: String(row.payload.name) });
    } else if (row.kind === 'search_action') {
      store.setLeftMode('sessions');
      store.sessionsQuery = String(row.payload.query);
      store.searchConversations(String(row.payload.query));
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (rows.length > 0) selectedIdx = (selectedIdx + 1) % rows.length;
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (rows.length > 0) selectedIdx = (selectedIdx - 1 + rows.length) % rows.length;
    } else if (e.key === 'Enter' && rows[selectedIdx]) {
      e.preventDefault();
      executeRow(rows[selectedIdx]);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<div class="pal-scrim" role="presentation" onclick={onClose}>
  <div
    class="pal-box"
    role="dialog"
    aria-modal="true"
    aria-label="Go to command palette"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={onKeyDown}
  >
    <div class="pal-in-wrap">
      <input
        bind:this={inputEl}
        type="text"
        class="pal-in"
        bind:value={query}
        placeholder="Search commands, settings, sessions and transcripts"
        aria-label="Search commands, settings, sessions and transcripts"
      />
      <div class="pal-prefixes">
        <button type="button" class="pal-pfx" onclick={() => applyPrefix('>')}>&gt; commands</button>
        <button type="button" class="pal-pfx" onclick={() => applyPrefix('#')}># settings</button>
        <button type="button" class="pal-pfx" onclick={() => applyPrefix('@')}>@ sessions</button>
        <button type="button" class="pal-pfx" onclick={() => applyPrefix('?')}>? transcripts</button>
        <span class="pal-cnt">{grouped.length} groups · {rows.length} results</span>
      </div>
    </div>

    <div class="pal-list" role="listbox">
      {#if rows.length === 0}
        <div class="pal-empty">No matching results.</div>
      {:else}
        {#each grouped as g}
          <div class="pal-grp">{g.group}</div>
          {#each g.items as item (item.row.id)}
            <button
              type="button"
              class="pal-row"
              class:selected={item.idx === selectedIdx}
              class:disabled={item.row.disabled}
              disabled={item.row.disabled}
              onclick={() => executeRow(item.row)}
              onmouseenter={() => (selectedIdx = item.idx)}
            >
              <span class="pal-lbl">{item.row.label}</span>
              {#if item.row.detail}
                <span class="pal-det dim">{item.row.detail}</span>
              {/if}
              {#if item.row.keys}
                <kbd class="pal-kbd">{item.row.keys}</kbd>
              {/if}
            </button>
          {/each}
        {/each}
      {/if}
    </div>

    <footer class="pal-foot">
      <span>↑↓ move · Enter run / open · Ctrl+Enter open in a new tab</span>
      <span>{store.accountLogin ? `Signed in as ${store.accountLogin}` : 'Antigravity CLI'}</span>
    </footer>
  </div>
</div>

<style>
  .pal-scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: var(--shade-2);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 8vh;
  }
  .pal-box {
    width: min(640px, 92vw);
    max-height: 76vh;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: 0 12px 32px var(--shade-3);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pal-in-wrap {
    padding: 10px 12px 8px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pal-in {
    width: 100%;
    padding: 7px 10px;
    border: 1px solid var(--acc);
    background: var(--bg);
    color: var(--fg);
    font-size: 13px;
  }
  .pal-prefixes {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 11px;
  }
  .pal-pfx {
    border: 0;
    background: transparent;
    color: var(--dim);
    cursor: pointer;
    padding: 1px 4px;
    font-size: 11px;
  }
  .pal-pfx:hover {
    color: var(--fg);
    background: var(--hover);
  }
  .pal-cnt {
    margin-left: auto;
    color: var(--dim);
  }
  .pal-list {
    flex: 1;
    overflow: auto;
    padding: 4px 0;
  }
  .pal-grp {
    padding: 6px 12px 3px;
    font-size: 11px;
    font-weight: 700;
    color: var(--dim);
    letter-spacing: 0.04em;
  }
  .pal-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    border: 0;
    background: transparent;
    color: var(--fg);
    text-align: left;
    font-size: 12.5px;
    cursor: pointer;
  }
  .pal-row.selected,
  .pal-row:hover {
    background: var(--sel);
  }
  .pal-row.disabled {
    opacity: 0.5;
    cursor: default;
  }
  .pal-lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pal-det {
    font-size: 11.5px;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pal-kbd {
    font-size: 11px;
    padding: 1px 5px;
    border: 1px solid var(--line);
    background: var(--bg2);
    border-radius: 3px;
  }
  .pal-empty {
    padding: 16px;
    text-align: center;
    color: var(--dim);
    font-size: 12px;
  }
  .pal-foot {
    padding: 6px 12px;
    border-top: 1px solid var(--line);
    background: var(--bg2);
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--dim);
  }
</style>
