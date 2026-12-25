<script lang="ts">
  import { formatAge, type SessionInfo } from '../lib/model.ts';
  import { store } from '../lib/store.svelte.ts';
  import { isWorkTypeVisibleInMode } from '../lib/uimode.ts';
  import { errorHeaderTag } from '../lib/work.ts';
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

  let sectionCustomTypes = $derived(
    visibleWorkTypes.filter((wt) => !wt.builtin && wt.placement !== 'myItems'),
  );

  let myItemsCustomTypes = $derived(
    store.workTypes.filter((wt) => !wt.builtin && wt.placement === 'myItems'),
  );

  function matchesWorkQuery(text: string): boolean {
    const q = store.workQuery.trim().toLowerCase();
    return !q || text.toLowerCase().includes(q);
  }

  function startDraftInRepo(repo: { name: string; path: string }) {
    store.openNewDraft();
    const id = store.activeTabId;
    if (id && store.draftSettings[id]) {
      store.draftSettings = {
        ...store.draftSettings,
        [id]: { ...store.draftSettings[id], cwd: repo.path, name: repo.name, nameEdited: true },
      };
    }
  }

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

  function onPaneListKeyDown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    const container = e.currentTarget as HTMLElement;
    const items = Array.from(container.querySelectorAll<HTMLElement>('.srow, .wrow[tabindex="0"], .hit-row'));
    if (items.length === 0) return;
    const active = document.activeElement as HTMLElement | null;
    const curIdx = active ? items.findIndex((el) => el === active || el.contains(active)) : -1;
    if (curIdx === -1 && e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    let next = 0;
    if (e.key === 'ArrowDown') next = curIdx < 0 ? 0 : Math.min(items.length - 1, curIdx + 1);
    else if (e.key === 'ArrowUp') next = curIdx < 0 ? items.length - 1 : Math.max(0, curIdx - 1);
    else if (e.key === 'End') next = items.length - 1;
    items[next]?.focus();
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
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="pane-scroll" onkeydown={onPaneListKeyDown}>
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
              <span
                class="stag"
                class:app={s.source === 'app'}
                title={s.source === 'app'
                  ? 'Antigravity Desktop App session (read-only)'
                  : 'Antigravity CLI session'}
              >
                {s.source === 'app' ? 'App' : 'CLI'}
              </span>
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
        <!-- Work Mode (WRK-01..09, GIT-01, MYI-01..07, CL-05..08) -->
        <!-- 1. Git repos (GIT-01) -->
        <div class="sh-row">
          <button type="button" class="sh" onclick={() => toggleSec('work-repos')}>
            <Icon name={collapsed['work-repos'] ? 'chevron_right' : 'chevron_down'} size={12} />
            <Icon name="branch" size={12} />
            <span class="sh-name">Git repos</span>
            <span class="sh-c">{store.gitRepos.length}</span>
          </button>
          <button
            type="button"
            class="sh-act"
            title="Refresh Git repos"
            aria-label="Refresh Git repos"
            onclick={() => store.refreshGitRepos()}
          >
            ↻
          </button>
        </div>
        {#if !collapsed['work-repos']}
          {#if store.gitRepos.length === 0}
            <div class="empty-note">no Git repositories found</div>
          {:else}
            {#each store.gitRepos.filter((r) => matchesWorkQuery(`${r.name} ${r.branch} ${r.path}`)) as repo (repo.id)}
              <div
                class="wrow"
                role="button"
                tabindex="0"
                title={repo.path}
                onclick={() =>
                  store.openArtifact({
                    kind: 'repo',
                    label: repo.name,
                    value: repo.path,
                    origin: 'work',
                  })}
                onkeydown={(e) =>
                  e.key === 'Enter' &&
                  store.openArtifact({
                    kind: 'repo',
                    label: repo.name,
                    value: repo.path,
                    origin: 'work',
                  })}
              >
                <div class="wrow-main">
                  <span class="wtitle">{repo.name}</span>
                  <span class="wsub">{repo.branch}{repo.dirty > 0 ? ` · ${repo.dirty} changed` : ''}</span>
                </div>
                <button
                  type="button"
                  class="wact"
                  title="Start session in this repository"
                  aria-label="Start session in repository"
                  onclick={(e) => {
                    e.stopPropagation();
                    startDraftInRepo(repo);
                  }}
                >
                  ▶
                </button>
              </div>
            {/each}
          {/if}
        {/if}

        <!-- 2. My items (MYI-01..07 + CL-08) -->
        {#if store.uiMode === 'power' || store.myItems.length > 0 || myItemsCustomTypes.length > 0}
          <div class="sh-row">
            <button type="button" class="sh" onclick={() => toggleSec('work-myitems')}>
              <Icon name={collapsed['work-myitems'] ? 'chevron_right' : 'chevron_down'} size={12} />
              <Icon name="bookmark" size={12} />
              <span class="sh-name">My items</span>
              <span class="sh-c">{store.myItems.length}</span>
            </button>
            <button
              type="button"
              class="sh-act"
              title="Add to My items"
              aria-label="Add to My items"
              onclick={() => store.addMyItemPrompt()}
            >
              +
            </button>
          </div>
          {#if !collapsed['work-myitems']}
            {#if store.myItems.length === 0 && myItemsCustomTypes.length === 0}
              <div class="empty-note">no saved items yet</div>
            {/if}
            {#each store.myItems.filter((it) => matchesWorkQuery(`${it.title} ${it.target} ${it.note ?? ''}`)) as it (it.id)}
              <div class="wrow">
                <div class="wrow-main">
                  <span class="wtitle">{it.title}</span>
                  {#if it.note || it.target}
                    <span class="wsub">{it.note || it.target}</span>
                  {/if}
                </div>
                <button
                  type="button"
                  class="wact"
                  title="Start session on item"
                  aria-label="Start session on My item"
                  onclick={() =>
                    store.startSessionOnWorkItem('other', 'My items', {
                      id: it.id,
                      title: it.title,
                      url: /^https?:\/\//i.test(it.target) ? it.target : undefined,
                      fields: it as unknown as Record<string, unknown>,
                    })}
                >
                  ▶
                </button>
                <button
                  type="button"
                  class="wact"
                  title="Remove from My items"
                  aria-label="Remove from My items"
                  onclick={() => store.removeMyItem(it.id)}
                >
                  ×
                </button>
              </div>
            {/each}
            {#each myItemsCustomTypes as mwt (mwt.id)}
              {@const mst = store.workSections[mwt.id]}
              <div class="myitems-sub">
                <span class="dim">{mwt.label}</span>
                <button
                  type="button"
                  class="sh-act"
                  title="Refresh {mwt.label}"
                  onclick={() => store.refreshWorkSection(mwt.id, true)}
                >
                  ↻
                </button>
              </div>
              {#each (mst?.rows ?? []).filter((r) => matchesWorkQuery(`${r.id} ${r.title}`)) as row (row.id)}
                <div class="wrow" class:dimmed={Boolean(mst?.error)}>
                  <div class="wrow-main">
                    <span class="wtitle">{row.title}</span>
                    <span class="wsub">{row.id}</span>
                  </div>
                  <button
                    type="button"
                    class="wact"
                    title="Start session on {row.id}"
                    onclick={() => store.startSessionOnWorkItem(mwt.id, mwt.label, row)}
                  >
                    ▶
                  </button>
                </div>
              {/each}
            {/each}
          {/if}
        {/if}

        <!-- 3. Configured custom Work types (WRK-01..09, CL-05..07) -->
        {#each sectionCustomTypes as wt (wt.id)}
          {@const st = store.workSections[wt.id]}
          {@const rows = (st?.rows ?? []).filter((r) => matchesWorkQuery(`${r.id} ${r.title}`))}
          <div class="sh-row">
            <button type="button" class="sh" onclick={() => toggleSec(`wt-${wt.id}`)}>
              <Icon name={collapsed[`wt-${wt.id}`] ? 'chevron_right' : 'chevron_down'} size={12} />
              <Icon name={wt.icon} size={12} fallbackKind={wt.kind} />
              <span class="sh-name">{wt.label}</span>
              {#if st?.stillReadingFlash}
                <span class="wtag">still reading…</span>
              {:else if st?.reading}
                <span class="wtag">reading…</span>
              {:else if st?.error}
                <span class="wtag err">{errorHeaderTag(st.error.code)}</span>
              {:else}
                <span class="sh-c">{rows.length}</span>
              {/if}
            </button>
            <button
              type="button"
              class="sh-act"
              title="Refresh {wt.label}"
              aria-label="Refresh {wt.label}"
              onclick={() => store.refreshWorkSection(wt.id, true)}
            >
              ↻
            </button>
          </div>
          {#if !collapsed[`wt-${wt.id}`]}
            {#if st?.error}
              <div class="werr-bar">
                <span class="werr-msg">{st.error.message}</span>
                <button
                  type="button"
                  class="mini-btn"
                  onclick={() => store.refreshWorkSection(wt.id, true)}
                >
                  Retry
                </button>
              </div>
            {/if}
            {#if rows.length === 0 && !st?.reading}
              <div class="empty-note">
                {wt.needsReview ? 'needs review in Connectors' : 'no items yet'}
              </div>
            {:else}
              {#each rows as row (row.id)}
                {@const isTriaged = Boolean(store.triageEntries[`${wt.id}/${row.id}`])}
                {@const isUnread = wt.kind === 'email' && Boolean((row.fields as Record<string, unknown> | undefined)?.unread)}
                <div
                  class="wrow"
                  class:dimmed={Boolean(st?.error) || isTriaged}
                  class:unread={isUnread}
                  role="button"
                  tabindex="0"
                  title={row.url || row.id}
                  onclick={() => store.openWorkItem(wt, row)}
                  onkeydown={(e) => e.key === 'Enter' && store.openWorkItem(wt, row)}
                >
                  <div class="wrow-main">
                    <span class="wtitle">{row.title}</span>
                    <span class="wsub">
                      {row.id}{#if row.columns && row.columns.length > 0} · {row.columns.map((c) => c[1]).join(' · ')}{/if}
                    </span>
                  </div>
                  <button
                    type="button"
                    class="wact"
                    title="Start session on {row.id}"
                    aria-label="Start session on {row.title}"
                    onclick={(e) => {
                      e.stopPropagation();
                      store.startSessionOnWorkItem(wt.id, wt.label, row);
                    }}
                  >
                    ▶
                  </button>
                  <button
                    type="button"
                    class="wact"
                    title="Pin to My items"
                    aria-label="Pin {row.title} to My items"
                    onclick={(e) => {
                      e.stopPropagation();
                      store.pinWorkItemToMyItems(wt.label, row);
                    }}
                  >
                    ＋
                  </button>
                </div>
              {/each}
            {/if}
          {/if}
        {/each}

        <div class="work-empty">
          {#if sectionCustomTypes.length === 0 && myItemsCustomTypes.length === 0}
            <p>No custom work types yet. Add one in Connectors or import a profile.</p>
          {/if}
          <div class="work-empty-btns">
            <button type="button" class="mini-btn" onclick={() => store.runCommand('file.add_work_type')}>
              Manage connectors…
            </button>
            <button type="button" class="mini-btn" onclick={() => store.runCommand('work.add_item')}>
              + My item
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
  .stag.app {
    border-color: var(--accent, var(--line));
    color: var(--accent, var(--dim));
  }
  .sage {
    font-size: 11px;
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .sact {
    border: 0;
    background: transparent;
    min-width: 20px;
    min-height: 20px;
    padding: 2px;
    cursor: pointer;
    opacity: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
  .sh-row {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 6px;
  }
  .sh-row .sh {
    flex: 1;
    min-width: 0;
  }
  .sh-act {
    border: 0;
    background: transparent;
    color: var(--dim);
    font-size: 12px;
    padding: 2px 5px;
    cursor: pointer;
    border-radius: 3px;
  }
  .sh-act:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .wtag {
    margin-left: auto;
    font-size: 11px;
    color: var(--dim);
    white-space: nowrap;
  }
  .wtag.err {
    color: var(--danger-text);
  }
  .werr-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 10px;
    font-size: 11.5px;
    color: var(--danger-text);
    background: var(--panel);
    border-bottom: 1px solid var(--line);
  }
  .werr-msg {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .wrow {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 5px 8px 5px 14px;
    cursor: pointer;
    border-bottom: 1px solid var(--line);
  }
  .wrow:hover {
    background: var(--hover);
  }
  .wrow.dimmed {
    opacity: 0.55;
  }
  .wrow.unread .wtitle {
    font-weight: 700;
  }
  .wrow-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .wtitle {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .wsub {
    font-size: 11px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .wact {
    border: 0;
    background: transparent;
    color: var(--dim);
    font-size: 11.5px;
    padding: 2px 5px;
    cursor: pointer;
    border-radius: 3px;
    flex-shrink: 0;
  }
  .wact:hover {
    background: var(--sel);
    color: var(--fg);
  }
  .myitems-sub {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 10px 2px 16px;
    font-size: 11px;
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
