<script lang="ts">
  import { call, embedAction, mediaSrc } from '../lib/api.ts';
  import {
    FEATURE_HIGHLIGHTS,
    GUIDE_SECTIONS,
    type ArtifactEntry,
  } from '../lib/artifacts.ts';
  import { renderMarkdown } from '../lib/md.ts';
  import { foldEvents } from '../lib/model.ts';
  import { store } from '../lib/store.svelte.ts';
  import EmailViewer from './EmailViewer.svelte';
  import Icon from './Icon.svelte';
  import MessagesViewer from './MessagesViewer.svelte';

  interface Props {
    collapsedEdge?: boolean;
  }

  let { collapsedEdge = false }: Props = $props();

  const TABS: { id: 'artifacts' | 'steps' | 'help'; label: string; icon: string }[] = [
    { id: 'artifacts', label: 'Artifacts', icon: 'document' },
    { id: 'steps', label: 'Steps', icon: 'arrow_step_over' },
    { id: 'help', label: 'Help', icon: 'question_circle' },
  ];

  // Preview state for active artifact
  let previewData = $state<Record<string, unknown> | null>(null);
  let folderData = $state<Record<string, unknown> | null>(null);
  let repoData = $state<Record<string, unknown> | null>(null);
  let loadingPreview = $state(false);
  let folderRoot = $state('');
  let folderBack = $state<string[]>([]);
  let folderFwd = $state<string[]>([]);
  let folderShowHidden = $state(false);
  let folderViewMode = $state<'details' | 'icons'>('details');
  let folderSortBy = $state<'name' | 'size' | 'modified'>('name');
  let folderSortAsc = $state(true);
  let selectedProgramPath = $state('');

  // Embedded browser host element & seq counter (BRW-01..03)
  let browserHostEl: HTMLDivElement | undefined = $state();
  let embedSeq = 0;

  // Steps tab state (RPN-07)
  let showAllSteps = $state(false);

  // Help tab state (RPN-08)
  let helpMode = $state<'guide' | 'features'>('guide');
  let helpQuery = $state('');

  let activeArtifact = $derived<ArtifactEntry | null>(store.activeArtifact);
  let activeSessionConv = $derived(
    store.activeTab?.kind === 'session' ? store.conversations[store.activeTab.id] : null,
  );
  let stepItems = $derived.by(() => {
    if (!activeSessionConv) return [];
    const folded = foldEvents(
      activeSessionConv.events,
      activeSessionConv.streamingDelta,
      Boolean(store.activeTab?.running),
    );
    const flat: {
      id: string;
      name: string;
      arguments: string;
      output: string;
      pending: boolean;
      ok: boolean;
    }[] = [];
    for (const it of folded) {
      if (it.kind === 'steps') {
        for (const t of it.tools) flat.push(t);
      }
    }
    return flat;
  });

  let visibleSteps = $derived(
    showAllSteps ? stepItems : stepItems.slice(-10),
  );

  let filteredGuide = $derived.by(() => {
    const q = helpQuery.trim().toLowerCase();
    if (!q) return [...GUIDE_SECTIONS];
    return GUIDE_SECTIONS.filter(
      (s) => s.title.toLowerCase().includes(q) || s.body.toLowerCase().includes(q),
    );
  });

  let sortedFolderEntries = $derived.by(() => {
    const raw = (folderData?.entries as {
      name: string;
      path: string;
      isDir: boolean;
      size: number;
      modifiedMs: number;
      ext: string;
      isProgram: boolean;
      isScript: boolean;
    }[]) ?? [];
    const copy = [...raw];
    copy.sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      let cmp = 0;
      if (folderSortBy === 'size') cmp = a.size - b.size;
      else if (folderSortBy === 'modified') cmp = a.modifiedMs - b.modifiedMs;
      else cmp = a.name.toLowerCase().localeCompare(b.name.toLowerCase());
      return folderSortAsc ? cmp : -cmp;
    });
    return copy;
  });

  // Load preview whenever activeArtifact changes
  $effect(() => {
    const art = activeArtifact;
    previewData = null;
    folderData = null;
    repoData = null;
    selectedProgramPath = '';
    if (!art) {
      embedAction('hide').catch(() => {});
      return;
    }
    if (art.kind === 'url') {
      return;
    }
    embedAction('hide').catch(() => {});
    if (art.kind === 'file') {
      loadFilePreview(art.value, art.cwd, art.sessionId);
    } else if (art.kind === 'folder') {
      folderRoot = art.value;
      folderBack = [];
      folderFwd = [];
      loadFolder(art.value, false);
    } else if (art.kind === 'repo') {
      loadRepo(art.value);
    }
  });

  // Hide embedded child WebView2 whenever overlays/modals/drag/other tabs are active (03 §12)
  $effect(() => {
    const art = activeArtifact;
    const zoom = store.zoom;
    // Touch reactive layout dependencies so non-resize position shifts (left pane, ribbon, banners, chips) re-sync bounds
    void store.winWidth;
    void store.winHeight;
    void store.leftWidth;
    void store.rightWidth;
    void store.leftRail;
    void store.ribbonCollapsed;
    void store.ribbonMode;
    void store.artifactList.length;
    void store.accountConflict;

    const shouldShowWeb =
      !collapsedEdge &&
      store.rightTab === 'artifacts' &&
      art?.kind === 'url' &&
      !store.modal &&
      !store.fileMenuOpen &&
      !store.attentionOpen &&
      !store.whatsNewOpen &&
      !store.linkContextMenu &&
      store.draggingSplitter === null;

    if (!shouldShowWeb || !art || !browserHostEl) {
      embedAction('hide').catch(() => {});
      return;
    }

    const measureBounds = () => {
      if (!browserHostEl) return null;
      const r = browserHostEl.getBoundingClientRect();
      if (r.width < 20 || r.height < 20) return null;
      return {
        x: r.left,
        y: r.top,
        w: r.width,
        h: r.height,
        vw: window.innerWidth,
        vh: window.innerHeight,
        dpr: window.devicePixelRatio || 1,
      };
    };

    const syncShow = () => {
      const b = measureBounds();
      if (!b) return;
      embedSeq += 1;
      embedAction('show', {
        url: art.value,
        ...b,
        seq: embedSeq,
      }).catch(() => {});
    };

    const syncBounds = () => {
      const b = measureBounds();
      if (!b) return;
      embedAction('bounds', b).catch(() => {});
    };

    // Wait a frame when layout/zoom just changed so bounding rect reflects final reflow
    void zoom;
    syncShow();
    const rafId = requestAnimationFrame(syncBounds);

    const ro = new ResizeObserver(syncBounds);
    ro.observe(browserHostEl);
    if (document.documentElement) {
      ro.observe(document.documentElement);
    }
    window.addEventListener('resize', syncBounds);

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      window.removeEventListener('resize', syncBounds);
      embedAction('hide').catch(() => {});
    };
  });

  async function loadFilePreview(path: string, cwd?: string, sessionId?: string) {
    loadingPreview = true;
    try {
      const res = await call<Record<string, unknown>>('preview_file', {
        path,
        cwd: cwd || store.workspace,
        sessionId: sessionId || (store.activeTab?.kind === 'session' ? store.activeTab.id : undefined),
      });
      if (res?.isDir) {
        folderRoot = String(res.path ?? path);
        await loadFolder(folderRoot, false);
      } else {
        previewData = res;
      }
    } finally {
      loadingPreview = false;
    }
  }

  async function loadFolder(path: string, pushHistory = true) {
    loadingPreview = true;
    try {
      const cur = typeof folderData?.path === 'string' ? folderData.path : '';
      if (pushHistory && cur && cur !== path) {
        folderBack = [...folderBack, cur];
        folderFwd = [];
      }
      previewData = null;
      folderData = await call<Record<string, unknown>>('list_folder', {
        path,
        showHidden: folderShowHidden,
      });
    } finally {
      loadingPreview = false;
    }
  }

  async function loadRepo(path: string) {
    loadingPreview = true;
    try {
      repoData = await call<Record<string, unknown>>('repo_summary', { path });
    } finally {
      loadingPreview = false;
    }
  }

  function folderGoBack() {
    if (previewData && folderData) {
      previewData = null;
      return;
    }
    const prev = folderBack[folderBack.length - 1];
    if (!prev) return;
    const cur = typeof folderData?.path === 'string' ? folderData.path : '';
    folderBack = folderBack.slice(0, -1);
    if (cur) folderFwd = [...folderFwd, cur];
    loadFolder(prev, false);
  }

  function folderGoUp() {
    const cur = typeof folderData?.path === 'string' ? folderData.path : '';
    const parent = typeof folderData?.parent === 'string' ? folderData.parent : '';
    if (!parent || cur.toLowerCase() === folderRoot.toLowerCase()) return;
    loadFolder(parent, true);
  }

  function openOutsideConfirmed(target: string) {
    store.openOutsideOfOmega(target, activeArtifact?.cwd || store.workspace);
  }

  function onDocMdClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const btn = target?.closest<HTMLButtonElement>('[data-copy-code="1"]');
    if (btn) {
      const code = btn.closest('.code-wrap')?.querySelector('pre code')?.textContent ?? '';
      navigator.clipboard?.writeText(code).catch(() => {});
      store.showToast('Code copied.', 'ok');
      return;
    }
    const link = target?.closest<HTMLAnchorElement>('a[href]');
    if (link) {
      e.preventDefault();
      const href = link.getAttribute('href') ?? '';
      const label = link.textContent?.trim() || undefined;
      store.openLink(href, label, activeArtifact?.cwd || store.workspace, activeArtifact?.sessionId);
    }
  }

  function onDocMdContextMenu(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    const link = target?.closest<HTMLAnchorElement>('a[href]');
    if (link) {
      const href = link.getAttribute('href') ?? '';
      const label = link.textContent?.trim() || undefined;
      store.openLinkContextMenu(
        e,
        href,
        label,
        activeArtifact?.cwd || store.workspace,
        activeArtifact?.sessionId,
      );
    }
  }

  function resolvedArtifactPath(): string {
    if (previewData && typeof previewData.path === 'string' && previewData.path) {
      return previewData.path;
    }
    return activeArtifact?.value ?? '';
  }

  async function downloadCurrent() {
    if (!activeArtifact) return;
    const isFileOrFolder = activeArtifact.kind === 'file' || activeArtifact.kind === 'folder';
    const targetPath = isFileOrFolder ? resolvedArtifactPath() : '';
    const res = await call<{ path?: string }>('download_artifact', {
      kind: isFileOrFolder ? 'path' : 'text',
      value: isFileOrFolder ? targetPath : JSON.stringify(activeArtifact.data ?? activeArtifact.value, null, 2),
      name: activeArtifact.label || 'artifact.txt',
    }).catch((e) => {
      store.showToast(`Download failed: ${String(e)}`, 'error');
      return null;
    });
    if (res?.path) {
      store.showToast(`Saved to ${res.path}`, 'ok', 'Show in folder', () => {
        call('reveal_in_explorer', { path: res.path }).catch(() => {});
      });
    }
  }

  function attachCurrentToPrompt() {
    if (!activeArtifact || !store.activeTabId) return;
    store.addChip(store.activeTabId, {
      kind: activeArtifact.kind === 'url' ? 'url' : activeArtifact.kind === 'item' ? 'item' : 'file',
      label: activeArtifact.label,
      value: activeArtifact.kind === 'file' ? resolvedArtifactPath() : activeArtifact.value,
    });
    store.showToast(`Attached "${activeArtifact.label}" to prompt.`, 'ok');
  }

  function onFolderListKeyDown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    const list = e.currentTarget as HTMLElement;
    const rows = Array.from(list.querySelectorAll<HTMLButtonElement>('.fm-row'));
    if (rows.length === 0) return;
    e.preventDefault();
    const curIdx = rows.findIndex((el) => el === document.activeElement);
    let next = 0;
    if (e.key === 'ArrowDown') next = curIdx < 0 ? 0 : Math.min(rows.length - 1, curIdx + 1);
    else if (e.key === 'ArrowUp') next = curIdx < 0 ? rows.length - 1 : Math.max(0, curIdx - 1);
    else if (e.key === 'End') next = rows.length - 1;
    rows[next]?.focus();
  }

  function onTabKeyDown(e: KeyboardEvent, idx: number) {
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      e.preventDefault();
      const next = (idx + (e.key === 'ArrowRight' ? 1 : -1) + TABS.length) % TABS.length;
      store.setRightTab(TABS[next].id);
    }
  }
