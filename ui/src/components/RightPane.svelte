<script lang="ts">
  import { store, type RightTab } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  interface Props {
    collapsedEdge?: boolean;
  }
  let { collapsedEdge = false }: Props = $props();

  const tabs: { id: RightTab; label: string; icon: string }[] = [
    { id: 'artifacts', label: 'Artifacts', icon: 'document_multiple' },
    { id: 'steps', label: 'Steps', icon: 'steps' },
    { id: 'help', label: 'Help', icon: 'question_circle' },
  ];

  function onTabKeyDown(e: KeyboardEvent, idx: number) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const next = (idx + (e.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
    store.toggleRightPane(tabs[next].id);
  }
</script>

{#if collapsedEdge}
  <div class="right-edge" role="toolbar" aria-label="Right pane tabs">
    {#each tabs as t}
      <button
        type="button"
        class="edge-btn"
        title={`Open ${t.label}`}
        aria-label={`Open ${t.label}`}
        onclick={() => store.toggleRightPane(t.id)}
      >
        <Icon name={t.icon} size={16} />
        {#if t.id === 'artifacts' && store.artifactsUnseen}
          <span class="dot"></span>
        {/if}
      </button>
    {/each}
  </div>
{:else}
  <aside class="right-pane" data-pane="right" aria-label="Right pane">
    <div class="rp-tabs" role="tablist" aria-label="Right pane tabs">
      {#each tabs as t, idx}
        <button
          type="button"
          role="tab"
          class="rp-tab"
          class:active={store.rightTab === t.id}
          aria-selected={store.rightTab === t.id}
          tabindex={store.rightTab === t.id ? 0 : -1}
          onclick={() => store.toggleRightPane(t.id)}
          onkeydown={(e) => onTabKeyDown(e, idx)}
        >
          <Icon name={t.icon} size={14} />
          <span>{t.label}</span>
          {#if t.id === 'artifacts' && store.artifactsUnseen}
            <span class="dot"></span>
          {/if}
        </button>
      {/each}
      <div class="rp-spacer"></div>
      <button
        type="button"
        class="rp-collapse"
        title="Collapse right pane (Ctrl+Alt+B)"
        aria-label="Collapse right pane"
        onclick={() => store.toggleRightPane()}
      >
        <Icon name="panel_right" size={14} />
      </button>
    </div>

    <div class="rp-body">
      {#if store.rightTab === 'artifacts'}
        <div class="rp-empty">Open a file, link or work item to view it here.</div>
      {:else if store.rightTab === 'steps'}
        <div class="rp-empty">Live turn steps and tool calls appear here.</div>
      {:else}
        <div class="rp-help">
          <h3>Simple Harness Help</h3>
          <p>Use <strong>Ctrl+N</strong> to start a new Antigravity session, <strong>Ctrl+K</strong> for Go to…, and <strong>Ctrl+/</strong> for Keyboard shortcuts.</p>
        </div>
      {/if}
    </div>
  </aside>
{/if}

<style>
  .right-edge {
    position: fixed;
    right: 0;
    top: 50%;
    transform: translateY(-50%);
    width: 22px;
    z-index: 30;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 1px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-right: 0;
    border-radius: 6px 0 0 6px;
    box-shadow: 0 3px 10px var(--shade-18);
  }
  .edge-btn {
    position: relative;
    width: 20px;
    height: 26px;
    border: 0;
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--fg);
  }
  .edge-btn:hover {
    background: var(--hover);
  }
  .right-pane {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border-left: 1px solid var(--line);
    overflow: hidden;
  }
  .rp-tabs {
    min-height: 30px;
    display: flex;
    align-items: stretch;
    gap: 2px;
    padding: 0 6px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
  }
  .rp-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 0 8px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--dim);
    cursor: pointer;
  }
  .rp-tab.active {
    color: var(--fg);
    border-bottom-color: var(--acc);
  }
  .rp-spacer {
    flex: 1;
  }
  .rp-collapse {
    width: 24px;
    border: 0;
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rp-collapse:hover {
    background: var(--hover);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--acc);
  }
  .rp-body {
    flex: 1;
    overflow: auto;
    padding: 12px;
  }
  .rp-empty {
    color: var(--dim);
    font-style: italic;
  }
  .rp-help h3 {
    margin: 0 0 8px;
    font-size: 14px;
  }
</style>
