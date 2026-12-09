<script lang="ts">
  import { buildAttentionSummary } from '../lib/statusbar.ts';
  import { store } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  let attention = $derived(
    buildAttentionSummary({
      running: store.runningClassic + store.runningAcp,
      questions: store.pendingQuestions,
      permissions: store.pendingPermissions,
      failed: store.failedCount,
      stalled: store.stalledCount,
      finished: store.finishedCount,
      maxConcurrent: store.maxConcurrent,
    }),
  );
</script>

<footer class="statusbar cz" data-pane="statusbar" aria-label="Status bar">
  <!-- Left zone (SB-02) -->
  <div class="sb-left">
    <button
      type="button"
      class="sb-btn sb-folder"
      title={store.workspace || store.workspaceName}
      onclick={() => store.runCommand('file.reveal_folder')}
    >
      <span aria-hidden="true">📁</span>
      <span>{store.workspaceName}</span>
    </button>
    {#if store.readingAloud}
      <button
        type="button"
        class="sb-btn sb-stop-read"
        onclick={() => (store.readingAloud = false)}
      >
        ■ Stop reading
      </button>
    {/if}
  </div>

  <!-- Centre zone (SB-03) -->
  <div class="sb-centre">
    <button
      type="button"
      class="sb-btn"
      title={attention.tooltip}
      aria-expanded={store.attentionOpen}
      onclick={() => store.runCommand('attention.open')}
    >
      {#if attention.showRunningDot}
        <span class="sb-run-dot" aria-hidden="true">●</span>
      {/if}
      {#each attention.segments as seg, i}
        {#if i > 0}<span class="sb-sep"> · </span>{/if}
        <span class:sb-bold={seg.bold}>{seg.text}</span>
      {/each}
    </button>

    {#if store.uiMode === 'power' && store.waitingSubAgents > 0}
      <span class="sb-chip warn">
        ⏳ waiting on {store.waitingSubAgents} {store.waitingSubAgents === 1 ? 'agent' : 'agents'}
      </span>
    {/if}

    {#if store.sourcesDown.length > 0}
      <button
        type="button"
        class="sb-btn sb-down"
        title={store.sourcesDown.join('\n')}
        onclick={() => store.showToast(store.sourcesDown.join(' · '))}
      >
        ⚡ {store.sourcesDown.length} {store.sourcesDown.length === 1 ? 'source' : 'sources'} down
      </button>
    {/if}

    {#if store.uiMode === 'power' && store.activeContextPct !== null}
      <span
        class="sb-chip"
        class:warn={store.activeContextPct >= 60 && store.activeContextPct < 85}
        class:danger={store.activeContextPct >= 85}
      >
        ◔ Context {store.activeContextPct}%
      </span>
    {/if}
  </div>

  <!-- Right zone (SB-04) -->
  <div class="sb-right">
    <button
      type="button"
      class="sb-btn"
      class:sb-signed-out={!store.accountLogin}
      aria-haspopup="menu"
      aria-expanded={store.accountMenuOpen}
      onclick={() => (store.accountMenuOpen = !store.accountMenuOpen)}
    >
      {#if store.accountLogin}
        <Icon name="person_circle" size={13} />
        <span>{store.accountLogin}</span>
      {:else}
        <span>⚠ Signed out</span>
      {/if}
    </button>

    {#if store.quotaSummary}
      <button
        type="button"
        class="sb-btn sb-quota"
        class:low={store.quotaLow}
        title={store.quotaTooltip || 'Antigravity CLI quota (click to refresh)'}
        onclick={() => store.refreshQuota(true)}
      >
        {store.quotaSummary}
      </button>
    {/if}

    <button
      type="button"
      class="sb-btn"
      title="Keyboard shortcuts (Ctrl+/)"
      aria-label="Keyboard shortcuts"
      onclick={() => store.runCommand('help.shortcuts')}
    >
      <Icon name="keyboard" size={13} />
    </button>

    <button
      type="button"
      class="sb-btn sb-zoom"
      title="Reset zoom to 100%"
      onclick={() => store.zoomReset()}
    >
      {Math.round(store.zoom * 100)}%
    </button>
  </div>

  {#if store.accountMenuOpen}
    <div
      class="acc-catcher"
      role="presentation"
      onclick={() => (store.accountMenuOpen = false)}
    ></div>
    <div class="acc-menu" role="menu" aria-label="Account menu">
      <div class="acc-head">
        {store.accountLogin ? `Signed in as ${store.accountLogin}` : 'Antigravity CLI: not signed in'}
      </div>
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.signin')}>
        {store.accountLogin ? 'Sign in another account…' : 'Sign in…'}
      </button>
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.signout')}>
        Sign out…
      </button>
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.secrets')}>
        Accounts…
      </button>
    </div>
  {/if}
</footer>

<style>
  .statusbar {
    position: relative;
    height: 24px;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    padding: 0 8px;
    background: var(--status-bg);
    color: var(--status-fg);
    border-top: 1px solid var(--line);
    font-size: var(--sb-fs);
    white-space: nowrap;
    overflow: hidden;
    user-select: none;
  }
  .sb-left,
  .sb-centre,
  .sb-right {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .sb-centre {
    justify-content: center;
  }
  .sb-right {
    justify-content: flex-end;
  }
  .sb-btn {
    height: 20px;
    padding: 0 5px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: inherit;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    font-size: var(--sb-fs);
    white-space: nowrap;
  }
  .sb-btn:hover {
    background: var(--hover);
  }
  .sb-folder {
    color: var(--acc);
    font-weight: 600;
  }
  .sb-stop-read {
    color: var(--warn);
    font-weight: 600;
  }
  .sb-run-dot {
    color: var(--ok);
  }
  .sb-bold {
    font-weight: 600;
  }
  .sb-down,
  .sb-signed-out {
    color: var(--danger-text);
    font-weight: 700;
  }
  .sb-chip {
    font-variant-numeric: tabular-nums;
  }
  .sb-chip.warn {
    color: var(--warn);
  }
  .sb-chip.danger {
    color: var(--danger-text);
    font-weight: 700;
  }
  .sb-quota,
  .sb-zoom {
    font-variant-numeric: tabular-nums;
  }
  .sb-quota.low {
    color: var(--credits-low);
    font-weight: 700;
  }
  .acc-catcher {
    position: fixed;
    inset: 0;
    z-index: 119;
  }
  .acc-menu {
    position: fixed;
    right: 8px;
    bottom: 28px;
    width: 240px;
    z-index: 120;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--line);
    border-radius: 4px;
    box-shadow: 0 4px 16px var(--shade-20);
    padding: 4px 0;
  }
  .acc-head {
    padding: 6px 12px;
    font-size: 11.5px;
    color: var(--dim);
    border-bottom: 1px solid var(--line);
  }
  .acc-row {
    width: 100%;
    padding: 6px 12px;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .acc-row:hover {
    background: var(--hover);
  }
</style>
