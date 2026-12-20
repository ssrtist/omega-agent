<script lang="ts">
  import { onMount } from 'svelte';
  import AttentionDrawer from './components/AttentionDrawer.svelte';
  import AutomationsModal from './components/AutomationsModal.svelte';
  import CommandPalette from './components/CommandPalette.svelte';
  import Composer from './components/Composer.svelte';
  import ConnectorsEditor from './components/ConnectorsEditor.svelte';
  import ConversationView from './components/ConversationView.svelte';
  import FileMenu from './components/FileMenu.svelte';
  import HintCard from './components/HintCard.svelte';
  import Icon from './components/Icon.svelte';
  import LeftPane from './components/LeftPane.svelte';
  import ModalDialog from './components/ModalDialog.svelte';
  import ProfileImportModal from './components/ProfileImportModal.svelte';
  import Ribbon from './components/Ribbon.svelte';
  import RightPane from './components/RightPane.svelte';
  import ShortcutsView from './components/ShortcutsView.svelte';
  import SplashOverlay from './components/SplashOverlay.svelte';
  import StartHereCard from './components/StartHereCard.svelte';
  import StatusBar from './components/StatusBar.svelte';
  import TabStrip from './components/TabStrip.svelte';
  import WhatsNewModal from './components/WhatsNewModal.svelte';
  import { isMacPlatform } from './lib/commands.ts';
  import { RAIL_WIDTH, SPLITTER_WIDTH } from './lib/layout.ts';
  import { isDestructiveChoice } from './lib/permissions.ts';
  import { store } from './lib/store.svelte.ts';

  let composerEl: HTMLTextAreaElement | undefined = $state();
  let attentionDrawerRef: { stepSelection: (reverse?: boolean) => unknown } | undefined = $state();

  onMount(() => {
    store.init();

    const onResize = () => {
      store.winWidth = window.innerWidth;
      store.winHeight = window.innerHeight;
    };
    window.addEventListener('resize', onResize);

    const onKeyDown = (e: KeyboardEvent) => {
      // Ignore auto-repeat for layout keys (WIN-10)
      if (store.modal) return;

      const inTerminal = Boolean((e.target as HTMLElement | null)?.closest('.xterm'));

      // Escape closes menus/drawers, or Esc Esc within 1 s stops active turn when prompt box empty (QUE-07)
      if (e.key === 'Escape') {
        if (store.fileMenuOpen || store.accountMenuOpen || store.allTabsMenuOpen || store.linkContextMenu) {
          e.preventDefault();
          store.closeAllMenus();
          return;
        }
        if (store.findOpen) {
          e.preventDefault();
          store.findOpen = false;
          store.findQuery = '';
          return;
        }
        if (store.layout.leftAsDrawer && !store.leftRail) {
          e.preventDefault();
          store.toggleLeftPane();
          return;
        }
        if (store.layout.rightAsDrawer && !store.rightCollapsed) {
          e.preventDefault();
          store.toggleRightPane();
          return;
        }
        const curDraft = store.activeTabId ? (store.composerDrafts[store.activeTabId] ?? '') : '';
        if (store.activeTab?.running && !curDraft.trim()) {
          const now = Date.now();
          if (now - store.lastEscAt <= 1000) {
            store.lastEscAt = 0;
            store.stopTurn(store.activeTab.id);
          } else {
            store.lastEscAt = now;
          }
          return;
        }
      }

      // Alt+1..4 and Alt+` layout hotkeys (WIN-10; never numpad, ignore auto-repeat)
      if (e.altKey && !e.ctrlKey && !e.metaKey) {
        if (!e.repeat && !e.code.startsWith('Numpad')) {
          if (e.key === '1') {
            e.preventDefault();
            store.applyPreset('C');
            return;
          }
          if (e.key === '2') {
            e.preventDefault();
            store.applyPreset('LCR');
            return;
          }
          if (e.key === '3') {
            e.preventDefault();
            store.applyPreset('LC');
            return;
          }
          if (e.key === '4') {
            e.preventDefault();
            store.applyPreset('CR');
            return;
          }
          if (e.code === 'Backquote') {
            e.preventDefault();
            store.cyclePreset(e.shiftKey);
            return;
          }
        }
        if (!inTerminal && e.key.toLowerCase() === 'f' && !e.shiftKey) {
          e.preventDefault();
          store.fileMenuOpen = !store.fileMenuOpen;
          return;
        }
        // M3: Permission & Question hotkeys (PRM-04, ASK-04, ASK-06)
        const activeSid = store.activeTab?.id;
        if (activeSid && !e.shiftKey) {
          const ak = e.key.toLowerCase();
          const perms = store.getActivePermissions(activeSid);
          const ask = store.getActiveAsk(activeSid);
          if (ak === 'o' && perms.length > 0) {
            e.preventDefault();
            store.answerPermission(perms[0].id, perms[0].requestId, 'once');
            return;
          }
          if (ak === 'd' && perms.length > 0) {
            e.preventDefault();
            store.answerPermission(perms[0].id, perms[0].requestId, 'deny');
            return;
          }
          if (ak === 's') {
            if (ask) {
              e.preventDefault();
              store.skipAsk(ask);
              return;
            }
            if (perms.length > 0 && perms[0].options.includes('allow_always')) {
              e.preventDefault();
              store.answerPermission(perms[0].id, perms[0].requestId, 'session');
              return;
            }
          }
          if (ak === 'r' && ask && ask.recommend && ask.recommend >= 1 && ask.recommend <= ask.choices.length) {
            const recChoice = ask.choices[ask.recommend - 1];
            if (!isDestructiveChoice(recChoice)) {
              e.preventDefault();
              store.answerAsk(ask, recChoice);
              return;
            }
          }
        }
      }

      // F6 / Shift+F6 pane focus cycle (A11Y-01)
      if (e.key === 'F6' && !e.ctrlKey && !e.altKey && !e.metaKey) {
        e.preventDefault();
        store.cyclePaneFocus(e.shiftKey);
        return;
      }

      if (e.key === 'F1' && !e.ctrlKey && !e.altKey && !e.shiftKey) {
        e.preventDefault();
        store.runCommand('help.guide');
        return;
      }

      // Primary modifier shortcuts (Ctrl on Windows/Linux, Cmd or Ctrl on macOS)
      const isMac = isMacPlatform();
      const primaryMod = isMac
        ? (e.metaKey && !e.ctrlKey) || (e.ctrlKey && !e.metaKey)
        : e.ctrlKey && !e.metaKey;
      if (primaryMod) {
        if (e.altKey && !e.shiftKey && e.key.toLowerCase() === 'b') {
          e.preventDefault();
          store.toggleRightPane();
          return;
        }
        if (!e.altKey) {
          const k = e.key.toLowerCase();
          // On macOS, let Cmd+Q quit the app natively and use Cmd+W to close the active tab
          if (isMac && e.metaKey && k === 'q' && !e.shiftKey) {
            return;
          }
          if (isMac && e.metaKey && k === 'w' && !e.shiftKey) {
            e.preventDefault();
            if (store.activeTabId) store.closeTab(store.activeTabId);
            return;
          }
          if (k === 'f' && !e.shiftKey) {
            if (store.activeTab?.kind === 'session') {
              e.preventDefault();
              store.findOpen = true;
              return;
            }
          }
          if (k === 'l' && !e.shiftKey && !inTerminal) {
            e.preventDefault();
            composerEl?.focus();
            return;
          }
          if (k === 'b' && !e.shiftKey) {
            e.preventDefault();
            store.toggleLeftPane();
            return;
          }
          if (k === 'p' && e.shiftKey) {
            e.preventDefault();
            store.cyclePolicy();
            return;
          }
          if (k === 'm' && e.shiftKey) {
            e.preventDefault();
            store.toggleMaximize();
            return;
          }
          if (k === 'n' && !e.shiftKey) {
            e.preventDefault();
            store.openNewDraft();
            return;
          }
          if (k === 'q' && !e.shiftKey) {
            e.preventDefault();
            if (store.activeTabId) store.closeTab(store.activeTabId);
            return;
          }
          if (k === 't' && e.shiftKey) {
            e.preventDefault();
            store.reopenClosedTab();
            return;
          }
          if (e.key === 'F1') {
            e.preventDefault();
            store.toggleRibbonCollapsed();
            return;
          }
          if (e.key === ',' && !e.shiftKey) {
            e.preventDefault();
            store.runCommand('file.settings');
            return;
          }
          if (e.key === '/' && !e.shiftKey) {
            e.preventDefault();
            store.runCommand('help.shortcuts');
            return;
          }
          if (k === 'j') {
            e.preventDefault();
            if (store.attentionOpen) {
              attentionDrawerRef?.stepSelection(e.shiftKey);
            } else {
              store.attentionOpen = true;
            }
            return;
          }
          if (k === 'k' && !e.shiftKey) {
            e.preventDefault();
            store.runCommand('palette.open');
            return;
          }
          if (e.key === 'Tab') {
            e.preventDefault();
            store.cycleTabBy(e.shiftKey ? -1 : 1);
            return;
          }
          if (e.shiftKey && (e.key === 'PageUp' || e.key === 'PageDown')) {
            e.preventDefault();
            store.moveActiveTabBy(e.key === 'PageUp' ? -1 : 1);
            return;
          }
          if (!e.shiftKey && e.key >= '1' && e.key <= '9') {
            e.preventDefault();
            store.selectTabDigit(Number(e.key));
            return;
          }
          if (e.key === '=' || e.key === '+') {
            e.preventDefault();
            store.zoomStep(1);
            return;
          }
          if (e.key === '-') {
            e.preventDefault();
            store.zoomStep(-1);
            return;
          }
          if (e.key === '0') {
            e.preventDefault();
            store.zoomReset();
            return;
          }
        }
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('resize', onResize);
      window.removeEventListener('keydown', onKeyDown);
    };
  });

  function startSplitDrag(side: 'left' | 'right', e: MouseEvent) {
    e.preventDefault();
    store.draggingSplitter = side;
    const onMove = (ev: MouseEvent) => {
      if (side === 'left') {
        store.setLeftWidth(ev.clientX);
      } else {
        store.setRightWidth(window.innerWidth - ev.clientX);
      }
    };
    const onUp = () => {
      store.draggingSplitter = null;
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }

  let gridCols = $derived.by(() => {
    const l = store.layout;
    const leftTrack = l.leftInGrid ? `${l.leftWidth}px` : `${RAIL_WIDTH}px`;
    const leftSplit = l.leftInGrid ? `${SPLITTER_WIDTH}px` : '0px';
    const rightSplit = l.rightInGrid ? `${SPLITTER_WIDTH}px` : '0px';
    const rightTrack = l.rightInGrid
      ? `${l.rightWidth}px`
      : store.rightCollapsed
        ? '22px'
        : '0px';
    return `${leftTrack} ${leftSplit} minmax(0, 1fr) ${rightSplit} ${rightTrack}`;
  });
</script>

<div
  class="app"
  class:has-banner={store.setupBannerVisible}
  class:resizing={store.draggingSplitter !== null}
>
  <Ribbon />
  <FileMenu />

  {#if store.setupBannerVisible}
    <div class="setup-banner cz" role="status">
      <Icon name="settings" size={14} />
      <span class="sb-msg">{store.setupBannerMessage}</span>
      <button type="button" class="banner-btn primary" onclick={() => store.runCommand('help.doctor')}>
        Finish setup
      </button>
      <button type="button" class="banner-btn" onclick={() => store.dismissSetupBanner()}>
        Not now
      </button>
    </div>
  {/if}

  <main class="panes" style="grid-template-columns:{gridCols}">
    <!-- Left slot: in-grid pane or 40 px rail -->
    {#if store.layout.leftInGrid}
      <LeftPane />
    {:else}
      <LeftPane asRail={true} />
    {/if}

    <!-- Left splitter -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="splitter"
      class:hidden={!store.layout.leftInGrid}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the left pane"
      aria-valuenow={store.leftWidth}
      tabindex={store.layout.leftInGrid ? 0 : -1}
      onmousedown={(e) => store.layout.leftInGrid && startSplitDrag('left', e)}
      onkeydown={(e) => {
        if (e.key === 'ArrowLeft') store.setLeftWidth(store.leftWidth - 20);
        if (e.key === 'ArrowRight') store.setLeftWidth(store.leftWidth + 20);
      }}
    ></div>

    <!-- Centre pane -->
    <section class="centre" data-pane="centre" aria-label="Conversation">
      <TabStrip />
      {#if store.accountConflict}
        {@const ac = store.accountConflict}
        <div class="conflict-banner" role="alert">
          <span class="cb-msg">
            Active credential changed externally from <strong>{ac.previousLabel}</strong> to <strong>{ac.externalLabel}</strong>.
          </span>
          <button
            type="button"
            class="cb-btn primary"
            disabled={store.accountBusy}
            onclick={() => store.resolveAccountConflict('restore')}
          >
            Restore {ac.previousLabel}
          </button>
          <button
            type="button"
            class="cb-btn"
            disabled={store.accountBusy}
            onclick={() => store.resolveAccountConflict('keep')}
          >
            Keep {ac.externalLabel}
          </button>
        </div>
      {/if}
      <div class="centre-body">
        {#if store.fatalError}
          <div class="fatal-box">
            <h2>Startup error</h2>
            <p>{store.fatalError}</p>
          </div>
        {:else if store.activeTab && (store.activeTab.kind === 'session' || store.activeTab.kind === 'draft')}
          {@const activeId = store.activeTab.id}
          <ConversationView
            tab={store.activeTab}
            onInsertIntoPrompt={(snippet) => {
              const cur = store.composerDrafts[activeId] ?? '';
              store.setComposerDraft(activeId, cur ? `${cur}\n${snippet}` : snippet);
              composerEl?.focus();
            }}
          />
          <Composer
            tab={store.activeTab}
            bind:text={() => store.composerDrafts[activeId] ?? '', (v) => store.setComposerDraft(activeId, v)}
            bind:textareaEl={composerEl}
          />
        {:else if store.activeTab?.kind === 'terminal'}
          {#key store.activeTab.id}
            {#await import('./components/TerminalTab.svelte') then { default: TerminalTab }}
              <TerminalTab tab={store.activeTab} />
            {/await}
          {/key}
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'connectors'}
          <ConnectorsEditor />
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'settings'}
          {#await import('./components/SettingsView.svelte') then { default: SettingsView }}
            <SettingsView />
          {/await}
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'shortcuts'}
          <ShortcutsView />
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'skills'}
          {#await import('./components/SkillsHubView.svelte') then { default: SkillsHubView }}
            <SkillsHubView mode="skills" />
          {/await}
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'agents'}
          {#await import('./components/SkillsHubView.svelte') then { default: SkillsHubView }}
            <SkillsHubView mode="agents" />
          {/await}
        {:else if store.activeTab?.kind === 'view' && store.activeTab.viewId === 'doctor'}
          {#await import('./components/DoctorView.svelte') then { default: DoctorView }}
            <DoctorView />
          {/await}
        {:else if store.activeTab}
          <div class="tab-placeholder">
            <h2>{store.activeTab.title}</h2>
            <p class="dim">
              View: {store.activeTab.viewId} (arrives in its assigned milestone).
            </p>
          </div>
        {:else}
          <div class="empty-home">
            <h2>Omega Agent</h2>
            <p>Pick a session under Sessions on the left, or start a new one.</p>
            <button type="button" class="home-new-btn" onclick={() => store.openNewDraft()}>
              <Icon name="add" size={14} />
              <span>New session</span>
            </button>
            {#if store.showStartHere}
              <StartHereCard
                steps={store.getStartHereSteps()}
                onStepAction={(step) => store.handleStartHereAction(step)}
                onHide={() => (store.showStartHere = false)}
              />
            {:else}
              <p class="dim">Go to… (Ctrl+K) › Start here shows the first-run checklist again.</p>
            {/if}
          </div>
        {/if}
      </div>
    </section>

    <!-- Right splitter -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="splitter"
      class:hidden={!store.layout.rightInGrid}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the right pane"
      aria-valuenow={store.rightWidth}
      tabindex={store.layout.rightInGrid ? 0 : -1}
      onmousedown={(e) => store.layout.rightInGrid && startSplitDrag('right', e)}
      onkeydown={(e) => {
        if (e.key === 'ArrowLeft') store.setRightWidth(store.rightWidth + 20);
        if (e.key === 'ArrowRight') store.setRightWidth(store.rightWidth - 20);
      }}
    ></div>

    <!-- Right pane in-grid (or 22 px collapsed edge strip, never overlapping centre/ribbon) -->
    {#if store.layout.rightInGrid}
      <RightPane />
    {:else if store.rightCollapsed}
      <RightPane collapsedEdge={true} />
    {:else}
      <div></div>
    {/if}

    <!-- Overlay drawers at medium/narrow breakpoints (WIN-06) -->
    {#if store.layout.leftAsDrawer || store.layout.rightAsDrawer}
      <div
        class="drawer-scrim"
        role="presentation"
        onclick={() => {
          if (store.layout.leftAsDrawer) store.toggleLeftPane();
          if (store.layout.rightAsDrawer) store.toggleRightPane();
        }}
      ></div>
    {/if}
    {#if store.layout.leftAsDrawer}
      <div class="drawer drawer-left" style="width:{store.layout.leftWidth}px">
        <LeftPane />
      </div>
    {/if}
    {#if store.layout.rightAsDrawer}
      <div class="drawer drawer-right" style="width:{store.layout.rightWidth}px">
        <RightPane />
      </div>
    {/if}
  </main>

  <StatusBar />

  {#if store.draggingSplitter !== null}
    <div class="drag-shield" role="presentation"></div>
  {/if}

  {#if store.toast}
    <div
      class="toast cz"
      class:ok={store.toast.severity === 'ok'}
      class:warn={store.toast.severity === 'warn'}
      class:error={store.toast.severity === 'error'}
      role="status"
    >
      <span class="toast-msg">{store.toast.text}</span>
      {#if store.toast.actionLabel && store.toast.onAction}
        <button
          type="button"
          class="toast-act"
          onclick={() => {
            const fn = store.toast?.onAction;
            store.dismissToast();
            fn?.();
          }}
        >
          {store.toast.actionLabel}
        </button>
      {/if}
      <button type="button" class="toast-x" aria-label="Dismiss toast" onclick={() => store.dismissToast()}>
        ×
      </button>
    </div>
  {/if}

  {#if store.attentionOpen}
    <AttentionDrawer
      bind:this={attentionDrawerRef}
      rows={store.getAttentionRows()}
      uiMode={store.uiMode}
      onAction={(row) => store.runAttentionAction(row)}
      onClose={() => (store.attentionOpen = false)}
    />
  {/if}

  {#if store.hintsOpen}
    <HintCard
      hints={store.getStartupHints()}
      onSeen={(id) => store.markHintSeen(id)}
      onDismiss={(dontShow) => store.dismissHints(dontShow)}
    />
  {/if}

  {#if store.whatsNewOpen}
    <WhatsNewModal
      fromVersion={store.upgradedFromVersion}
      toVersion={store.version}
      onShowTopic={() => {
        store.whatsNewOpen = false;
        store.toggleRightPane('help');
      }}
      onReleaseNotes={() => {
        store.whatsNewOpen = false;
        store.toggleRightPane('help');
      }}
      onClose={() => (store.whatsNewOpen = false)}
    />
  {/if}

  {#if store.paletteOpen}
    <CommandPalette onClose={() => (store.paletteOpen = false)} />
  {/if}

  {#if store.automationsOpen}
    <AutomationsModal onClose={() => (store.automationsOpen = false)} />
  {/if}

  {#if store.profileImportOpen}
    <ProfileImportModal onClose={() => (store.profileImportOpen = false)} />
  {/if}

  {#if store.setupWizardOpen}
    {#await import('./components/SetupWizard.svelte') then { default: SetupWizard }}
      <SetupWizard onClose={() => (store.setupWizardOpen = false)} />
    {/await}
  {/if}

  {#if store.linkContextMenu}
    {@const lcm = store.linkContextMenu}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="link-ctx-backdrop"
      onclick={() => store.closeLinkContextMenu()}
      oncontextmenu={(e) => {
        e.preventDefault();
        store.closeLinkContextMenu();
      }}
    ></div>
    <div class="link-ctx-anchor" style={`left:${lcm.x}px;top:${lcm.y}px`}>
      <div class="link-ctx-menu cz" role="menu" aria-label="Link actions">
        <button
          type="button"
          class="link-ctx-item"
          role="menuitem"
          onclick={() => {
            const item = lcm;
            store.closeLinkContextMenu();
            store.openOutsideOfOmega(item.href, item.cwd);
          }}
        >
          <span>↗ Open outside of Omega</span>
        </button>
        <button
          type="button"
          class="link-ctx-item"
          role="menuitem"
          onclick={() => {
            const item = lcm;
            store.closeLinkContextMenu();
            store.openLink(item.href, item.label, item.cwd, item.sessionId);
          }}
        >
          <span>◫ Open in Right Pane</span>
        </button>
        <button
          type="button"
          class="link-ctx-item"
          role="menuitem"
          onclick={() => {
            const href = lcm.href;
            store.closeLinkContextMenu();
            navigator.clipboard?.writeText(href).catch(() => {});
            store.showToast('Link copied.', 'ok');
          }}
        >
          <span>⧉ Copy link</span>
        </button>
      </div>
    </div>
  {/if}

  {#if store.modal}
    <ModalDialog config={store.modal} />
  {/if}

  {#if store.showSplash}
    <SplashOverlay version={store.version} engineName={store.engineName} />
  {/if}

  <!-- A11Y-05: Two screen-reader live regions -->
  <div class="sr-only" aria-live="polite" aria-atomic="true">{store.srPolite}</div>
  <div class="sr-only" aria-live="assertive" aria-atomic="true">{store.srAssertive}</div>
</div>

<style>
  .app {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-rows: auto 1fr auto;
    overflow: hidden;
    background: var(--bg);
    color: var(--fg);
  }
  .app.has-banner {
    grid-template-rows: auto auto 1fr auto;
  }
  .app.resizing {
    cursor: col-resize;
    user-select: none;
  }
  .setup-banner {
    height: 32px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    background: var(--warnbox-bg);
    color: var(--warnbox-fg);
    border-bottom: 1px solid var(--warnbox-line);
    font-size: 12px;
  }
  .sb-msg {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .banner-btn {
    padding: 2px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
  }
  .banner-btn.primary {
    background: var(--acc2);
    color: var(--on-accent-strong);
    border-color: var(--acc2);
  }
  .panes {
    position: relative;
    display: grid;
    min-height: 0;
    overflow: hidden;
  }
  .splitter {
    background: var(--line);
    cursor: col-resize;
  }
  .splitter:hover {
    background: var(--acc);
  }
  .splitter.hidden {
    visibility: hidden;
    pointer-events: none;
  }
  .centre {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
  }
  .centre-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  .empty-home {
    margin: auto;
    text-align: center;
    padding: 24px;
    max-width: 460px;
  }
  .empty-home h2 {
    margin: 0 0 8px;
    font-size: 18px;
    font-weight: 600;
  }
  .empty-home p {
    margin: 4px 0;
  }
  .dim {
    color: var(--dim);
  }
  .home-new-btn {
    margin-top: 14px;
    padding: 6px 14px;
    border: 1px solid var(--acc2);
    border-radius: var(--radius);
    background: var(--acc2);
    color: var(--on-accent-strong);
    font-weight: 600;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .tab-placeholder,
  .fatal-box {
    padding: 20px 24px;
  }
  .tab-placeholder h2 {
    margin: 0 0 6px;
    font-size: 16px;
  }
  .drawer-scrim {
    position: absolute;
    inset: 0;
    z-index: 34;
    background: var(--backdrop-palette);
  }
  .drawer {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 35;
    background: var(--bg);
  }
  .drawer-left {
    left: 0;
    box-shadow: 8px 0 24px var(--shade-18);
  }
  .drawer-right {
    right: 0;
    border-left: 1px solid var(--line);
    box-shadow: -8px 0 24px var(--shade-18);
  }
  .drag-shield {
    position: fixed;
    inset: 0;
    z-index: 90;
    cursor: col-resize;
  }
  .toast {
    position: fixed;
    right: 14px;
    bottom: 34px;
    max-width: 440px;
    z-index: 80;
    padding: 8px 12px;
    background: var(--panel);
    color: var(--fg);
    border: 1px solid var(--line);
    border-left: 4px solid var(--acc);
    border-radius: 5px;
    box-shadow: 0 4px 14px var(--shade-25);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .toast.ok {
    border-left-color: var(--ok);
  }
  .toast.warn {
    border-left-color: var(--warn);
  }
  .toast.error {
    border-left-color: var(--err);
  }
  .toast-msg {
    flex: 1;
  }
  .toast-act {
    padding: 2px 8px;
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    color: var(--acc);
    font-weight: 600;
    cursor: pointer;
    font-size: 11.5px;
  }
  .toast-x {
    border: 0;
    background: transparent;
    cursor: pointer;
    padding: 0 3px;
  }
  .conflict-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    background: var(--warnbox-bg);
    color: var(--warnbox-fg);
    border-bottom: 1px solid var(--warnbox-line);
    font-size: 12px;
  }
  .cb-msg {
    flex: 1;
  }
  .cb-btn {
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    color: var(--fg);
    cursor: pointer;
    font-size: 11.5px;
  }
  .cb-btn.primary {
    background: var(--acc);
    color: var(--on-accent);
    border-color: var(--acc);
  }
  .link-ctx-backdrop {
    position: fixed;
    inset: 0;
    z-index: 440;
  }
  .link-ctx-anchor {
    position: fixed;
    z-index: 450;
  }
  .link-ctx-menu {
    min-width: 210px;
    padding: 4px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    box-shadow: 0 6px 20px var(--shade-20);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .link-ctx-item {
    width: 100%;
    text-align: left;
    padding: 6px 10px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--fg);
    font-size: 12.5px;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .link-ctx-item:hover {
    background: var(--hover);
  }
</style>
