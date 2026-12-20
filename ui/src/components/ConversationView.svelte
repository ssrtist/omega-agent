<script lang="ts">
  import { tick } from 'svelte';
  import { formatCacheChip } from '../lib/guidance.ts';
  import { renderMarkdown } from '../lib/md.ts';
  import { foldEvents, type ShellBlock } from '../lib/model.ts';
  import { store } from '../lib/store.svelte.ts';
  import { buildResumeWorkPrompt, deriveSubagents } from '../lib/subagents.ts';
  import type { WorkspaceTab } from '../lib/tabs.ts';
  import Icon from './Icon.svelte';

  interface Props {
    tab: WorkspaceTab;
    onInsertIntoPrompt?: (text: string) => void;
  }

  let { tab, onInsertIntoPrompt }: Props = $props();

  let scrollEl: HTMLDivElement | undefined = $state();
  let contentEl: HTMLDivElement | undefined = $state();
  let findInputEl: HTMLInputElement | undefined = $state();
  let stickToBottom = $state(true);
  let scrollGuardGen = 0;
  let scrollGuardActive = false;
  let subPanelOpen = $state(false);

  $effect(() => {
    if (store.findOpen) {
      tick().then(() => {
        findInputEl?.focus();
        findInputEl?.select();
      });
    }
  });

  let conv = $derived(store.conversations[tab.id]);
  let meta = $derived(store.sessionMeta[tab.id]);
  let blocks = $derived<ShellBlock[]>(store.shellBlocks[tab.id] ?? []);
  let items = $derived(
    conv ? foldEvents(conv.events, conv.streamingDelta, Boolean(tab.running)) : [],
  );
  let subagents = $derived(conv ? deriveSubagents(conv.events, Boolean(tab.running)) : []);
  let subRunning = $derived(subagents.filter((s) => s.status === 'running').length);
  let subDone = $derived(subagents.filter((s) => s.status === 'done').length);
  let subFailed = $derived(subagents.filter((s) => s.status === 'failed').length);
  let inboxCount = $derived((store.inboxMessages[tab.id] ?? []).length);
  let tabRelays = $derived(store.relays.filter((r) => r.sid === tab.id));
  let isWarmAcp = $derived(store.acpWarmIds.includes(tab.id));
  let ctxInfo = $derived(store.contextMap[tab.id]);
  let cacheNowMs = $state(Date.now());
  $effect(() => {
    const exp = ctxInfo?.cacheExpiresAt ?? 0;
    if (tab.running || !exp || exp <= Date.now()) return;
    cacheNowMs = Date.now();
    const timer = setInterval(() => {
      cacheNowMs = Date.now();
      if (cacheNowMs >= exp) clearInterval(timer);
    }, 1000);
    return () => clearInterval(timer);
  });
  let cacheChip = $derived(
    formatCacheChip(ctxInfo, Boolean(tab.running), Boolean(store.getActiveAsk(tab.id)), cacheNowMs),
  );
  let ctxTooltip = $derived.by(() => {
    if (!ctxInfo) return '';
    const lines = [
      `Context: ${ctxInfo.tokens.toLocaleString()} / ${ctxInfo.limit.toLocaleString()} tokens (${ctxInfo.pct}%)${ctxInfo.measured ? '' : ' (estimate)'}`,
      `Model: ${ctxInfo.model}`,
    ];
    if (ctxInfo.largestTools.length > 0) {
      lines.push('Largest tool results:');
      for (const t of ctxInfo.largestTools) {
        lines.push(`- ${t.tool}: ${Math.round(t.size / 1024)} KB (turn ${t.turn})`);
      }
    }
    return lines.join('\n');
  });

  async function onLoadEarlier() {
    const prevHeight = scrollEl?.scrollHeight ?? 0;
    const prevTop = scrollEl?.scrollTop ?? 0;
    await store.loadEarlierEvents(tab.id);
    await tick();
    if (scrollEl) {
      scrollEl.scrollTop = prevTop + (scrollEl.scrollHeight - prevHeight);
    }
  }

  let matchCount = $derived.by(() => {
    const q = store.findQuery.trim().toLowerCase();
    if (!store.findOpen || !q) return 0;
    let total = 0;
    for (const it of items) {
      if (it.kind === 'user' || it.kind === 'assistant') {
        const hay = it.content.toLowerCase();
        let idx = hay.indexOf(q);
        while (idx !== -1) {
          total += 1;
          idx = hay.indexOf(q, idx + q.length);
        }
      }
    }
    return total;
  });

  function onScroll() {
    if (!scrollEl || scrollGuardActive) return;
    const dist = scrollEl.scrollHeight - scrollEl.scrollTop - scrollEl.clientHeight;
    stickToBottom = dist < 96;
    store.tabScrollState[tab.id] = {
      scrollTop: scrollEl.scrollTop,
      stickToBottom,
    };
  }

  function runProgrammaticScroll(tid: string, apply: () => void) {
    if (!scrollEl) return;
    const gen = ++scrollGuardGen;
    scrollGuardActive = true;
    apply();
    requestAnimationFrame(() => {
      if (scrollEl && tab.id === tid && scrollGuardGen === gen) {
        apply();
      }
      requestAnimationFrame(() => {
        if (scrollGuardGen === gen) {
          scrollGuardActive = false;
        }
      });
    });
  }

  function pinToBottom(tid: string) {
    if (!scrollEl) return;
    stickToBottom = true;
    store.tabScrollState[tid] = {
      scrollTop: scrollEl.scrollHeight,
      stickToBottom: true,
    };
    runProgrammaticScroll(tid, () => {
      if (scrollEl && tab.id === tid && stickToBottom) {
        scrollEl.scrollTop = scrollEl.scrollHeight;
      }
    });
  }

  function applyTabScroll(tid: string) {
    if (!scrollEl) return;
    const saved = store.tabScrollState[tid];
    const shouldStick = saved ? saved.stickToBottom : true;
    stickToBottom = shouldStick;
    runProgrammaticScroll(tid, () => {
      if (!scrollEl || tab.id !== tid) return;
      const curSaved = store.tabScrollState[tid];
      if (!curSaved || curSaved.stickToBottom) {
        scrollEl.scrollTop = scrollEl.scrollHeight;
      } else {
        scrollEl.scrollTop = curSaved.scrollTop;
      }
    });
  }

  $effect(() => {
    // Restore per-tab scroll position on tab switch (never let reused scrollEl clamp to top)
    const tid = tab.id;
    const saved = store.tabScrollState[tid];
    stickToBottom = saved ? saved.stickToBottom : true;
    scrollGuardGen += 1;
    scrollGuardActive = true;
    tick().then(() => {
      if (tab.id !== tid) return;
      applyTabScroll(tid);
    });
  });

  // Re-pin to bottom whenever the user explicitly submits a new prompt in this tab
  let lastHandledScrollBottomSeq = 0;
  $effect(() => {
    const seq = store.scrollBottomSeq;
    if (seq === lastHandledScrollBottomSeq) return;
    lastHandledScrollBottomSeq = seq;
    const tid = tab.id;
    if (store.scrollBottomTabId !== tid) return;
    stickToBottom = true;
    tick().then(() => {
      if (scrollEl && tab.id === tid) {
        pinToBottom(tid);
      }
    });
  });

  $effect(() => {
    // Auto-stick to bottom when items, streaming deltas, tool steps, or turn status change
    const tid = tab.id;
    const _len = items.length;
    const _evLen = conv?.events?.length ?? 0;
    const _delta = conv?.streamingDelta?.length ?? 0;
    const _blk = blocks.length;
    const _running = Boolean(tab.running);
    const _err = Boolean(conv?.error);
    const last = items.length > 0 ? items[items.length - 1] : null;
    const _lastSig = !last
      ? ''
      : last.kind === 'steps'
        ? `${last.id}:${last.tools.length}:${last.tools.filter((t) => !t.pending).length}:${last.running}`
        : last.kind === 'note'
          ? `${last.id}:${last.text.length}`
          : last.kind === 'assistant'
            ? `${last.id}:${last.content.length}:${last.streaming ? 1 : 0}`
            : `${last.id}:${last.content.length}`;
    void _len;
    void _evLen;
    void _delta;
    void _blk;
    void _running;
    void _err;
    void _lastSig;
    if (stickToBottom && scrollEl) {
      tick().then(() => {
        if (scrollEl && tab.id === tid && stickToBottom) {
          pinToBottom(tid);
        }
      });
    }
  });

  $effect(() => {
    // Keep pinned to bottom across Markdown reflow, content-visibility layout, and composer resizes
    const scroller = scrollEl;
    const inner = contentEl;
    const tid = tab.id;
    if (!scroller || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      if (stickToBottom && scrollEl && tab.id === tid) {
        pinToBottom(tid);
      }
    });
    ro.observe(scroller);
    if (inner) ro.observe(inner);
    return () => ro.disconnect();
  });

  function onBodyClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const btn = target?.closest<HTMLButtonElement>('[data-copy-code="1"]');
    if (btn) {
      const code = btn.closest('.code-wrap')?.querySelector('pre code')?.textContent ?? '';
      navigator.clipboard?.writeText(code).catch(() => {});
      store.showToast('Code copied.', 'ok');
      return;
    }
    // LNK-01..05: Intercept every anchor click in conversation Markdown (never navigate app window)
    const link = target?.closest<HTMLAnchorElement>('a[href]');
    if (link) {
      e.preventDefault();
      const href = link.getAttribute('href') ?? '';
      const label = link.textContent?.trim() || undefined;
      store.openLink(href, label, meta?.cwd || store.workspace, tab.id);
    }
  }

  function onBodyContextMenu(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const link = target?.closest<HTMLAnchorElement>('a[href]');
    if (link) {
      const href = link.getAttribute('href') ?? '';
      const label = link.textContent?.trim() || undefined;
      store.openLinkContextMenu(e, href, label, meta?.cwd || store.workspace, tab.id);
    }
  }

  function copyText(text: string) {
    navigator.clipboard?.writeText(text).catch(() => {});
    store.showToast('Copied to clipboard.', 'ok');
  }
