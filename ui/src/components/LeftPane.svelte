<script lang="ts">
  import { formatAge, type SessionInfo } from '../lib/model.ts';
  import { store } from '../lib/store.svelte.ts';
  import { isWorkTypeVisibleInMode } from '../lib/uimode.ts';
  import Icon from './Icon.svelte';

  interface Props {
    asRail?: boolean;
  }
  let { asRail = false }: Props = $props();

  let collapsed = $state<Record<string, boolean>>({});
  let totalAttention = $derived(
    store.pendingQuestions + store.pendingPermissions + store.failedCount + store.stalledCount,
  );

  let visibleWorkTypes = $derived(
    store.workTypes.filter((wt) => isWorkTypeVisibleInMode(store.uiMode, wt)),
  );

  let searchVal = $derived(store.leftMode === 'sessions' ? store.sessionsQuery : store.workQuery);

  // Partition sessions: Pinned > Live > Started here > History (SES-03..07)
  let partitioned = $derived.by(() => {
    const pinSet = new Set(store.pinnedSessions);
    const pinned: SessionInfo[] = [];
    const live: SessionInfo[] = [];
    const hosted: SessionInfo[] = [];
    const history: SessionInfo[] = [];

    for (const s of store.sessions) {
      if (pinSet.has(s.id)) {
        pinned.push(s);
      } else if (s.live || s.running) {
        live.push(s);
      } else if (s.source === 'harness' || store.sessionMeta[s.id]?.hosted) {
        hosted.push(s);
      } else {
        history.push(s);
      }
    }
    return { pinned, live, hosted, history };
  });

  function setSearch(val: string) {
    if (store.leftMode === 'sessions') {
      store.sessionsQuery = val;
      if (!val.trim()) store.searchHits = [];
      store.refreshSessions(val);
    } else {
      store.workQuery = val;
    }
  }

  function onSearchKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape' && searchVal.length > 0) {
      e.preventDefault();
      e.stopPropagation();
      setSearch('');
      return;
    }
    if (e.key === 'Enter' && store.leftMode === 'sessions' && searchVal.trim()) {
      e.preventDefault();
      store.searchConversations(searchVal);
    }
  }

  function toggleSec(id: string) {
    collapsed = { ...collapsed, [id]: !collapsed[id] };
  }

  function onModeKeyDown(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      store.setLeftMode(store.leftMode === 'sessions' ? 'work' : 'sessions');
    }
  }

  function openRailSection(mode: 'sessions' | 'work') {
    store.setLeftMode(mode);
    if (store.leftRail) store.toggleLeftPane();
  }
</script>

