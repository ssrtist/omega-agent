<script lang="ts">
  import { onMount } from 'svelte';
  import {
    isWindowMaximized,
    minimizeWindow,
    onWindowResized,
    toggleMaximizeWindow,
  } from '../lib/api.ts';
  import { formatCommandTooltip, getCommand } from '../lib/commands.ts';
  import { ZOOM_STEPS } from '../lib/layout.ts';
  import { store, type RibbonTab, type ThemeName } from '../lib/store.svelte.ts';
  import BrandMark from './BrandMark.svelte';
  import Icon from './Icon.svelte';

  let winMaximized = $state(false);
  let windowTitle = $derived(
    store.workspaceName && store.workspaceName !== 'Omega Agent'
      ? `${store.workspaceName} · Omega Agent`
      : 'Omega Agent',
  );

  onMount(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    const syncMax = () => {
      void isWindowMaximized()
        .then((m) => {
          if (active) winMaximized = m;
        })
        .catch(() => {});
    };
    syncMax();
    void onWindowResized(syncMax)
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  });

  async function onToggleMaximize() {
    winMaximized = await toggleMaximizeWindow().catch(() => winMaximized);
  }

  const visibleTabs = $derived<RibbonTab[]>(
    store.uiMode === 'power'
      ? ['home', 'session', 'automate', 'view', 'help']
      : ['home', 'session', 'view', 'help'],
  );

  const tabLabels: Record<RibbonTab, string> = {
    home: 'Home',
    session: 'Session',
    automate: 'Automate',
    view: 'View',
    help: 'Help',
  };

  const themes: { id: ThemeName; label: string; swVar: string; lineVar: string }[] = [
    { id: 'light', label: 'Light', swVar: '--sw-light', lineVar: '--sw-light-line' },
    { id: 'dark', label: 'Dark', swVar: '--sw-dark', lineVar: '--sw-dark-line' },
  ];

  let topModels = $derived(store.discoveredModels.filter((m) => m.group === 'top'));
  let moreModels = $derived(store.discoveredModels.filter((m) => m.group === 'more'));

  function tip(cmdId: string, fallback = ''): string {
    const c = getCommand(cmdId);
    return c ? formatCommandTooltip(c) : fallback;
  }

  function onTabKeyDown(e: KeyboardEvent, idx: number) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight' && e.key !== 'Home' && e.key !== 'End') {
      return;
    }
    e.preventDefault();
    const list = visibleTabs;
    let next = idx;
    if (e.key === 'ArrowRight') next = (idx + 1) % list.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + list.length) % list.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = list.length - 1;
    store.selectRibbonTab(list[next]);
    const el = (e.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLButtonElement>(
      '[data-rtab]',
    )[next];
    el?.focus();
  }

  function onZoomSelect(e: Event) {
    const val = Number((e.target as HTMLSelectElement).value);
    if (!Number.isNaN(val)) store.applyZoom(val);
  }
</script>