</script>

<div class="conv-wrap">
  <!-- Session header (CNV-01; not shown for drafts) -->
  {#if tab.kind === 'session'}
    <header class="convhead">
      <div class="ch-left">
        <div class="ch-line1">
          <span class="ch-title">{tab.title}</span>
          {#if tab.running}
            <span class="ch-state">Working…</span>
          {/if}
        </div>
        <div class="ch-line2 mono">
          <span>{tab.id.slice(0, 8)}…</span>
          {#if meta?.cwd}
            <span> · {meta.cwd}</span>
          {/if}
        </div>
      </div>

      <div class="ch-right">
        <span class="ch-pill" class:warn={(meta?.policy ?? store.selectedPolicy) === 'allow-all'}>
          {(meta?.policy ?? store.selectedPolicy) === 'allow-all'
            ? 'Allow all'
            : (meta?.policy ?? store.selectedPolicy) === 'scoped'
              ? 'Scoped'
              : 'Read only'}
        </span>
        {#if store.uiMode === 'power'}
          <span class="ch-pill" class:warm={isWarmAcp}>
            {(meta?.engine ?? store.activeSessionEngine[tab.id]) === 'acp' ? '⚡ ACP' : '◷ Stream'}
          </span>
          {#if ctxInfo && ctxInfo.tokens > 0}
            <span
              class="ch-pill"
              class:warn={ctxInfo.level === 'amber'}
              class:danger={ctxInfo.level === 'red'}
              title={ctxTooltip}
            >
              ◔ {ctxInfo.pct}%
            </span>
          {/if}
          {#if cacheChip}
            <span
              class="ch-pill"
              class:warm={cacheChip.state === 'warm' || cacheChip.state === 'active'}
              title={ctxInfo ? `Cache TTL ${ctxInfo.cacheTtlSec}s · ${ctxInfo.cacheReadTokens.toLocaleString()} cached tokens · ${ctxInfo.coldRewrites} cold rewrites` : 'Prompt cache'}
            >
              {cacheChip.label}
            </span>
          {/if}
        {/if}
        {#if subagents.length > 0}
          <button
            type="button"
            class="ch-btn sub-chip"
            class:has-fail={subFailed > 0}
            onclick={() => (subPanelOpen = !subPanelOpen)}
          >
            {#if store.uiMode === 'simple'}
              {subagents.length} {subagents.length === 1 ? 'helper' : 'helpers'}
            {:else}
              Sub-agents {subRunning} running · {subDone} done{subFailed > 0 ? ` · ${subFailed} failed` : ''}
            {/if}
            {#if inboxCount > 0}
              <span class="inb-badge">{inboxCount}</span>
            {/if}
          </button>
        {/if}
        {#each tabRelays as rel (rel.relay)}
          {#if store.uiMode === 'power' || rel.state === 'exited' || rel.state === 'stalled'}
            <span class="rel-pill" class:done={rel.state === 'finished'} class:bad={rel.state === 'exited'} class:warn={rel.state === 'stalled'}>
              <button type="button" class="rel-open" onclick={() => store.openSession({ id: rel.relay, name: rel.name })}>
                {rel.name} · {rel.state}
              </button>
              {#if rel.state === 'exited'}
                <button type="button" class="rel-mini" onclick={() => store.resumeRelay(rel.relay, meta?.cwd)}>
                  Resume
                </button>
              {/if}
              {#if rel.state === 'finished' || rel.state === 'exited'}
                <button type="button" class="rel-mini" aria-label="Dismiss relay" onclick={() => store.dismissRelay(rel.relay)}>
                  ×
                </button>
              {/if}
            </span>
          {/if}
        {/each}
        {#if tab.running}
          <button
            type="button"
            class="ch-btn danger"
            title="Stop the running turn"
            onclick={() => store.stopTurn(tab.id)}
          >
            ■ Stop
          </button>
        {/if}
        <button
          type="button"
          class="ch-btn"
          title="Open Steps tab"
          onclick={() => store.toggleRightPane('steps')}
        >
          Live steps
        </button>
        {#if tab.kind === 'session'}
          <button
            type="button"
            class="ch-btn"
            title="Close warm ACP host and resume this session in an integrated agy terminal TUI"
            disabled={Boolean(tab.running)}
            onclick={() => store.resumeInTui(tab.id)}
          >
            Resume in TUI
          </button>
        {/if}
      </div>
    </header>
    {#if subPanelOpen && subagents.length > 0}
      <div class="sub-panel" role="region" aria-label="Sub-agents">
        {#each subagents as sub (sub.id)}
          <div class="sub-row" class:fail={sub.status === 'failed'}>
            <div class="sub-main">
              <strong>{sub.name}</strong>
              <span class="sub-st">{sub.status === 'failed' ? 'failed ✗' : sub.status}</span>
              {#if sub.error}
                <span class="sub-err">{sub.error}</span>
              {/if}
            </div>
            <div class="sub-acts">
              {#if sub.status === 'running'}
                <button
                  type="button"
                  class="act-btn"
                  onclick={() =>
                    store.postToInbox(
                      tab.id,
                      `st-${sub.id.slice(0, 8)}`,
                      `@${sub.name} Give a brief status update on your progress.`,
                      true,
                    )}
                >
                  Ask for status
                </button>
                <button
                  type="button"
                  class="act-btn danger"
                  onclick={() =>
                    store.postToInbox(
                      tab.id,
                      `stop-${sub.id.slice(0, 8)}`,
                      `@${sub.name} Wrap up and stop now, reporting what you have done so far.`,
                      true,
                    )}
                >
                  Ask to stop
                </button>
              {:else if sub.status === 'failed' && onInsertIntoPrompt}
                <button
                  type="button"
                  class="act-btn primary"
                  onclick={() => {
                    onInsertIntoPrompt(buildResumeWorkPrompt(sub));
                    subPanelOpen = false;
                  }}
                >
                  Resume work…
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {/if}

  <!-- Find bar (Ctrl+F, CNV-13) -->
  {#if store.findOpen}
    <div class="findbar" role="search" aria-label="Find in conversation">
      <input
        bind:this={findInputEl}
        type="text"
        bind:value={store.findQuery}
        placeholder="Find in conversation…"
        aria-label="Find in conversation"
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault();
            store.findOpen = false;
            store.findQuery = '';
          }
        }}
      />
      <span class="find-count">
        {#if store.findQuery.trim()}
          {matchCount === 1 ? '1 match' : matchCount > 1 ? `${matchCount} matches` : 'No matches'}
        {/if}
      </span>
      {#if conv?.truncated}
        <span class="find-note">loaded part only</span>
      {/if}
      <button
        type="button"
        class="find-close"
        aria-label="Close find bar"
        onclick={() => {
          store.findOpen = false;
          store.findQuery = '';
        }}
      >
        <Icon name="dismiss" size={12} />
      </button>
    </div>
  {/if}

  <!-- Message list (CNV-02..12) -->
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions, a11y_no_noninteractive_tabindex -->
  <div bind:this={scrollEl} class="conv" tabindex="-1" onscroll={onScroll} onclick={onBodyClick} oncontextmenu={onBodyContextMenu}>
    <div bind:this={contentEl} class="conv-inner">
    {#if conv?.truncated}
      <div class="large-note">
        <span>Large session: showing the most recent part only.</span>
        <button type="button" class="act-btn" onclick={onLoadEarlier}>Load earlier</button>
      </div>
    {/if}

    {#if items.length === 0 && blocks.length === 0 && !tab.running}
      <div class="conv-empty">
        {#if tab.kind === 'draft'}
          Configure your folder, model and permissions below, then send your first prompt.
        {:else}
          No messages loaded yet. Type a prompt below to continue this Antigravity session.
        {/if}
      </div>
    {/if}

    {#each items as item (item.id)}
      {#if item.kind === 'user'}
        <article class="msg user" class:steer={item.isSteer}>
          <div class="msg-head">
            <span>{item.isSteer ? 'You (steer)' : 'You'}{item.time ? ` · ${item.time}` : ''}</span>
            <div class="msg-acts">
              <button type="button" class="act-btn" onclick={() => copyText(item.content)}>Copy</button>
            </div>
          </div>
          <div class="msg-body md">{@html renderMarkdown(item.content)}</div>
        </article>
      {:else if item.kind === 'assistant'}
        <article class="msg asst" class:streaming={item.streaming}>
          <div class="msg-head">
            <span>
              Antigravity{item.time ? ` · ${item.time}` : ''}{item.model ? ` · ${item.model}` : ''}
            </span>
            <div class="msg-acts">
              <button type="button" class="act-btn" onclick={() => copyText(item.content)}>Copy</button>
              <button
                type="button"
                class="act-btn"
                title="Read aloud"
                onclick={() => store.speakText(item.id, item.content)}
              >
                {store.speakingMsgId === item.id ? '⏹' : '🔊'}
              </button>
            </div>
          </div>
          <div class="msg-body md">{@html renderMarkdown(item.content)}</div>
        </article>
      {:else if item.kind === 'steps' && store.viewDefaults.toolCalls}
        <details class="steps" class:has-err={item.errorCount > 0}>
          <summary>
            <span>
              {item.running ? 'Working · ' : ''}{item.tools.length}
              {item.tools.length === 1 ? 'step' : 'steps'}
              {item.latestPreview ? ` · ${item.latestPreview}` : ''}
            </span>
            {#if item.errorCount > 0}
              <span class="steps-err">
                · {item.errorCount} {item.errorCount === 1 ? 'error' : 'errors'}
              </span>
            {/if}
          </summary>
          <div class="steps-list">
            {#each item.tools as tc (tc.id)}
              <div class="tool" class:pending={tc.pending} class:fail={!tc.ok}>
                <div class="tool-head">
                  <span>{tc.pending ? '…' : tc.ok ? '✓' : '✗'}</span>
                  <span class="mono">{tc.name}</span>
                </div>
                {#if tc.arguments}
                  <pre class="tool-pre">{tc.arguments}</pre>
                {/if}
                {#if tc.output}
                  <pre class="tool-pre">{tc.output}</pre>
                {/if}
              </div>
            {/each}
          </div>
        </details>
      {:else if item.kind === 'note'}
        <div class="note" class:error={item.error}>{item.text}</div>
      {/if}
    {/each}

    <!-- `!` PowerShell blocks (CNV-12) -->
    {#each blocks as blk (blk.run)}
      <article class="shell-blk">
        <div class="sh-head">
          <span class="sh-chip">PS</span>
          <span class="mono sh-cmd">{blk.cmd}</span>
          <span class="sh-meta">not sent to the agent</span>
          {#if blk.running}
            <button type="button" class="act-btn danger" onclick={() => store.stopShellBlock(blk.run)}>
              Stop
            </button>
          {:else}
            <span class="sh-status" class:fail={(blk.code ?? 0) !== 0}>
              exit {blk.code ?? 0}{blk.ms !== null ? ` · ${blk.ms} ms` : ''}
            </span>
            <button type="button" class="act-btn" onclick={() => copyText(blk.output)}>Copy</button>
            <button type="button" class="act-btn" onclick={() => store.runShellBlock(tab.id, blk.cmd)}>
              Re-run
            </button>
            {#if onInsertIntoPrompt}
              <button
                type="button"
                class="act-btn"
                onclick={() => onInsertIntoPrompt(`\`! ${blk.cmd}\` output:\n\`\`\`\n${blk.output.slice(0, 4000)}\n\`\`\``)}
              >
                Add to prompt
              </button>
            {/if}
            <button
              type="button"
              class="act-btn"
              aria-label="Remove shell block"
              onclick={() => store.removeShellBlock(tab.id, blk.run)}
            >
              ×
            </button>
          {/if}
        </div>
        {#if blk.output}
          <pre class="sh-out">{blk.output}</pre>
        {/if}
        {#if blk.truncated}
          <div class="sh-cut">output cut at 64 KB</div>
        {/if}
      </article>
    {/each}

    {#if tab.running}
      <div class="typing anim-deco">Antigravity is working…</div>
    {/if}

    <!-- ErrorCard (ERR-01, ENG-22) -->
    {#if conv?.error}
      <div class="err-card" class:warn={conv.error.severity === 'warning'} class:err={conv.error.severity === 'error'}>
        <div class="err-head">
          <strong>{conv.error.title}</strong>
          <div class="err-acts">
            {#if conv.error.transient}
              <button type="button" class="act-btn primary" onclick={() => store.retryLastPrompt(tab.id)}>
                Retry
              </button>
            {/if}
            <button
              type="button"
              class="act-btn"
              onclick={() => {
                if (conv) {
                  store.conversations = { ...store.conversations, [tab.id]: { ...conv, error: null } };
                }
              }}
            >
              Dismiss
            </button>
          </div>
        </div>
        <p class="err-sum">{conv.error.summary}</p>
        {#if conv.error.raw}
          <details class="err-det">
            <summary>Details</summary>
            <pre>{conv.error.raw}</pre>
          </details>
        {/if}
      </div>
    {/if}

    {#if items.length > 0}
      <div class="conv-foot">
        {items.filter((i) => i.kind === 'user').length} turns · {items.length} items
      </div>
    {/if}
    </div>
  </div>
</div>

<style>
  .conv-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .convhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .ch-left {
    flex: 1 1 220px;
    min-width: 0;
  }
  .ch-line1 {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ch-title {
    font-size: 14px;
    font-weight: 600;
  }
  :global(html[data-theme="light"]) .ch-title {
    font-size: 16px;
  }
  .ch-state {
    font-size: 12px;
    color: var(--ok);
    font-weight: 600;
  }
  .ch-line2 {
    font-size: 11.5px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ch-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    max-width: 100%;
  }
  .ch-pill {
    padding: 2px 8px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg2);
    font-size: 11px;
  }
  .ch-pill.warn {
    color: var(--warn);
    border-color: var(--warn);
  }
  .ch-btn {
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
  }
  .ch-btn:hover {
    background: var(--hover);
  }
  .ch-btn.danger {
    background: var(--danger-fill);
    color: var(--on-color);
    border-color: var(--danger-fill);
  }
  .findbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
  }
  .findbar input {
    width: 240px;
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 12px;
  }
  .find-count,
  .find-note {
    font-size: 11.5px;
    color: var(--dim);
  }
  .find-close {
    margin-left: auto;
    border: 0;
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    padding: 3px;
  }
  .conv {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 16px 20px;
  }
  .conv-inner {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 100%;
  }
  .conv-empty {
    margin: auto;
    color: var(--dim);
    text-align: center;
    max-width: 420px;
  }
  .large-note {
    font-size: 11.5px;
    color: var(--dim);
    text-align: center;
  }
  .msg {
    padding: 8px 12px;
    border-radius: calc(var(--radius) * 2);
    content-visibility: auto;
  }
  .msg.user {
    background: var(--user);
    margin-left: 10%;
  }
  .msg.user.steer {
    border-left: 3px solid var(--acc);
  }
  .msg.asst {
    background: var(--panel);
    border: 1px solid var(--line);
    margin-right: 4%;
  }
  .msg.asst.streaming {
    border-style: dashed;
  }
  .msg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--dim);
    margin-bottom: 4px;
  }
  .msg-acts {
    display: flex;
    gap: 4px;
    opacity: 0.3;
  }
  .msg:hover .msg-acts,
  .msg:focus-within .msg-acts {
    opacity: 1;
  }
  .act-btn {
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11px;
  }
  .act-btn:hover {
    background: var(--hover);
  }
  .act-btn.primary {
    background: var(--acc2);
    color: var(--on-accent-strong);
    border-color: var(--acc2);
  }
  .act-btn.danger {
    background: var(--danger-fill);
    color: var(--on-color);
    border-color: var(--danger-fill);
  }
  .msg-body {
    font-size: 13px;
    word-break: break-word;
  }
  .md :global(p) {
    margin: 0 0 8px;
  }
  .md :global(p:last-child) {
    margin-bottom: 0;
  }
  .md :global(a) {
    color: var(--acc);
    text-decoration: underline;
    cursor: pointer;
  }
  .md :global(a.file-ref code) {
    color: inherit;
    text-decoration: underline;
  }
  .md :global(code) {
    background: var(--code);
    padding: 1px 4px;
    border-radius: 3px;
  }
  .md :global(.code-wrap) {
    position: relative;
    margin: 6px 0;
    background: var(--code);
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  .md :global(.code-bar) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 3px 8px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
    font-size: 11px;
    color: var(--dim);
  }
  .md :global(.code-copy) {
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11px;
    padding: 1px 6px;
  }
  .md :global(.code-wrap pre) {
    margin: 0;
    padding: 8px 10px;
    overflow-x: auto;
  }
  .md :global(.code-wrap pre code) {
    background: transparent;
    padding: 0;
  }
  .md :global(table) {
    border-collapse: collapse;
    margin: 6px 0;
  }
  .md :global(th),
  .md :global(td) {
    border: 1px solid var(--line);
    padding: 3px 7px;
  }
  .md :global(blockquote) {
    margin: 6px 0;
    padding-left: 10px;
    border-left: 3px solid var(--line);
    color: var(--dim);
  }
  .steps {
    background: var(--bg2);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 10px;
    font-size: 12px;
  }
  .steps.has-err {
    border-left: 3px solid var(--err);
  }
  .steps summary {
    cursor: pointer;
    font-weight: 600;
  }
  .steps-err {
    color: var(--danger-text);
  }
  .steps-list {
    margin-top: 6px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tool {
    padding-left: 8px;
    border-left: 2px solid var(--line);
  }
  .tool.pending {
    border-left-color: var(--ok);
  }
  .tool.fail {
    border-left-color: var(--err);
  }
  .tool-head {
    display: flex;
    gap: 6px;
    font-weight: 600;
  }
  .tool-pre {
    margin: 4px 0 0;
    padding: 6px;
    max-height: 320px;
    overflow: auto;
    background: var(--code);
    border-radius: 5px;
    white-space: pre-wrap;
  }
  .note {
    font-size: 12px;
    color: var(--dim);
  }
  .note.error {
    color: var(--danger-text);
    background: var(--tag-warn-bg);
    padding: 6px 10px;
    border-radius: 4px;
  }
  .shell-blk {
    border: 1px solid var(--line);
    border-left: 3px solid var(--shell-chip-bg);
    border-radius: 6px;
    background: var(--bg2);
    overflow: hidden;
  }
  .sh-head {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 5px 10px;
    border-bottom: 1px solid var(--line);
    font-size: 11.5px;
  }
  .sh-chip {
    padding: 0 5px;
    border-radius: 3px;
    background: var(--shell-chip-bg);
    color: var(--shell-chip-fg);
    font-family: var(--mono);
    font-weight: 600;
  }
  .sh-cmd {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sh-meta,
  .sh-status {
    color: var(--dim);
    font-size: 11px;
  }
  .sh-status.fail {
    color: var(--danger-text);
    font-weight: 600;
  }
  .sh-out {
    margin: 0;
    padding: 8px 10px;
    max-height: 320px;
    overflow: auto;
    background: var(--code);
    white-space: pre-wrap;
  }
  .sh-cut {
    padding: 3px 10px;
    font-size: 11px;
    color: var(--dim);
  }
  .typing {
    color: var(--ok);
    font-size: 12px;
    font-weight: 600;
    animation: pulse 1s infinite;
  }
  .err-card {
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-left: 4px solid var(--dim);
    border-radius: 5px;
    background: var(--panel);
  }
  .err-card.warn {
    border-left-color: var(--warn);
    background: var(--warnbox-bg);
    color: var(--warnbox-fg);
  }
  .err-card.err {
    border-left-color: var(--err);
    background: var(--tag-warn-bg);
    color: var(--tag-warn-fg);
  }
  .err-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .err-acts {
    display: flex;
    gap: 6px;
  }
  .err-sum {
    margin: 4px 0 0;
    font-size: 12px;
  }
  .err-det {
    margin-top: 6px;
    font-size: 11.5px;
  }
  .err-det pre {
    margin: 4px 0 0;
    max-height: 160px;
    overflow: auto;
    white-space: pre-wrap;
  }
  .conv-foot {
    font-size: 11.5px;
    color: var(--dim);
    text-align: right;
    margin-top: 4px;
  }
  .ch-pill.warm {
    color: var(--engine-warm-fg);
    border-color: var(--engine-warm-fg);
  }
  .sub-chip.has-fail {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .inb-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--acc);
    color: var(--on-accent);
    font-size: 11px;
    margin-left: 4px;
  }
  .sub-panel {
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .sub-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 12px;
  }
  .sub-row.fail {
    border-color: var(--err);
  }
  .sub-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .sub-st {
    font-size: 11px;
    color: var(--dim);
  }
  .sub-err {
    font-size: 11.5px;
    color: var(--danger-text);
  }
  .sub-acts {
    display: flex;
    gap: 5px;
  }
  .rel-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 11px;
  }
  .rel-pill.done {
    border-color: var(--ok);
    color: var(--ok);
  }
  .rel-pill.bad {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .rel-pill.warn {
    border-color: var(--warn);
    color: var(--warn);
  }
  .rel-open,
  .rel-mini {
    border: none;
    background: transparent;
    color: inherit;
    font-size: 11px;
    cursor: pointer;
    padding: 1px 3px;
  }
</style>