</script>

{#if collapsedEdge}
  <button
    type="button"
    class="right-edge"
    aria-label="Expand right pane"
    title="Show Artifacts / Steps / Help (Ctrl+Alt+B)"
    onclick={() => store.toggleRightPane()}
  >
    <span class="edge-arrow" aria-hidden="true">◀</span>
    <span class="edge-lbl">Artifacts</span>
  </button>
{:else}
  <aside class="right-pane" data-pane="right" aria-label="Artifacts, Steps and Help">
    <div class="rp-tabs" role="tablist" aria-label="Right pane sections">
      {#each TABS as t, idx}
        <button
          type="button"
          class="rp-tab"
          class:active={store.rightTab === t.id}
          role="tab"
          aria-selected={store.rightTab === t.id}
          tabindex={store.rightTab === t.id ? 0 : -1}
          onclick={() => store.setRightTab(t.id)}
          onkeydown={(e) => onTabKeyDown(e, idx)}
        >
          <Icon name={t.icon} size={13} />
          <span>{t.label}</span>
          {#if t.id === 'artifacts' && store.artifactsUnseen}
            <span class="unseen-dot" aria-label="New artifacts"></span>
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
        <Icon name="panel_right_contract" size={14} />
      </button>
    </div>

    <div class="rp-body">
      {#if store.rightTab === 'artifacts'}
        <!-- Origin line + Keep this open (RPN-03) -->
        <div class="art-origin">
          <span class="ao-text">
            {activeArtifact ? activeArtifact.origin : 'No artifact selected'}
          </span>
          <label class="ao-keep" title="Prevent new turn artifacts from replacing this view">
            <input type="checkbox" bind:checked={store.keepArtifactOpen} />
            <span>Pin artifact</span>
          </label>
        </div>

        <!-- Artifact chip strip (RPN-04) -->
        {#if store.artifactList.length > 0}
          <div class="art-chips" role="list" aria-label="Turn artifacts">
            {#each store.artifactList as art (art.id)}
              <button
                type="button"
                class="art-chip"
                class:active={activeArtifact?.id === art.id}
                title={art.value}
                draggable="true"
                ondragstart={(e) => e.dataTransfer?.setData('text/plain', art.value)}
                onclick={() => store.selectArtifact(art)}
              >
                <Icon
                  name={art.kind === 'url' ? 'globe' : art.kind === 'folder' ? 'folder' : art.kind === 'repo' ? 'branch' : 'document'}
                  size={12}
                />
                <span class="ac-lbl">{art.label}</span>
              </button>
            {/each}
          </div>
        {/if}

        <!-- Item header (RPN-05) -->
        {#if activeArtifact}
          <div class="art-head">
            <span class="ah-path mono" title={resolvedArtifactPath()}>{activeArtifact.label}</span>
            <div class="ah-acts">
              <button type="button" class="ah-btn" title="Download" onclick={downloadCurrent}>
                ↓ Download
              </button>
              <button type="button" class="ah-btn" title="Attach to active session" onclick={attachCurrentToPrompt}>
                ↶ Attach
              </button>
              <button
                type="button"
                class="ah-btn"
                title="Open outside of Omega"
                onclick={() => openOutsideConfirmed(resolvedArtifactPath())}
              >
                ↗ Open outside of Omega
              </button>
            </div>
          </div>

          <!-- Viewer body by kind -->
          <div class="art-view">
            {#if activeArtifact.kind === 'email' && activeArtifact.data}
              <EmailViewer
                typeId={String(activeArtifact.data.typeId ?? '')}
                typeLabel={String(activeArtifact.data.typeLabel ?? activeArtifact.origin)}
                itemId={String(activeArtifact.data.itemId ?? '')}
                item={(activeArtifact.data.item ?? {}) as Record<string, unknown>}
                cachedAt={(activeArtifact.data.cachedAt as number | null) ?? null}
                offlineReason={String(activeArtifact.data.offlineReason ?? '')}
              />
            {:else if activeArtifact.kind === 'messages' && activeArtifact.data}
              <MessagesViewer
                typeId={String(activeArtifact.data.typeId ?? '')}
                typeLabel={String(activeArtifact.data.typeLabel ?? activeArtifact.origin)}
                convId={String(activeArtifact.data.convId ?? '')}
                title={String(activeArtifact.data.title ?? activeArtifact.label)}
                messages={(activeArtifact.data.messages ?? []) as { id: string; time: string; from: { id?: string; name: string }; text?: string }[]}
                cachedAt={(activeArtifact.data.cachedAt as number | null) ?? null}
                offlineReason={String(activeArtifact.data.offlineReason ?? '')}
              />
            {:else if activeArtifact.kind === 'url'}
              <div class="brw-bar">
                <button type="button" class="ah-btn" title="Back" onclick={() => embedAction('nav', { dir: 'back' })}>
                  ←
                </button>
                <button type="button" class="ah-btn" title="Forward" onclick={() => embedAction('nav', { dir: 'forward' })}>
                  →
                </button>
                <button type="button" class="ah-btn" title="Reload" onclick={() => embedAction('nav', { dir: 'reload' })}>
                  ↻
                </button>
                <span class="brw-url mono">{activeArtifact.value}</span>
              </div>
              <div bind:this={browserHostEl} class="brw-host">
                <span class="dim">Loading {activeArtifact.label}…</span>
              </div>
            {:else if loadingPreview}
              <div class="rp-empty">Loading preview…</div>
            {:else if previewData}
              {#if previewData.kind === 'missing'}
                <div class="rp-empty">
                  <p>Not found: <code class="mono">{activeArtifact.value}</code></p>
                  <button
                    type="button"
                    class="ah-btn"
                    onclick={() => navigator.clipboard?.writeText(activeArtifact.value)}
                  >
                    Copy path
                  </button>
                </div>
              {:else if previewData.tooLarge}
                <div class="rp-empty">
                  <p>File is too large to preview ({Math.round(Number(previewData.size ?? 0) / (1024 * 1024))} MB).</p>
                  <button type="button" class="ah-btn" onclick={() => openOutsideConfirmed(activeArtifact.value)}>
                    Open in default app
                  </button>
                </div>
              {:else if previewData.kind === 'program'}
                <div class="rp-empty">
                  <p><strong>{String(previewData.name ?? '')}</strong> is a program and is not run inside Omega Agent.</p>
                  <button type="button" class="ah-btn" onclick={() => openOutsideConfirmed(activeArtifact.value)}>
                    Open outside of Omega…
                  </button>
                </div>
              {:else if previewData.kind === 'image' && (previewData.dataUrl || mediaSrc(resolvedArtifactPath()))}
                <div class="img-wrap">
                  <img
                    src={previewData.dataUrl ? String(previewData.dataUrl) : mediaSrc(resolvedArtifactPath())}
                    alt={activeArtifact.label}
                  />
                </div>
              {:else if previewData.kind === 'video'}
                {@const vsrc = mediaSrc(resolvedArtifactPath())}
                <div class="media-wrap">
                  {#if vsrc}
                    <!-- svelte-ignore a11y_media_has_caption -->
                    <video class="media-video" controls preload="metadata" src={vsrc}></video>
                  {:else}
                    <div class="rp-empty">
                      <p>Video preview is available in the Omega Agent desktop window.</p>
                      <button type="button" class="ah-btn" onclick={() => openOutsideConfirmed(resolvedArtifactPath())}>
                        Open in default player
                      </button>
                    </div>
                  {/if}
                  <div class="media-meta mono">{resolvedArtifactPath()}</div>
                </div>
              {:else if previewData.kind === 'audio'}
                {@const asrc = mediaSrc(resolvedArtifactPath())}
                <div class="media-wrap">
                  {#if asrc}
                    <audio class="media-audio" controls preload="metadata" src={asrc}></audio>
                  {:else}
                    <div class="rp-empty">
                      <p>Audio preview is available in the Omega Agent desktop window.</p>
                      <button type="button" class="ah-btn" onclick={() => openOutsideConfirmed(resolvedArtifactPath())}>
                        Open in default player
                      </button>
                    </div>
                  {/if}
                  <div class="media-meta mono">{resolvedArtifactPath()}</div>
                </div>
              {:else if previewData.kind === 'markdown'}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div class="doc-md md" onclick={onDocMdClick} oncontextmenu={onDocMdContextMenu}>
                  {@html renderMarkdown(String(previewData.text ?? ''))}
                </div>
              {:else if previewData.kind === 'csv'}
                <div class="csv-meta">
                  {String(previewData.totalRows ?? 0)} rows · {String(previewData.totalCols ?? 0)} columns
                </div>
                <div class="csv-wrap">
                  <table class="csv-tbl">
                    <tbody>
                      {#each (previewData.rows as string[][]) ?? [] as row, ri}
                        <tr>
                          {#each row as cell}
                            {#if ri === 0}
                              <th>{cell}</th>
                            {:else}
                              <td>{cell}</td>
                            {/if}
                          {/each}
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              {:else if previewData.kind === 'html'}
                <iframe
                  title={activeArtifact.label}
                  class="html-frame"
                  sandbox=""
                  srcdoc={String(previewData.text ?? '')}
                ></iframe>
              {:else if typeof previewData.text === 'string'}
                {#if previewData.truncated}
                  <div class="csv-meta">Preview truncated at 2 MB.</div>
                {/if}
                <pre class="code-pre">{previewData.text}</pre>
              {:else}
                <div class="rp-empty">Binary file ({String(previewData.mime ?? 'application/octet-stream')}).</div>
              {/if}
            {:else if folderData}
              <div class="fm-bar">
                <button type="button" class="ah-btn" disabled={folderBack.length === 0 && !previewData} onclick={folderGoBack}>
                  ←
                </button>
                <button
                  type="button"
                  class="ah-btn"
                  disabled={!folderData.parent || String(folderData.path ?? '').toLowerCase() === folderRoot.toLowerCase()}
                  onclick={folderGoUp}
                >
                  ↑ Up
                </button>
                <label class="fm-chk">
                  <input
                    type="checkbox"
                    checked={folderShowHidden}
                    onchange={(e) => {
                      folderShowHidden = (e.target as HTMLInputElement).checked;
                      loadFolder(String(folderData?.path ?? folderRoot), false);
                    }}
                  />
                  <span>Hidden</span>
                </label>
                <button
                  type="button"
                  class="ah-btn"
                  onclick={() => (folderViewMode = folderViewMode === 'details' ? 'icons' : 'details')}
                >
                  {folderViewMode === 'details' ? 'Icons' : 'Details'}
                </button>
                <button
                  type="button"
                  class="ah-btn"
                  onclick={() => call('reveal_in_explorer', { path: String(folderData?.path ?? '') })}
                >
                  Explorer
                </button>
              </div>
              <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
              <div class="fm-list" class:grid={folderViewMode === 'icons'} role="listbox" tabindex="-1" aria-label="Folder contents" onkeydown={onFolderListKeyDown}>
                {#if folderViewMode === 'details'}
                  <div class="fm-head">
                    <button type="button" onclick={() => { folderSortAsc = folderSortBy === 'name' ? !folderSortAsc : true; folderSortBy = 'name'; }}>
                      Name
                    </button>
                    <button type="button" onclick={() => { folderSortAsc = folderSortBy === 'size' ? !folderSortAsc : true; folderSortBy = 'size'; }}>
                      Size
                    </button>
                  </div>
                {/if}
                {#each sortedFolderEntries as ent (ent.path)}
                  <button
                    type="button"
                    class="fm-row"
                    class:sel={selectedProgramPath === ent.path}
                    onclick={() => {
                      if (ent.isDir) {
                        loadFolder(ent.path, true);
                      } else if (ent.isProgram) {
                        selectedProgramPath = ent.path;
                      } else {
                        loadFilePreview(ent.path);
                      }
                    }}
                  >
                    <Icon name={ent.isDir ? 'folder' : 'document'} size={13} />
                    <span class="fm-name">{ent.name}</span>
                    {#if !ent.isDir && folderViewMode === 'details'}
                      <span class="fm-sz">{ent.size < 1024 ? `${ent.size} B` : `${Math.round(ent.size / 1024)} KB`}</span>
                    {/if}
                  </button>
                {/each}
              </div>
            {:else if repoData}
              <div class="repo-view">
                <div class="rv-head">
                  <strong>Branch: {String(repoData.branch ?? '')}</strong>
                  <button
                    type="button"
                    class="ah-btn primary"
                    onclick={() => {
                      store.openNewDraft();
                      if (store.activeTabId && store.draftSettings[store.activeTabId]) {
                        store.draftSettings = {
                          ...store.draftSettings,
                          [store.activeTabId]: {
                            ...store.draftSettings[store.activeTabId],
                            cwd: String(repoData?.path ?? ''),
                          },
                        };
                      }
                    }}
                  >
                    ▶ Start session in this repo
                  </button>
                </div>
                {#if Array.isArray(repoData.statusLines) && repoData.statusLines.length > 0}
                  <div class="rv-sec">Working tree</div>
                  <pre class="code-pre">{(repoData.statusLines as string[]).join('\n')}</pre>
                {/if}
                {#if Array.isArray(repoData.commits) && repoData.commits.length > 0}
                  <div class="rv-sec">Recent commits</div>
                  <ul class="rv-list">
                    {#each repoData.commits as { hash: string; subject: string; when: string }[] as c}
                      <li><code class="mono">{c.hash}</code> {c.subject} <span class="dim">({c.when})</span></li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {:else if activeArtifact.kind === 'item'}
              <div class="repo-view">
                <div class="rv-sec">Work item</div>
                <table class="csv-tbl">
                  <tbody>
                    {#each Object.entries(activeArtifact.data ?? { link: activeArtifact.value }) as [k, v]}
                      <tr>
                        <th>{k}</th>
                        <td>{typeof v === 'string' ? v : JSON.stringify(v)}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {:else}
              <pre class="code-pre">{activeArtifact.value}</pre>
            {/if}
          </div>
        {:else}
          <div class="rp-empty">
            Files, links, folders, and Antigravity artifacts appear here as you work.
          </div>
        {/if}
      {:else if store.rightTab === 'steps'}
        <div class="steps-pane">
          <div class="sp-head">
            <strong>{store.activeTab?.running ? 'Live steps' : 'Turn finished'}</strong>
            <span class="dim">{stepItems.length} {stepItems.length === 1 ? 'step' : 'steps'}</span>
          </div>
          {#if stepItems.length > 10 && !showAllSteps}
            <button type="button" class="ah-btn" onclick={() => (showAllSteps = true)}>
              Show all {stepItems.length} steps
            </button>
          {/if}
          {#if visibleSteps.length === 0}
            <div class="rp-empty">
              Live reasoning, tool calls, and sub-agent progress appear here during a turn.
            </div>
          {:else}
            {#each visibleSteps as st (st.id)}
              <details class="sp-row" class:fail={!st.ok}>
                <summary>
                  <span>{st.pending ? '…' : st.ok ? '✓' : '✗'}</span>
                  <span class="mono">{st.name}</span>
                </summary>
                {#if st.arguments}
                  <pre class="code-pre">{st.arguments}</pre>
                {/if}
                {#if st.output}
                  <pre class="code-pre">{st.output}</pre>
                {/if}
              </details>
            {/each}
          {/if}
        </div>
      {:else}
        <!-- Help tab (RPN-08) -->
        <div class="help-pane">
          <div class="hp-head">
            <button type="button" class="ah-btn" class:primary={helpMode === 'guide'} onclick={() => (helpMode = 'guide')}>
              User guide
            </button>
            <button type="button" class="ah-btn" class:primary={helpMode === 'features'} onclick={() => (helpMode = 'features')}>
              Features
            </button>
            <input
              type="search"
              class="hp-search"
              bind:value={helpQuery}
              placeholder="Search guide…"
              aria-label="Search help guide"
            />
          </div>

          {#if helpMode === 'guide'}
            <nav class="hp-toc" aria-label="Guide contents">
              {#each filteredGuide as sec}
                <a href={`#guide-${sec.id}`}>{sec.title}</a>
              {/each}
            </nav>
            <div class="hp-body">
              {#each filteredGuide as sec}
                <section id={`guide-${sec.id}`} class="hp-sec">
                  <h4>{sec.title}</h4>
                  <div class="md">{@html renderMarkdown(sec.body)}</div>
                </section>
              {/each}
            </div>
          {:else}
            <div class="hp-body">
              {#each FEATURE_HIGHLIGHTS as feat}
                <div class="hp-sec">
                  <h4>{feat.area}</h4>
                  <p>{feat.summary}</p>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </aside>
{/if}

<style>
  .right-edge {
    width: 22px;
    height: 100%;
    background: var(--bg2);
    border: 0;
    border-left: 1px solid var(--line);
    color: var(--dim);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    cursor: pointer;
    flex-shrink: 0;
  }
  .right-edge:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .edge-arrow {
    font-size: 11px;
  }
  .edge-lbl {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    font-size: 11px;
    letter-spacing: 0.04em;
  }
  .right-pane {
    display: flex;
    flex-direction: column;
    background: var(--bg);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .rp-tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 4px;
    height: 28px;
    background: var(--panetitle-bg);
    border-bottom: 1px solid var(--line);
    flex-shrink: 0;
  }
  .rp-tab {
    height: 24px;
    padding: 0 8px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--panetitle-fg);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    font-size: 12px;
  }
  .rp-tab.active {
    background: var(--bg);
    border-color: var(--line);
    border-bottom-color: var(--bg);
    color: var(--fg);
    font-weight: 600;
  }
  .unseen-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--acc);
  }
  .rp-spacer {
    flex: 1;
  }
  .rp-collapse {
    width: 24px;
    height: 22px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--panetitle-fg);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rp-collapse:hover {
    background: var(--hover);
    border-color: var(--sel-line);
  }
  .rp-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .art-origin {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    font-size: 11px;
    color: var(--dim);
  }
  .ao-keep {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .art-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--bg2);
  }
  .art-chip {
    max-width: 220px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .art-chip.active {
    border-color: var(--acc);
    background: var(--sel);
  }
  .ac-lbl {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .art-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .ah-path {
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }
  .ah-acts {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }
  .ah-btn {
    padding: 2px 7px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11px;
    cursor: pointer;
  }
  .ah-btn:hover {
    background: var(--hover);
  }
  .ah-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .art-view {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  .brw-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--bg2);
  }
  .brw-url {
    font-size: 11px;
    color: var(--dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }
  .brw-host {
    flex: 1;
    min-height: 200px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
  }
  .img-wrap {
    padding: 10px;
    text-align: center;
  }
  .img-wrap img {
    max-width: 100%;
    height: auto;
    border: 1px solid var(--line);
  }
  .media-wrap {
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .media-video {
    width: 100%;
    max-height: 70vh;
    background: var(--code);
    border: 1px solid var(--line);
  }
  .media-audio {
    width: 100%;
  }
  .media-meta {
    font-size: 11px;
    color: var(--dim);
    word-break: break-all;
  }
  .doc-md {
    padding: 10px 14px;
    font-size: 12.5px;
  }
  .csv-meta {
    padding: 4px 10px;
    font-size: 11px;
    color: var(--dim);
    border-bottom: 1px solid var(--line);
  }
  .csv-wrap {
    overflow: auto;
    flex: 1;
  }
  .csv-tbl {
    width: 100%;
    border-collapse: collapse;
    font-size: 11.5px;
  }
  .csv-tbl th,
  .csv-tbl td {
    border: 1px solid var(--line);
    padding: 3px 6px;
    text-align: left;
  }
  .csv-tbl th {
    background: var(--panel);
    font-weight: 600;
  }
  .html-frame {
    flex: 1;
    border: 0;
    width: 100%;
    min-height: 300px;
    background: var(--bg);
  }
  .code-pre {
    margin: 0;
    padding: 8px 10px;
    font-family: var(--mono);
    font-size: 11.5px;
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--code);
    color: var(--fg);
  }
  .fm-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--bg2);
  }
  .fm-chk {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
  }
  .fm-list {
    flex: 1;
    overflow: auto;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .fm-list.grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: 6px;
    align-content: start;
  }
  .fm-head {
    display: flex;
    justify-content: space-between;
    padding: 3px 6px;
    border-bottom: 1px solid var(--line);
  }
  .fm-head button {
    border: none;
    background: transparent;
    color: var(--dim);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }
  .fm-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--fg);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .fm-row:hover {
    background: var(--hover);
  }
  .fm-row.sel {
    background: var(--sel);
    border-color: var(--sel-line);
  }
  .fm-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fm-sz {
    font-size: 11px;
    color: var(--dim);
    font-family: var(--mono);
  }
  .repo-view,
  .steps-pane,
  .help-pane {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: auto;
    flex: 1;
  }
  .rv-head,
  .sp-head,
  .hp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .rv-sec {
    font-size: 11px;
    font-weight: 700;
    color: var(--dim);
    text-transform: uppercase;
  }
  .rv-list {
    margin: 0;
    padding-left: 16px;
    font-size: 11.5px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .sp-row {
    border: 1px solid var(--line);
    background: var(--panel);
    padding: 4px 8px;
    font-size: 12px;
  }
  .sp-row.fail {
    border-color: var(--err);
  }
  .sp-row summary {
    cursor: pointer;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .hp-search {
    flex: 1;
    padding: 3px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
  }
  .hp-toc {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 11.5px;
  }
  .hp-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .hp-sec h4 {
    margin: 0 0 4px;
    font-size: 12.5px;
  }
  .hp-sec p {
    margin: 0;
    font-size: 12px;
    color: var(--dim);
  }
  .rp-empty {
    padding: 20px 14px;
    color: var(--dim);
    font-style: italic;
    font-size: 12px;
    line-height: 1.5;
  }
</style>
