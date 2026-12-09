<script lang="ts">
  import {
    filterAttentionRows,
    nextJumpableIndex,
    type AttentionFilter,
    type AttentionRow,
  } from '../lib/attention.ts';
  import { formatAge } from '../lib/model.ts';
  import Icon from './Icon.svelte';

  interface Props {
    rows: AttentionRow[];
    uiMode: 'simple' | 'power';
    onAction: (row: AttentionRow) => void;
    onClose: () => void;
  }

  let { rows, uiMode, onAction, onClose }: Props = $props();

  let filter = $state<AttentionFilter>('all');
  let selectedIdx = $state(0);
  let drawerEl: HTMLDivElement | undefined = $state();

  let visible = $derived(filterAttentionRows(rows, filter));
  let needsCount = $derived(rows.filter((r) => r.group === 'needs_you').length);
  let runCount = $derived(rows.filter((r) => r.group === 'running').length);
  let autoCount = $derived(rows.filter((r) => r.group === 'automations').length);
  let workCount = $derived(rows.filter((r) => r.group === 'work').length);

  let grouped = $derived.by(() => {
    const order: { key: AttentionRow['group']; label: string }[] = [
      { key: 'needs_you', label: 'NEEDS YOU' },
      { key: 'running', label: 'RUNNING' },
      { key: 'automations', label: 'AUTOMATIONS' },
      { key: 'work', label: 'NEW WORK ITEMS' },
    ];
    return order
      .map((g) => ({
        ...g,
        items: visible
          .map((row, idx) => ({ row, idx }))
          .filter((x) => x.row.group === g.key),
      }))
      .filter((g) => g.items.length > 0);
  });

  export function stepSelection(reverse = false): AttentionRow | null {
    const next = nextJumpableIndex(visible, selectedIdx, reverse);
    if (next < 0) return null;
    selectedIdx = next;
    return visible[next] ?? null;
  }

  $effect(() => {
    drawerEl?.focus();
  });

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Enter' && visible[selectedIdx]) {
      e.preventDefault();
      onAction(visible[selectedIdx]);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      stepSelection(false);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      stepSelection(true);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={drawerEl}
  class="att-drawer"
  role="dialog"
  aria-modal="true"
  aria-label="Attention Center"
  tabindex="-1"
  onkeydown={onKeyDown}
>
  <header class="att-head">
    <div class="att-title">
      <strong>Attention Center</strong>
      <span class="att-cnt">{rows.length} {rows.length === 1 ? 'item' : 'items'}</span>
    </div>
    <div class="att-head-right">
      <kbd>Ctrl+J</kbd>
      <button type="button" class="att-close" aria-label="Close Attention Center" onclick={onClose}>
        <Icon name="dismiss" size={14} />
      </button>
    </div>
  </header>

  <div class="att-filters" role="tablist" aria-label="Filter attention items">
    <button type="button" class="af-pill" class:active={filter === 'all'} onclick={() => (filter = 'all')}>
      All ({rows.length})
    </button>
    <button type="button" class="af-pill" class:active={filter === 'needs_you'} onclick={() => (filter = 'needs_you')}>
      Needs you ({needsCount})
    </button>
    <button type="button" class="af-pill" class:active={filter === 'running'} onclick={() => (filter = 'running')}>
      Running ({runCount})
    </button>
    {#if uiMode === 'power' || autoCount > 0}
      <button type="button" class="af-pill" class:active={filter === 'automations'} onclick={() => (filter = 'automations')}>
        Automations ({autoCount})
      </button>
    {/if}
    {#if workCount > 0}
      <button type="button" class="af-pill" class:active={filter === 'work'} onclick={() => (filter = 'work')}>
        Work ({workCount})
      </button>
    {/if}
  </div>

  <div class="att-body">
    {#if grouped.length === 0}
      <div class="att-empty">Nothing is running or waiting for you.</div>
    {:else}
      {#each grouped as sec}
        <div class="att-sec">{sec.label}</div>
        {#each sec.items as { row, idx } (row.id)}
          <div class="att-row" class:sel={idx === selectedIdx}>
            <div class="ar-top">
              <span class="ar-chip" class:warn={row.severity === 'warn'} class:err={row.severity === 'err'} class:ok={row.severity === 'ok'}>
                {row.chip}
              </span>
              <strong class="ar-title">{row.title}</strong>
              {#if row.ageMs > 0}
                <span class="ar-age">{formatAge(Date.now() - row.ageMs)}</span>
              {/if}
            </div>
            <div class="ar-bottom">
              <span class="ar-det">{row.detail}</span>
              <button
                type="button"
                class="ar-btn"
                class:primary={row.actionKind === 'answer'}
                onclick={() => onAction(row)}
              >
                {row.actionLabel}
              </button>
            </div>
          </div>
        {/each}
      {/each}
    {/if}
  </div>

  <footer class="att-foot">
    Ctrl+J next · Ctrl+Shift+J previous · Enter action · Esc close
  </footer>
</div>

<style>
  .att-drawer {
    position: fixed;
    top: 32px;
    right: 0;
    bottom: 24px;
    width: min(520px, 92vw);
    background: var(--bg);
    border-left: 1px solid var(--line);
    box-shadow: -4px 0 18px var(--shade-22);
    z-index: 80;
    display: flex;
    flex-direction: column;
    outline: none;
  }
  .att-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .att-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .att-cnt {
    font-size: 11.5px;
    color: var(--dim);
  }
  .att-head-right {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .att-close {
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg);
    padding: 3px;
    cursor: pointer;
    display: inline-flex;
  }
  .att-close:hover {
    background: var(--hover);
    border-color: var(--line);
  }
  .att-filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--line);
  }
  .af-pill {
    padding: 3px 9px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .af-pill.active {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .att-body {
    flex: 1;
    overflow: auto;
    padding: 8px 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .att-empty {
    padding: 32px 12px;
    text-align: center;
    font-style: italic;
    color: var(--dim);
    font-size: 12.5px;
  }
  .att-sec {
    margin-top: 6px;
    font-size: 11px;
    font-weight: 700;
    color: var(--dim);
    letter-spacing: 0.04em;
  }
  .att-row {
    padding: 8px 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .att-row.sel {
    border-color: var(--acc);
    background: var(--sel);
  }
  .ar-top {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ar-chip {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 6px;
    border: 1px solid var(--line);
    background: var(--bg);
  }
  .ar-chip.warn {
    color: var(--warn);
    border-color: var(--warn);
  }
  .ar-chip.err {
    color: var(--danger-text);
    border-color: var(--err);
  }
  .ar-chip.ok {
    color: var(--ok);
    border-color: var(--ok);
  }
  .ar-title {
    font-size: 12.5px;
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ar-age {
    font-size: 11px;
    color: var(--dim);
  }
  .ar-bottom {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ar-det {
    font-size: 11.5px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ar-btn {
    padding: 3px 9px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    flex-shrink: 0;
  }
  .ar-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .att-foot {
    padding: 6px 14px;
    border-top: 1px solid var(--line);
    background: var(--panel);
    font-size: 11px;
    color: var(--dim);
  }
  kbd {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--dim);
  }
</style>