<header class="ribbon cz">
  <!-- Merged Ribbon tabs, Quick Access Toolbar, and frameless window controls (32 px) -->
  <nav class="rtabs" aria-label="Ribbon tabs" data-tauri-drag-region>
    <div class="rtab-brand" aria-hidden="true" data-tauri-drag-region>
      <BrandMark size={16} />
    </div>
    <button
      type="button"
      class="rtab file-tab"
      class:open={store.fileMenuOpen}
      aria-haspopup="menu"
      aria-expanded={store.fileMenuOpen}
      title="File: new, open, profiles, back up, Settings, account, exit (Alt+F)"
      onclick={() => (store.fileMenuOpen = !store.fileMenuOpen)}
    >
      File
    </button>
    {#each visibleTabs as tab, idx}
      <button
        type="button"
        class="rtab"
        class:active={store.activeRibbonTab === tab && !store.ribbonCollapsed}
        data-rtab={tab}
        aria-pressed={store.activeRibbonTab === tab && !store.ribbonCollapsed}
        tabindex={store.activeRibbonTab === tab ? 0 : -1}
        onclick={() => store.selectRibbonTab(tab)}
        onkeydown={(e) => onTabKeyDown(e, idx)}
      >
        {tabLabels[tab]}
      </button>
    {/each}
    <div class="qat-spacer" data-tauri-drag-region>
      <span class="win-title" title={windowTitle}>{windowTitle}</span>
    </div>
    <div class="qat-btns">
      <button
        type="button"
        class="qat-btn"
        title={tip('session.new')}
        aria-label="New session"
        onclick={() => store.runCommand('session.new')}
      >
        <Icon name="add" size={15} />
      </button>
      <button
        type="button"
        class="qat-btn"
        title={tip('palette.open')}
        aria-label="Go to…"
        onclick={() => store.runCommand('palette.open')}
      >
        <Icon name="search" size={15} />
      </button>
      <button
        type="button"
        class="qat-btn stop-active"
        title={tip('session.stop')}
        aria-label="Stop"
        disabled={!store.commandContext.activeTurnRunning}
        onclick={() => store.runCommand('session.stop')}
      >
        <Icon name="stop" size={15} />
      </button>
      <button
        type="button"
        class="qat-btn"
        title={tip('file.settings')}
        aria-label="Settings"
        onclick={() => store.runCommand('file.settings')}
      >
        <Icon name="settings" size={15} />
      </button>
      <button
        type="button"
        class="qat-btn danger"
        title={tip('file.exit')}
        aria-label="Exit"
        onclick={() => store.runCommand('file.exit')}
      >
        <Icon name="sign_out" size={15} />
      </button>
    </div>
    <button
      type="button"
      class="rtab-collapse"
      title={tip('view.ribbon_collapse')}
      aria-label={store.ribbonCollapsed ? 'Expand the ribbon' : 'Collapse the ribbon'}
      onclick={() => store.toggleRibbonCollapsed()}
    >
      <Icon name={store.ribbonCollapsed ? 'chevron_down' : 'arrow_up'} size={12} />
    </button>
    <div class="win-ctrls" role="group" aria-label="Window controls">
      <button
        type="button"
        class="win-btn"
        title="Minimize"
        aria-label="Minimize"
        onclick={() => void minimizeWindow()}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <line x1="1" y1="5" x2="9" y2="5" stroke="currentColor" stroke-width="1" />
        </svg>
      </button>
      <button
        type="button"
        class="win-btn"
        title={winMaximized ? 'Restore' : 'Maximize'}
        aria-label={winMaximized ? 'Restore' : 'Maximize'}
        onclick={() => void onToggleMaximize()}
      >
        {#if winMaximized}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.5" y="3" width="5.5" height="5.5" stroke="currentColor" stroke-width="1" />
            <path d="M3 3V1.5H8.5V7H7" stroke="currentColor" stroke-width="1" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <rect x="1.5" y="1.5" width="7" height="7" stroke="currentColor" stroke-width="1" />
          </svg>
        {/if}
      </button>
      <button
        type="button"
        class="win-btn win-close"
        title="Close"
        aria-label="Close"
        onclick={() => void store.requestClose('close')}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <line x1="1.5" y1="1.5" x2="8.5" y2="8.5" stroke="currentColor" stroke-width="1.1" />
          <line x1="8.5" y1="1.5" x2="1.5" y2="8.5" stroke="currentColor" stroke-width="1.1" />
        </svg>
      </button>
    </div>
  </nav>

  <!-- Ribbon body (90 px full / 34 px simplified) -->
  {#if !store.ribbonCollapsed}
    <div class="rbody" class:simplified={store.effectiveRibbonSimplified}>
      {#if store.activeRibbonTab === 'home'}
        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('view.refresh')} onclick={() => store.runCommand('view.refresh')}>
              <span class="ico-big"><Icon name="arrow_sync" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Refresh</span>
            </button>
          </div>
          <div class="rcap">Refresh</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('session.new')} onclick={() => store.runCommand('session.new')}>
              <span class="ico-big"><Icon name="add" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>New session</span>
            </button>
            <div class="rcol">
              <button type="button" class="rbtn small" title={tip('file.open_folder')} onclick={() => store.runCommand('file.open_folder')}>
                <span class="ico-small"><Icon name="window_new" size={16} /></span>
                <span>Open folder…</span>
              </button>
            </div>
          </div>
          <div class="rcap">New</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('palette.open')} onclick={() => store.runCommand('palette.open')}>
              <span class="ico-big"><Icon name="search" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Go to…</span>
            </button>
          </div>
          <div class="rcap">Find</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big stop-btn"
              title={tip('session.stop')}
              disabled={!store.commandContext.activeTurnRunning}
              onclick={() => store.runCommand('session.stop')}
            >
              <span class="ico-big stop-ico"><Icon name="stop" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Stop</span>
            </button>
            <div class="rcol">
              <button
                type="button"
                class="rbtn small"
                title={tip('session.clear_queue')}
                disabled={store.commandContext.queueLength === 0}
                onclick={() => store.runCommand('session.clear_queue')}
              >
                <span class="ico-small"><Icon name="delete" size={16} /></span>
                <span>Clear queue</span>
              </button>
            </div>
          </div>
          <div class="rcap">Turn</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              title={tip('session.send_to')}
              disabled={!store.commandContext.hasActiveSession}
              onclick={() => store.runCommand('session.send_to')}
            >
              <span class="ico-big"><Icon name="arrow_forward" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Send to…</span>
            </button>
            {#if store.uiMode === 'power'}
              <div class="rcol">
                <button type="button" class="rbtn small" title={tip('automate.chain')} onclick={() => store.runCommand('automate.chain')}>
                  <span class="ico-small"><Icon name="flow" size={16} /></span>
                  <span>Chain to another session…</span>
                </button>
              </div>
            {/if}
          </div>
          <div class="rcap">Share</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              title="PowerShell or Antigravity CLI"
              onclick={() => store.runCommand('window.console')}
            >
              <span class="ico-big"><Icon name="window_console" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Console ▾</span>
            </button>
            <div class="rcol">
              <button type="button" class="rbtn small" title={tip('file.reveal_folder')} onclick={() => store.runCommand('file.reveal_folder')}>
                <span class="ico-small"><Icon name="folder_open" size={16} /></span>
                <span>Explorer</span>
              </button>
            </div>
          </div>
          <div class="rcap">Open</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              class:on={store.activeTab?.viewId === 'skills'}
              aria-pressed={store.activeTab?.viewId === 'skills'}
              title={tip('library.skills')}
              onclick={() => store.runCommand('library.skills')}
            >
              <span class="ico-big"><Icon name="puzzle_piece" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Skills</span>
            </button>
            {#if store.uiMode === 'power' || store.activeTab?.viewId === 'agents'}
              <button
                type="button"
                class="rbtn big"
                class:on={store.activeTab?.viewId === 'agents'}
                aria-pressed={store.activeTab?.viewId === 'agents'}
                title={tip('library.agents')}
                onclick={() => store.runCommand('library.agents')}
              >
                <span class="ico-big"><Icon name="bot" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
                <span>Custom agents</span>
              </button>
            {/if}
          </div>
          <div class="rcap">Library</div>
        </div>
      {:else if store.activeRibbonTab === 'session'}
        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              class:on={store.selectedPolicy === 'read-only'}
              aria-pressed={store.selectedPolicy === 'read-only'}
              onclick={() => (store.selectedPolicy = 'read-only')}
            >
              <span class="ico-big"><Icon name="eye" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Read only</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={store.selectedPolicy === 'scoped'}
              aria-pressed={store.selectedPolicy === 'scoped'}
              onclick={() => (store.selectedPolicy = 'scoped')}
            >
              <span class="ico-big"><Icon name="shield" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Scoped</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={store.selectedPolicy === 'allow-all'}
              aria-pressed={store.selectedPolicy === 'allow-all'}
              onclick={() => (store.selectedPolicy = 'allow-all')}
            >
              <span class="ico-big"><Icon name="checkmark" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Allow all</span>
            </button>
            <div class="rcol">
              <label class="rmodel">
                <Icon name="bot" size={14} />
                <select
                  value={store.selectedModel}
                  aria-label="Model"
                  onchange={(e) => {
                    const val = (e.target as HTMLSelectElement).value;
                    const picked = store.discoveredModels.find((m) => m.id === val);
                    store.selectedModel = val;
                    if (!picked?.efforts?.length || (store.selectedEffort && !picked.efforts.includes(store.selectedEffort))) {
                      store.selectedEffort = '';
                    }
                  }}
                >
                  {#each topModels as m}
                    <option value={m.id}>{m.label}</option>
                  {/each}
                  {#if moreModels.length > 0}
                    <optgroup label="More models">
                      {#each moreModels as m}
                        <option value={m.id}>{m.label}</option>
                      {/each}
                    </optgroup>
                  {/if}
                </select>
              </label>
            </div>
          </div>
          <div class="rcap">Permissions (next turns)</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              disabled={!store.activeTab}
              title={tip('session.rename')}
              onclick={() => store.runCommand('session.rename')}
            >
              <span class="ico-big"><Icon name="rename" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Rename…</span>
            </button>
            <div class="rcol">
              <button type="button" class="rbtn small" disabled={!store.commandContext.hasActiveSession} onclick={() => store.runCommand('session.copy_id')}>
                <span class="ico-small"><Icon name="copy" size={16} /></span>
                <span>Copy ID</span>
              </button>
              <button type="button" class="rbtn small" disabled={!store.activeTab} onclick={() => store.runCommand('session.close_tab')}>
                <span class="ico-small"><Icon name="dismiss" size={16} /></span>
                <span>Close tab</span>
              </button>
              <button type="button" class="rbtn small" disabled={store.closedTabs.length === 0} onclick={() => store.runCommand('session.reopen_tab')}>
                <span class="ico-small"><Icon name="arrow_undo" size={16} /></span>
                <span>Reopen closed tab</span>
              </button>
            </div>
            <div class="rcol">
              <button type="button" class="rbtn small" disabled={!store.activeTab} onclick={() => store.runCommand('session.pin')}>
                <span class="ico-small"><Icon name="pin" size={16} /></span>
                <span>{store.activeTab?.pinned ? 'Unpin' : 'Pin'}</span>
              </button>
            </div>
          </div>
          <div class="rcap">Session</div>
        </div>
      {:else if store.activeRibbonTab === 'automate'}
        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('automate.dialog')} onclick={() => store.runCommand('automate.dialog')}>
              <span class="ico-big"><Icon name="calendar_clock" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Automations</span>
            </button>
          </div>
          <div class="rcap">Automations</div>
        </div>
        <div class="rgrp">
          <div class="rgrp-controls">
            <div class="rcol">
              <button type="button" class="rbtn small" onclick={() => store.runCommand('automate.pause_all')}>
                <span class="ico-small"><Icon name="pause" size={16} /></span>
                <span>Pause all</span>
              </button>
              <button type="button" class="rbtn small" onclick={() => store.runCommand('automate.resume_all')}>
                <span class="ico-small"><Icon name="play" size={16} /></span>
                <span>Resume all</span>
              </button>
            </div>
          </div>
          <div class="rcap">Control</div>
        </div>
      {:else if store.activeRibbonTab === 'view'}
        <div class="rgrp">
          <div class="rgrp-controls swatches">
            {#each themes as th}
              <button
                type="button"
                class="swatch"
                class:selected={store.theme === th.id}
                aria-pressed={store.theme === th.id}
                data-theme-btn={th.id}
                onclick={() => store.setTheme(th.id)}
              >
                <span
                  class="swatch-bar"
                  style="background:var({th.swVar});border-color:var({th.lineVar})"
                ></span>
                <span class="swatch-lbl">{th.label}</span>
              </button>
            {/each}
          </div>
          <div class="rcap">Theme</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls show-checks">
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.toolCalls} onchange={() => store.scheduleSaveGlobal()} /> Tool calls</label>
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.skillLoads} onchange={() => store.scheduleSaveGlobal()} /> Skill loads</label>
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.subAgents} onchange={() => store.scheduleSaveGlobal()} /> Sub-agents</label>
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.notifications} onchange={() => store.scheduleSaveGlobal()} /> Notifications</label>
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.sessionEvents} onchange={() => store.scheduleSaveGlobal()} /> Session events</label>
            <label class="rchk"><input type="checkbox" bind:checked={store.viewDefaults.compactTools} onchange={() => store.scheduleSaveGlobal()} /> Compact tools</label>
          </div>
          <div class="rcap">Show</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              class:on={!store.leftRail}
              aria-pressed={!store.leftRail}
              title={tip('layout.left_pane')}
              onclick={() => store.toggleLeftPane()}
            >
              <span class="ico-big"><Icon name="panel_left" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Left pane</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={!store.rightCollapsed}
              aria-pressed={!store.rightCollapsed}
              title={tip('layout.right_pane')}
              onclick={() => store.toggleRightPane()}
            >
              <span class="ico-big"><Icon name="panel_right" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Right pane</span>
            </button>
            <div class="rcol">
              <button type="button" class="rbtn small" title={tip('layout.reset')} onclick={() => store.resetLayout()}>
                <span class="ico-small"><Icon name="layout_column_three" size={16} /></span>
                <span>Reset layout</span>
              </button>
            </div>
          </div>
          <div class="rcap">Panes</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls rzoom">
            <button type="button" class="zbtn" aria-label="Zoom out" onclick={() => store.zoomStep(-1)}>
              <Icon name="subtract" size={12} />
            </button>
            <select aria-label="Zoom level" value={store.zoom} onchange={onZoomSelect}>
              {#each ZOOM_STEPS as z}
                <option value={z}>{Math.round(z * 100)} %</option>
              {/each}
            </select>
            <button type="button" class="zbtn" aria-label="Zoom in" onclick={() => store.zoomStep(1)}>
              <Icon name="add" size={12} />
            </button>
          </div>
          <div class="rcap">Zoom</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              class:on={store.autoRead}
              aria-pressed={store.autoRead}
              title={tip('view.autoread')}
              onclick={() => store.runCommand('view.autoread')}
            >
              <span class="ico-big"><Icon name="speaker_2" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Auto-read</span>
            </button>
          </div>
          <div class="rcap">Speech</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button
              type="button"
              class="rbtn big"
              class:on={store.uiMode === 'simple'}
              aria-pressed={store.uiMode === 'simple'}
              data-layout-btn="simple"
              onclick={() => store.setUiMode('simple')}
            >
              <span class="ico-big"><Icon name="text_bullet_list_square" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Simple</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={store.uiMode === 'power'}
              aria-pressed={store.uiMode === 'power'}
              data-layout-btn="power"
              onclick={() => store.setUiMode('power')}
            >
              <span class="ico-big"><Icon name="apps" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Power</span>
            </button>
          </div>
          <div class="rcap">Layout</div>
        </div>
      {:else if store.activeRibbonTab === 'help'}
        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('help.getting_started')} onclick={() => store.runCommand('help.getting_started')}>
              <span class="ico-big"><Icon name="rocket" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Getting started</span>
            </button>
            <button type="button" class="rbtn big" title={tip('help.guide')} onclick={() => store.runCommand('help.guide')}>
              <span class="ico-big"><Icon name="document" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>User guide</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={store.activeTab?.viewId === 'shortcuts'}
              aria-pressed={store.activeTab?.viewId === 'shortcuts'}
              title={tip('help.shortcuts')}
              onclick={() => store.runCommand('help.shortcuts')}
            >
              <span class="ico-big"><Icon name="keyboard" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Keyboard shortcuts</span>
            </button>
            <button type="button" class="rbtn big" title={tip('help.hints')} onclick={() => store.runCommand('help.hints')}>
              <span class="ico-big"><Icon name="sparkle" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Hints…</span>
            </button>
            <button type="button" class="rbtn big" title={tip('help.whats_new')} onclick={() => store.runCommand('help.whats_new')}>
              <span class="ico-big"><Icon name="gift" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>What's new</span>
            </button>
            <button
              type="button"
              class="rbtn big"
              class:on={store.activeTab?.viewId === 'doctor'}
              aria-pressed={store.activeTab?.viewId === 'doctor'}
              title={tip('help.doctor')}
              onclick={() => store.runCommand('help.doctor')}
            >
              <span class="ico-big"><Icon name="shield" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>Doctor</span>
            </button>
            {#if store.reportIssueUrl}
              <button type="button" class="rbtn big" title={tip('help.report_issue')} onclick={() => store.runCommand('help.report_issue')}>
                <span class="ico-big"><Icon name="ticket_diagonal" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
                <span>Report issue</span>
              </button>
            {/if}
            {#if store.updateUrl}
              <button type="button" class="rbtn big" title={tip('help.updates')} onclick={() => store.runCommand('help.updates')}>
                <span class="ico-big"><Icon name="arrow_clockwise" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
                <span>Updates</span>
              </button>
            {/if}
          </div>
          <div class="rcap">Help</div>
        </div>

        <div class="rgrp">
          <div class="rgrp-controls">
            <button type="button" class="rbtn big" title={tip('help.about')} onclick={() => store.runCommand('help.about')}>
              <span class="ico-big"><Icon name="info" size={store.effectiveRibbonSimplified ? 16 : 24} /></span>
              <span>About</span>
            </button>
            <div class="about-blk">
              <div class="about-name">Omega Agent v{store.version}</div>
              <div>{store.backendLabel} · {store.engineName}</div>
              <div class="about-home">{store.shHome}</div>
            </div>
          </div>
          <div class="rcap">About</div>
        </div>
      {/if}
    </div>
  {/if}
</header>

<style>
  .ribbon {
    z-index: 20;
    border-bottom: 1px solid var(--ribbon-line);
    background: var(--ribbon-bg);
    user-select: none;
  }
  .rtab-brand {
    display: inline-flex;
    align-items: center;
    margin-right: 6px;
    margin-bottom: 4px;
  }
  .qat-btns {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-bottom: 3px;
  }
  .qat-spacer {
    flex: 1;
    min-width: 32px;
    align-self: stretch;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    padding: 0 10px;
  }
  .win-title {
    font-size: 11.5px;
    color: var(--dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }
  .win-ctrls {
    display: flex;
    align-items: stretch;
    align-self: stretch;
    margin-left: 4px;
    flex-shrink: 0;
  }
  .win-btn {
    width: 40px;
    height: 100%;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--fg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }
  .win-btn:hover {
    background: var(--qat-hover);
  }
  .win-btn.win-close:hover {
    background: var(--danger-fill);
    color: var(--on-color);
  }
  .qat-btn {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--fg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .qat-btn.stop-active:not(:disabled),
  .rbtn.stop-btn:not(:disabled) .stop-ico {
    color: var(--danger);
  }
  .qat-btn:hover:not(:disabled) {
    background: var(--qat-hover);
  }
  .qat-btn.danger:hover {
    background: var(--danger-fill);
    color: var(--on-color);
  }
  .rtabs {
    height: 32px;
    display: flex;
    align-items: flex-end;
    gap: 2px;
    padding: 0 0 0 8px;
    background: var(--ribbon-tabs);
    border-bottom: 1px solid var(--ribbon-line);
  }
  .rtab {
    height: 25px;
    padding: 0 11px;
    border: 0;
    background: transparent;
    color: var(--fg);
    cursor: pointer;
    font-size: 12px;
    border-bottom: 2px solid transparent;
  }
  .rtab.file-tab {
    font-weight: 600;
    color: var(--acc);
  }
  :global(html[data-theme="light"]) .rtab.file-tab {
    color: var(--fg);
    font-weight: 400;
  }
  .rtab.active {
    font-weight: 600;
    border-bottom-color: var(--acc);
  }
  .rtab-collapse {
    width: 22px;
    height: 22px;
    border: 0;
    background: transparent;
    color: var(--dim);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 4px;
  }
  .rbody {
    height: 90px;
    display: flex;
    align-items: stretch;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 4px 6px 2px;
    background: var(--ribbon-bg);
  }
  .rbody.simplified {
    height: 34px;
    padding: 2px 6px;
  }
  .rgrp {
    display: flex;
    flex-direction: column;
    padding: 0 8px;
    border-right: 1px solid var(--ribbon-line);
    flex-shrink: 0;
  }
  .rgrp:last-child {
    border-right: 0;
  }
  .rgrp-controls {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .rcap {
    text-align: center;
    font-size: 11px;
    color: var(--dim);
    line-height: 1.2;
    margin-top: 2px;
  }
  .rbody.simplified .rcap {
    display: none;
  }
  .rbtn {
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--fg);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 11.5px;
    line-height: 1.15;
  }
  .rbtn:hover:not(:disabled) {
    background: var(--hover);
  }
  .rbtn.on {
    background: var(--sel);
    border-color: var(--sel-line);
  }
  :global(html[data-theme="hc"]) .rbtn.on {
    background: var(--surface);
    color: var(--selection-text);
    outline: 3px solid var(--selection-border);
  }
  .rbtn.big {
    width: 64px;
    height: 62px;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    text-align: center;
  }
  :global(html[data-density="compact"]) .rbtn.big {
    width: 58px;
    height: 58px;
  }
  .rbody.simplified .rbtn.big {
    width: auto;
    height: 26px;
    flex-direction: row;
    padding: 0 8px;
    gap: 5px;
  }
  .rbtn.small {
    height: 22px;
    padding: 0 6px;
    gap: 5px;
    justify-content: flex-start;
    white-space: nowrap;
  }
  .rcol {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .rbody.simplified .rcol {
    flex-direction: row;
    align-items: center;
  }
  .ico-big {
    color: var(--rb-big-ico);
    display: inline-flex;
  }
  .ico-small {
    color: var(--rb-small-ico);
    display: inline-flex;
  }
  .swatches {
    gap: 6px;
  }
  .swatch {
    width: 92px;
    padding: 3px;
    border: 2px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
    align-items: center;
  }
  .rbody.simplified .swatch {
    width: 70px;
    flex-direction: row;
    padding: 2px 4px;
  }
  .swatch.selected {
    border-color: var(--acc);
    background: var(--sel);
  }
  .swatch-bar {
    width: 100%;
    height: 34px;
    border: 1px solid var(--line);
    border-radius: 2px;
  }
  .rbody.simplified .swatch-bar {
    width: 16px;
    height: 16px;
    flex-shrink: 0;
  }
  .swatch-lbl {
    font-size: 11px;
  }
  .show-checks {
    display: grid;
    grid-template-columns: repeat(2, auto);
    gap: 2px 10px;
    align-content: center;
  }
  .rchk {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    white-space: nowrap;
  }
  .rzoom {
    gap: 4px;
  }
  .zbtn {
    width: 24px;
    height: 24px;
    border: 1px solid var(--line);
    background: var(--panel);
    border-radius: var(--radius);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .rzoom select,
  .rmodel select {
    height: 24px;
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 11.5px;
  }
  .rmodel {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .about-blk {
    font-size: 11.5px;
    line-height: 1.35;
    padding: 0 6px;
  }
  .about-name {
    font-weight: 600;
  }
  .about-home {
    color: var(--dim);
    font-size: 11px;
  }
</style>
