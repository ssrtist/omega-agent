<script lang="ts">
  import { store } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  let stripEl: HTMLDivElement | undefined = $state();
  let dragIndex = $state<number | null>(null);
  let dragStartX = 0;
  let dragging = $state(false);

  function onWheel(e: WheelEvent) {
    if (!stripEl) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      stripEl.scrollLeft += e.deltaY;
      e.preventDefault();
    }
  }

  function onTabMouseDown(e: MouseEvent, idx: number) {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button')) return;
    dragIndex = idx;
    dragStartX = e.clientX;
    dragging = false;
    window.addEventListener('mousemove', onDragMove);
    window.addEventListener('mouseup', onDragEnd);
  }

  function onDragMove(e: MouseEvent) {
    if (dragIndex === null || !stripEl) return;
    if (!dragging && Math.abs(e.clientX - dragStartX) < 5) return;
    dragging = true;

    const tabsEls = Array.from(stripEl.querySelectorAll<HTMLElement>('[data-tab-idx]'));
    for (let i = 0; i < tabsEls.length; i++) {
      const r = tabsEls[i].getBoundingClientRect();
      if (e.clientX >= r.left && e.clientX <= r.right && i !== dragIndex) {
        store.reorderTab(dragIndex, i);
        dragIndex = i;
        break;
      }
    }
  }

  function onDragEnd() {
    dragIndex = null;
    dragging = false;
    window.removeEventListener('mousemove', onDragMove);
    window.removeEventListener('mouseup', onDragEnd);
  }
</script>

