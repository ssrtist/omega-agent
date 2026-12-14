<script lang="ts">
  import { tick } from 'svelte';
  import { buildAttentionSummary } from '../lib/statusbar.ts';
  import { store } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  let accMenuEl: HTMLDivElement | undefined = $state();

  $effect(() => {
    if (store.accountMenuOpen) {
      tick().then(() => {
        const first = accMenuEl?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)');
        first?.focus();
      });
    }
  });

  function onAccountMenuKeyDown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    const items = Array.from(
      accMenuEl?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [],
    );
    if (items.length === 0) return;
    e.preventDefault();
    const curIdx = items.findIndex((el) => el === document.activeElement);
    let next = 0;
    if (e.key === 'ArrowDown') next = curIdx < 0 ? 0 : (curIdx + 1) % items.length;
    else if (e.key === 'ArrowUp') next = curIdx < 0 ? items.length - 1 : (curIdx - 1 + items.length) % items.length;
    else if (e.key === 'End') next = items.length - 1;
    items[next]?.focus();
  }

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
        onclick={() => store.stopReading()}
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
        <span>{store.accountLabel || store.accountLogin}</span>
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
    <div bind:this={accMenuEl} class="acc-menu" role="menu" aria-label="Account menu" tabindex="-1" onkeydown={onAccountMenuKeyDown}>
      <div class="acc-head">
        {store.accountLogin
          ? `Signed in as ${store.accountLogin}`
          : 'Antigravity CLI: not signed in'}
      </div>
      {#if store.accountProfiles.length > 0}
        <div class="acc-sec">PROFILES</div>
        {#each store.accountProfiles as prof (prof.id)}
          <button
            type="button"
            class="acc-row acc-prof"
            role="menuitem"
            disabled={store.accountBusy || !prof.hasCredential}
            onclick={() => (prof.active ? (store.accountMenuOpen = false) : store.switchAccount(prof.id))}
          >
            <span class="acc-mark" aria-hidden="true">{prof.active ? '✓' : ''}</span>
            <span class="acc-prof-main">
              <span class="acc-prof-lbl">{prof.label}</span>
              {#if prof.email && prof.email !== prof.label}
                <span class="acc-prof-email">{prof.email}</span>
              {/if}
            </span>
            {#if prof.lastQuota?.minPercentRemaining !== undefined}
              <span class="acc-prof-q" class:low={Boolean(prof.lastQuota.low)}>
                {prof.lastQuota.minPercentRemaining}%
              </span>
            {/if}
          </button>
        {/each}
        <div class="acc-sep" role="separator"></div>
      {/if}
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.signin')}>
        {store.accountLogin ? 'Add account…' : 'Sign in…'}
      </button>
      {#if store.accountLogin}
        <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.signout')}>
          Sign out
        </button>
      {/if}
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.manage')}>
        Manage accounts…
      </button>
      <button type="button" class="acc-row" role="menuitem" onclick={() => store.runCommand('account.secrets')}>
        Connector secrets…
      </button>
    </div>
  {/if}
</footer>

<style>
  .statusbar {
    position: relative;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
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
  .sb-left {
    flex: 0 1 auto;
    overflow: hidden;
  }
  .sb-centre {
    flex: 1 1 auto;
    justify-content: center;
    overflow: hidden;
  }
  .sb-right {
    flex: 0 0 auto;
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
    width: 260px;
    max-height: min(70vh, 460px);
    overflow-y: auto;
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
    color: var(--fg);
    text-align: left;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .acc-row:hover {
    background: var(--hover);
  }
  .acc-row:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .acc-sec {
    padding: 4px 12px 2px;
    font-size: 11px;
    font-weight: 700;
    color: var(--dim);
    letter-spacing: 0.04em;
  }
  .acc-sep {
    height: 1px;
    background: var(--line);
    margin: 4px 0;
  }
  .acc-mark {
    width: 12px;
    flex-shrink: 0;
    color: var(--acc);
    font-weight: 700;
  }
  .acc-prof-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .acc-prof-lbl {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .acc-prof-email {
    font-size: 11px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .acc-prof-q {
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--dim);
  }
  .acc-prof-q.low {
    color: var(--credits-low);
    font-weight: 700;
  }
</style>