{#if asRail}
  <aside class="rail" data-pane="left" aria-label="Left pane rail">
    <button
      type="button"
      class="rail-btn"
      title="Expand the left pane (Ctrl+B)"
      aria-label="Expand the left pane"
      onclick={() => store.toggleLeftPane()}
    >
      <Icon name="navigation" size={16} />
    </button>
    <button
      type="button"
      class="rail-btn"
      title="Needs attention (Ctrl+J)"
      aria-label="Needs attention"
      onclick={() => (totalAttention > 0 ? store.runCommand('attention.open') : store.toggleLeftPane())}
    >
      <span aria-hidden="true">⚑</span>
      {#if totalAttention > 0}
        <span class="rail-badge">{totalAttention}</span>
      {/if}
    </button>

    <div class="rail-cap">Sessions</div>
    <div class="rail-grp" class:active={store.leftMode === 'sessions'}>
      <button type="button" class="rail-btn" title="Pinned" aria-label="Pinned" onclick={() => openRailSection('sessions')}>
        <Icon name="pin" size={16} />
      </button>
      <button type="button" class="rail-btn" title="Live" aria-label="Live" onclick={() => openRailSection('sessions')}>
        <Icon name="person" size={16} />
      </button>
      <button type="button" class="rail-btn" title="Started here" aria-label="Started here" onclick={() => openRailSection('sessions')}>
        <Icon name="bot" size={16} />
      </button>
      <button type="button" class="rail-btn" title="History" aria-label="History" onclick={() => openRailSection('sessions')}>
        <Icon name="history" size={16} />
      </button>
    </div>

    <div class="rail-cap">Work</div>
    <div class="rail-grp" class:active={store.leftMode === 'work'}>
      {#each visibleWorkTypes as wt}
        <button
          type="button"
          class="rail-btn"
          title={wt.health?.state === 'error' ? `${wt.label}: unavailable` : wt.label}
          aria-label={wt.label}
          onclick={() => openRailSection('work')}
        >
          <Icon name={wt.icon} size={16} fallbackKind={wt.kind} />
        </button>
      {/each}
    </div>
  </aside>
{:else}
  <aside class="left-pane" data-pane="left" aria-label="Sessions and Work">
    <!-- Needs attention (SES-01) -->
    <section class="attn-box" class:empty={totalAttention === 0} aria-label="Needs attention">
      <div class="attn-head">
        <span>⚑ Needs attention {totalAttention}</span>
        {#if totalAttention > 0}
          <span class="attn-hint">next Ctrl+J</span>
        {/if}
      </div>
    </section>

    <!-- Mode switch [Sessions | Work] + collapse to rail -->
    <div class="mode-bar">
      <div class="mode-seg" role="tablist" aria-label="Left pane mode" onkeydown={onModeKeyDown} tabindex="-1">
        <button
          type="button"
          role="tab"
          aria-selected={store.leftMode === 'sessions'}
          class:active={store.leftMode === 'sessions'}
          title="Sessions: Pinned, Live, Started here, History (remembered per window)"
          onclick={() => store.setLeftMode('sessions')}
        >
          <Icon name="chat" size={14} />
          <span>Sessions</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={store.leftMode === 'work'}
          class:active={store.leftMode === 'work'}
          title="Work: Git repos, My items and your work types"
          onclick={() => store.setLeftMode('work')}
        >
          <Icon name="briefcase" size={14} />
          <span>Work</span>
        </button>
      </div>
      <button
        type="button"
        class="rail-toggle"
        title="Collapse to a rail (Ctrl+B)"
        aria-label="Collapse the left pane to a rail"
        onclick={() => store.toggleLeftPane()}
      >
        <Icon name="panel_left" size={14} />
      </button>
    </div>

    <!-- Shared search box with clear × (SES-02, A11Y-06) -->
    <div class="search-wrap">
      <span class="search-ico"><Icon name="search" size={14} /></span>
      <input
        type="text"
        class="search-input"
        value={searchVal}
        placeholder={store.leftMode === 'sessions'
          ? 'Filter sessions… (Enter: search conversations)'
          : 'Filter work items…'}
        aria-label={store.leftMode === 'sessions' ? 'Filter sessions' : 'Filter work items'}
        oninput={(e) => setSearch((e.target as HTMLInputElement).value)}
        onkeydown={onSearchKeyDown}
      />
      {#if searchVal.length > 0}
        <button type="button" class="clear-btn" aria-label="Clear filter" onclick={() => setSearch('')}>
          <Icon name="dismiss" size={12} />
        </button>
      {/if}
    </div>

    <!-- Sections body -->
    <div class="pane-scroll">
      {#if store.leftMode === 'sessions'}
        <!-- Pinned -->
        {#if partitioned.pinned.length > 0 || store.sessionsQuery.trim()}
          <button type="button" class="sh" onclick={() => toggleSec('pinned')}>
            <Icon name={collapsed.pinned ? 'chevron_right' : 'chevron_down'} size={12} />
            <Icon name="pin" size={12} />
            <span class="sh-name">Pinned</span>
            <span class="sh-c">{partitioned.pinned.length}</span>
          </button>
          {#if !collapsed.pinned}
            {#each partitioned.pinned as s (s.id)}
              <div
                class="srow"
                class:selected={store.activeTabId === s.id}
                role="button"
                tabindex="0"
                title={`${s.id}${s.cwd ? ` · ${s.cwd}` : ''}`}
                onclick={() => store.openSession(s)}
                onkeydown={(e) => e.key === 'Enter' && store.openSession(s)}
              >
                <span class="sdot" class:working={s.running} class:live={s.live && !s.running}></span>
                <span class="stitle">{s.name}</span>
                <span class="sage">{formatAge(s.updatedAt)}</span>
                <button
                  type="button"
                  class="sact pinned"
                  aria-label="Unpin session"
                  onclick={(e) => {
                    e.stopPropagation();
                    store.togglePinSession(s.id);
                  }}
                >
                  <Icon name="pin" size={12} />
                </button>
              </div>
            {/each}
          {/if}
        {/if}

        <!-- Live -->
        <button type="button" class="sh" onclick={() => toggleSec('live')}>
          <Icon name={collapsed.live ? 'chevron_right' : 'chevron_down'} size={12} />
          <Icon name="person" size={12} />
          <span class="sh-name">Live</span>
          <span class="sh-c">{partitioned.live.length}</span>
        </button>
        {#if !collapsed.live}
          {#if partitioned.live.length === 0}
            <div class="empty-note">no live sessions</div>
          {:else}
            {#each partitioned.live as s (s.id)}
              <div
                class="srow"
                class:selected={store.activeTabId === s.id}
                role="button"
                tabindex="0"
                title={`${s.id}${s.cwd ? ` · ${s.cwd}` : ''}`}
                onclick={() => store.openSession(s)}
                onkeydown={(e) => e.key === 'Enter' && store.openSession(s)}
              >
                <span class="sdot working"></span>
                <span class="stitle">{s.name}</span>
                <span class="spil">Harness</span>
                <span class="sage">{formatAge(s.updatedAt)}</span>
              </div>
            {/each}
          {/if}
        {/if}

        <!-- Started here -->
        <button type="button" class="sh" onclick={() => toggleSec('hosted')}>
          <Icon name={collapsed.hosted ? 'chevron_right' : 'chevron_down'} size={12} />
          <Icon name="bot" size={12} />
          <span class="sh-name">Started here</span>
          <span class="sh-c">{partitioned.hosted.length}</span>
        </button>
        {#if !collapsed.hosted}
          {#each partitioned.hosted as s (s.id)}
            <div
              class="srow"
              class:selected={store.activeTabId === s.id}
              role="button"
              tabindex="0"
              title={`${s.id}${s.cwd ? ` · ${s.cwd}` : ''}`}
              onclick={() => store.openSession(s)}
              onkeydown={(e) => e.key === 'Enter' && store.openSession(s)}
            >
              <span class="sdot"></span>
              <span class="stitle">{s.name}</span>
              <span class="sage">{formatAge(s.updatedAt)}</span>
              <button
                type="button"
                class="sact"
                aria-label="Pin session"
                onclick={(e) => {
                  e.stopPropagation();
                  store.togglePinSession(s.id);
                }}
              >
                <Icon name="pin" size={12} />
              </button>
              <button
                type="button"
                class="sact"
                aria-label="Remove from Started here"
                onclick={(e) => {
                  e.stopPropagation();
                  store.removeFromStartedHere(s.id);
                }}
              >
                ×
              </button>
            </div>
          {/each}
        {/if}

        <!-- History -->
        <button type="button" class="sh" onclick={() => toggleSec('history')}>
          <Icon name={collapsed.history ? 'chevron_right' : 'chevron_down'} size={12} />
          <Icon name="history" size={12} />
          <span class="sh-name">History</span>
          <span class="sh-c">{partitioned.history.length}</span>
        </button>
        {#if !collapsed.history}
          {#each partitioned.history as s (s.id)}
            <div
              class="srow"
              class:selected={store.activeTabId === s.id}
              role="button"
              tabindex="0"
              title={`${s.id}${s.cwd ? ` · ${s.cwd}` : ''}`}
              onclick={() => store.openSession(s)}
              onkeydown={(e) => e.key === 'Enter' && store.openSession(s)}
            >
              <span class="sdot"></span>
              <span class="stitle">{s.name}</span>
              <span class="stag">CLI</span>
              <span class="sage">{formatAge(s.updatedAt)}</span>
              <button
                type="button"
                class="sact"
                aria-label="Pin session"
                onclick={(e) => {
                  e.stopPropagation();
                  store.togglePinSession(s.id);
                }}
              >
                <Icon name="pin" size={12} />
              </button>
            </div>
          {/each}
          {#if store.sessionsTotal > store.sessions.length}
            <button type="button" class="load-more" onclick={() => store.loadMoreSessions()}>
              Load 100 more…
            </button>
          {/if}
        {/if}

        <!-- Inline conversation search trigger & hits (SES-02, SES-12) -->
        {#if store.sessionsQuery.trim()}
          <button
            type="button"
            class="search-trigger"
            onclick={() => store.searchConversations(store.sessionsQuery)}
          >
            <span>⌕ Search conversations for '{store.sessionsQuery.trim()}'</span>
            <kbd>Enter</kbd>
          </button>
          {#if store.searchingConversations}
            <div class="empty-note">Searching transcripts…</div>
          {:else if store.searchHits.length > 0}
            <div class="hits-box">
              {#each store.searchHits as hit (hit.id)}
                <button
                  type="button"
                  class="hit-row"
                  onclick={() => store.openSession({ id: hit.id, name: hit.name })}
                >
                  <div class="hit-title">{hit.name}</div>
                  {#if hit.matches[0]}
                    <div class="hit-snip">{hit.matches[0].snippet}</div>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        {/if}
      {:else}
        {#each visibleWorkTypes as wt}
          <div class="sh">
            <Icon name={wt.icon} size={12} fallbackKind={wt.kind} />
            <span class="sh-name">{wt.label}</span>
            <span class="sh-c">0</span>
          </div>
        {/each}
        <div class="work-empty">
          <p>No custom work types yet. Add one in Settings ▸ Connectors or import a profile.</p>
          <div class="work-empty-btns">
            <button type="button" class="mini-btn" onclick={() => store.runCommand('file.add_work_type')}>
              Add work type…
            </button>
            <button type="button" class="mini-btn" onclick={() => store.runCommand('file.profile_import')}>
              Import profile…
            </button>
          </div>
        </div>
      {/if}
    </div>
  </aside>
{/if}

<style>
  .left-pane {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg2);
    border-right: 1px solid var(--line);
    overflow: hidden;
  }
  :global(html[data-theme="light"]) .left-pane {
    background: var(--panel);
  }
  .attn-box {
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .attn-box.empty {
    background: var(--bg2);
    color: var(--dim);
  }
  .attn-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    font-weight: 600;
  }
  .attn-box.empty .attn-head {
    font-weight: 400;
  }
  .attn-hint {
    font-size: 11px;
    color: var(--dim);
    font-weight: 400;
  }
  .mode-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
  }
  .mode-seg {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .mode-seg button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 4px 6px;
    border: 0;
    background: var(--panel);
    color: var(--fg);
    cursor: pointer;
    font-size: 12px;
  }
  .mode-seg button.active {
    background: var(--sel);
    font-weight: 600;
  }
  :global(html[data-theme="hc"]) .mode-seg button.active {
    color: var(--selection-text);
    outline: 2px solid var(--selection-border);
  }
  .rail-toggle {
    width: 26px;
    height: 26px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rail-toggle:hover {
    background: var(--hover);
  }
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
  }
  .search-ico {
    position: absolute;
    left: 14px;
    color: var(--dim);
    pointer-events: none;
    display: inline-flex;
  }
  .search-input {
    width: 100%;
    padding: 4px 24px 4px 24px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 12px;
  }
  .clear-btn {
    position: absolute;
    right: 12px;
    border: 0;
    background: transparent;
    cursor: pointer;
    padding: 2px;
    display: inline-flex;
    color: var(--dim);
  }
  .pane-scroll {
    flex: 1;
    overflow-y: auto;
  }
  .sh {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: transparent;
    color: var(--fg);
    text-align: left;
    cursor: pointer;
    font-size: 12px;
    font-weight: 600;
  }
  :global(html[data-theme="classic"]) .sh {
    background: var(--sh-bg);
    box-shadow: inset 0 1px 0 var(--sh-top-line);
  }
  :global(html[data-theme="dark"]) .sh {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.4px;
    color: var(--dim);
  }
  .sh-name {
    flex: 1;
  }
  .sh-c {
    color: var(--dim);
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .srow {
    height: var(--row);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px 0 18px;
    cursor: pointer;
    font-size: var(--fs);
  }
  .srow:hover {
    background: var(--hover);
  }
  .srow.selected {
    background: color-mix(in srgb, var(--acc) 22%, var(--bg));
    box-shadow: inset 3px 0 0 var(--acc);
    font-weight: 600;
  }
  :global(html[data-theme="dark"]) .srow.selected {
    background: color-mix(in srgb, var(--acc) 30%, var(--bg));
  }
  :global(html[data-theme="hc"]) .srow.selected {
    background: var(--surface);
    color: var(--selection-text);
    outline: 2px solid var(--selection-border);
  }
  .sdot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--dim);
    flex-shrink: 0;
  }
  .sdot.live {
    background: var(--live);
    box-shadow: 0 0 5px var(--live);
  }
  .sdot.working {
    background: var(--ok);
    animation: workglow 1.6s ease-in-out infinite;
  }
  .stitle {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stag,
  .spil {
    padding: 0 4px;
    border-radius: 3px;
    border: 1px solid var(--line);
    font-size: 11px;
    color: var(--dim);
  }
  .sage {
    font-size: 11px;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .sact {
    border: 0;
    background: transparent;
    padding: 1px 3px;
    cursor: pointer;
    opacity: 0;
    display: inline-flex;
  }
  .srow:hover .sact,
  .sact.pinned {
    opacity: 1;
  }
  .load-more,
  .search-trigger {
    width: 100%;
    padding: 6px 12px;
    border: 0;
    border-top: 1px solid var(--line);
    background: transparent;
    color: var(--acc);
    text-align: left;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
  }
  .load-more:hover,
  .search-trigger:hover {
    background: var(--hover);
  }
  .hits-box {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--line);
  }
  .hit-row {
    border: 0;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    text-align: left;
    padding: 6px 10px;
    cursor: pointer;
  }
  .hit-row:hover {
    background: var(--hover);
  }
  .hit-title {
    font-weight: 600;
    font-size: 11.5px;
  }
  .hit-snip {
    font-size: 11px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty-note {
    padding: 6px 18px;
    color: var(--dim);
    font-style: italic;
    font-size: 11.5px;
  }
  .work-empty {
    padding: 12px 10px;
    color: var(--dim);
    font-size: 11.5px;
  }
  .work-empty p {
    margin: 0 0 8px;
  }
  .work-empty-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .mini-btn {
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
  }
  .mini-btn:hover {
    background: var(--hover);
  }
  .rail {
    width: 40px;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px 2px;
    background: var(--bg2);
    border-right: 1px solid var(--line);
    flex-shrink: 0;
  }
  .rail-cap {
    font-size: 11px;
    color: var(--dim);
    margin-top: 6px;
    max-width: 38px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rail-grp {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 2px 0;
  }
  .rail-grp.active {
    background: var(--sel);
    box-shadow: inset 3px 0 0 var(--acc);
  }
  .rail-btn {
    position: relative;
    width: 30px;
    height: 28px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rail-btn:hover {
    background: var(--hover);
  }
  .rail-badge {
    position: absolute;
    top: 1px;
    right: 1px;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    border-radius: 9px;
    background: var(--count-badge-bg);
    color: var(--count-badge-fg);
    font-size: 11px;
    font-weight: 700;
    line-height: 14px;
  }
</style>