<div class="tabstrip cz">
  <div
    bind:this={stripEl}
    class="tabs-scroll"
    role="tablist"
    aria-label="Open tabs"
    onwheel={onWheel}
  >
    {#each store.tabs as tab, idx (tab.id)}
      <div
        class="tab"
        class:active={store.activeTabId === tab.id}
        class:dragging={dragging && dragIndex === idx}
        data-tab-idx={idx}
        role="tab"
        tabindex={store.activeTabId === tab.id ? 0 : -1}
        aria-selected={store.activeTabId === tab.id}
        onclick={() => store.selectTab(tab.id)}
        ondblclick={() => store.renameTabPrompt(tab.id)}
        onmousedown={(e) => onTabMouseDown(e, idx)}
        onkeydown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            store.selectTab(tab.id);
          }
        }}
      >
        {#if tab.running || (tab.terminalChatSessionId && Boolean(store.runningSessions[tab.terminalChatSessionId]))}
          <span class="tab-working-dot" title="Working…" aria-label="Working"></span>
        {/if}
        {#if tab.kind === 'terminal'}
          <span class="badge-term">&gt;_</span>
        {:else if tab.kind === 'view'}
          <span class="badge-view">view</span>
        {:else if tab.kind === 'draft'}
          <span class="badge-new">new</span>
        {:else if tab.kind === 'session' && store.isTabExternallyLocked(tab.id)}
          <span class="badge-lock" title="Open in external agy.exe · read-only until it closes">RO</span>
        {/if}
        <span class="tab-title">{tab.title}</span>
        {#if tab.kind === 'session'}
          <button
            type="button"
            class="tab-act"
            class:pinned={tab.pinned}
            aria-label={tab.pinned ? 'Unpin tab' : 'Pin tab'}
            onclick={(e) => {
              e.stopPropagation();
              store.togglePinTab(tab.id);
            }}
          >
            <Icon name={tab.pinned ? 'pin_off' : 'pin'} size={12} />
          </button>
        {/if}
        <button
          type="button"
          class="tab-close"
          aria-label={`Close ${tab.title}`}
          onclick={(e) => {
            e.stopPropagation();
            store.closeTab(tab.id);
          }}
        >
          <Icon name="dismiss" size={10} />
        </button>
      </div>
    {/each}
    <button
      type="button"
      class="strip-btn"
      title="New session (Ctrl+N)"
      aria-label="New session"
      onclick={() => store.openNewDraft()}
    >
      <Icon name="add" size={14} />
    </button>
  </div>

  <div class="strip-end">
    <button
      type="button"
      class="strip-btn"
      title="All open tabs"
      aria-label="All open tabs"
      aria-expanded={store.allTabsMenuOpen}
      onclick={() => (store.allTabsMenuOpen = !store.allTabsMenuOpen)}
    >
      <Icon name="chevron_down" size={14} />
    </button>
    <button
      type="button"
      class="strip-btn"
      title="Maximize the conversation (Ctrl+Shift+M)"
      aria-label="Maximize the conversation"
      aria-pressed={store.isMaximized}
      onclick={() => store.toggleMaximize()}
    >
      <Icon name={store.isMaximized ? 'full_screen_minimize' : 'full_screen_maximize'} size={14} />
    </button>
  </div>

  {#if store.allTabsMenuOpen}
    <div
      class="menu-catcher"
      role="presentation"
      onclick={() => (store.allTabsMenuOpen = false)}
    ></div>
    <div class="all-tabs-menu" role="menu" aria-label="Open tabs menu">
      {#if store.tabs.length === 0}
        <div class="atm-empty">No open tabs</div>
      {:else}
        {#each store.tabs as t}
          <button type="button" class="atm-row" role="menuitem" onclick={() => store.selectTab(t.id)}>
            <span class="atm-title">{t.title}</span>
          </button>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .tabstrip {
    position: relative;
    height: 30px;
    display: flex;
    align-items: flex-end;
    padding: 4px 8px 0;
    background: var(--tabstrip);
    box-shadow: inset 0 -1px 0 var(--line);
    user-select: none;
  }
  .tabs-scroll {
    flex: 1;
    display: flex;
    align-items: flex-end;
    gap: 1px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .tabs-scroll::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    min-width: 128px;
    max-width: 230px;
    flex: 0 1 180px;
    height: 26px;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 5px 6px 5px 11px;
    border-radius: 8px 8px 0 0;
    font-size: calc(var(--fs) + 1px);
    color: var(--tab-fg);
    cursor: pointer;
    transition: transform 0.15s ease;
  }
  .tab:not(.active)::after {
    content: '';
    position: absolute;
    right: 0;
    top: 6px;
    bottom: 6px;
    width: 1px;
    background: var(--line);
  }
  .tab:not(.active):hover {
    background: color-mix(in srgb, var(--bg) 50%, var(--tabstrip));
  }
  .tab.active {
    background: var(--bg);
    color: var(--fg);
    font-weight: 600;
    z-index: 1;
    box-shadow: inset 0 2px 0 var(--acc);
  }
  :global(html[data-theme="hc"]) .tab.active {
    box-shadow: inset 0 0 0 2px var(--selection-border);
    color: var(--selection-text);
  }
  .tab.dragging {
    z-index: 2;
    cursor: grabbing;
    box-shadow: 0 2px 10px var(--shade-25);
  }
  .tab-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tab-act,
  .tab-close {
    border: 0;
    background: transparent;
    padding: 2px;
    border-radius: 3px;
    cursor: pointer;
    display: inline-flex;
    color: inherit;
  }
  .tab-act {
    opacity: 0;
  }
  .tab:hover .tab-act,
  .tab-act.pinned {
    opacity: 1;
  }
  .tab-close:hover,
  .tab-act:hover {
    background: var(--hover);
  }
  .tab-working-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--acc);
    flex-shrink: 0;
    animation: tabPulse 1.1s ease-in-out infinite;
  }
  @keyframes tabPulse {
    0%, 100% {
      opacity: 0.35;
      transform: scale(0.85);
    }
    50% {
      opacity: 1;
      transform: scale(1.15);
    }
  }
  .badge-term {
    padding: 0 4px;
    border-radius: 3px;
    background: var(--term-chip-bg);
    color: var(--term-chip-fg);
    border: 1px solid var(--term-chip-line);
    font-family: var(--mono);
    font-size: 11px;
  }
  .badge-view,
  .badge-new {
    padding: 0 4px;
    border-radius: 3px;
    background: var(--bg3);
    color: var(--dim);
    font-size: 11px;
  }
  .badge-lock {
    padding: 0 4px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--warn) 18%, transparent);
    border: 1px solid color-mix(in srgb, var(--warn) 50%, transparent);
    color: var(--warn);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .strip-end {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-left: 4px;
    margin-bottom: 2px;
  }
  .strip-btn {
    width: 24px;
    height: 22px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--fg);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 2px;
  }
  .strip-btn:hover {
    background: var(--hover);
  }
  .menu-catcher {
    position: fixed;
    inset: 0;
    z-index: 50;
  }
  .all-tabs-menu {
    position: absolute;
    top: 30px;
    right: 8px;
    width: 340px;
    max-height: 320px;
    overflow-y: auto;
    z-index: 60;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    box-shadow: 0 6px 18px var(--shade-20);
    padding: 4px 0;
  }
  .atm-row {
    width: 100%;
    padding: 6px 12px;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .atm-row:hover {
    background: var(--hover);
  }
  .atm-empty {
    padding: 8px 12px;
    color: var(--dim);
    font-size: 12px;
  }
</style>
