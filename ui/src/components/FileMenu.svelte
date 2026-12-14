<script lang="ts">
  import { tick } from 'svelte';
  import { call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  let menuEl: HTMLDivElement | undefined = $state();

  $effect(() => {
    if (store.fileMenuOpen) {
      tick().then(() => {
        const first = menuEl?.querySelector<HTMLButtonElement>('[role="menuitem"]:not(:disabled)');
        first?.focus();
      });
    }
  });

  function onMenuKeyDown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    const items = Array.from(
      menuEl?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [],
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

  function run(id: string) {
    store.runCommand(id);
  }

  async function openRecent(path: string) {
    store.closeAllMenus();
    await call('open_workspace', { path }).catch((e) =>
      store.showToast(`Could not open folder: ${String(e)}`),
    );
  }
</script>

{#if store.fileMenuOpen}
  <div
    class="catcher"
    role="presentation"
    onclick={() => (store.fileMenuOpen = false)}
  ></div>
  <div bind:this={menuEl} class="file-menu cz" role="menu" aria-label="File" tabindex="-1" onkeydown={onMenuKeyDown}>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('session.new')}>
      <Icon name="add" size={16} />
      <span class="fm-lbl">New session</span>
      <kbd>Ctrl+N</kbd>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.open_folder')}>
      <Icon name="window_new" size={16} />
      <span class="fm-lbl">Open project folder…</span>
    </button>

    {#if store.recentWorkspaces.length > 0}
      <div class="fm-head">RECENT PROJECT FOLDERS</div>
      {#each store.recentWorkspaces as rec}
        <button type="button" class="fm-row" role="menuitem" onclick={() => openRecent(rec.path)}>
          <Icon name="folder" size={16} />
          <span class="fm-lbl">{rec.name}</span>
          <span class="fm-path" title={rec.path}>{rec.path}</span>
        </button>
      {/each}
    {/if}

    <div class="fm-sep" role="separator"></div>

    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.reveal_folder')}>
      <Icon name="folder_open" size={16} />
      <span class="fm-lbl">Go to the project folder</span>
    </button>
    <button
      type="button"
      class="fm-row"
      role="menuitem"
      disabled={!store.commandContext.hasActiveSession}
      onclick={() => run('file.copy_md')}
    >
      <Icon name="copy" size={16} />
      <span class="fm-lbl">Copy conversation as Markdown</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.profile_import')}>
      <Icon name="arrow_import" size={16} />
      <span class="fm-lbl">Import profile…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.profile_export')}>
      <Icon name="arrow_export" size={16} />
      <span class="fm-lbl">Export profile…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.backup')}>
      <Icon name="arrow_download" size={16} />
      <span class="fm-lbl">Backup state…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.restore')}>
      <Icon name="arrow_upload" size={16} />
      <span class="fm-lbl">Restore state…</span>
    </button>

    <div class="fm-sep" role="separator"></div>

    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.settings')}>
      <Icon name="settings" size={16} />
      <span class="fm-lbl">Settings…</span>
      <kbd>Ctrl+,</kbd>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('file.add_work_type')}>
      <Icon name="plug_connected" size={16} />
      <span class="fm-lbl">Add work type…</span>
    </button>

    <div class="fm-head">
      ANTIGRAVITY CLI ACCOUNT: {store.accountLogin ?? 'not signed in'}
    </div>
    {#if store.accountLogin}
      <button type="button" class="fm-row" role="menuitem" onclick={() => run('account.signout')}>
        <Icon name="sign_out" size={16} />
        <span class="fm-lbl">Sign out</span>
      </button>
    {:else}
      <button type="button" class="fm-row" role="menuitem" onclick={() => run('account.signin')}>
        <Icon name="person_circle" size={16} />
        <span class="fm-lbl">Sign in…</span>
      </button>
    {/if}
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('account.manage')}>
      <Icon name="settings" size={16} />
      <span class="fm-lbl">Manage accounts…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('account.secrets')}>
      <Icon name="key" size={16} />
      <span class="fm-lbl">Connector secrets…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('help.doctor')}>
      <Icon name="shield" size={16} />
      <span class="fm-lbl">Doctor…</span>
    </button>
    <button type="button" class="fm-row" role="menuitem" onclick={() => run('help.about')}>
      <Icon name="info" size={16} />
      <span class="fm-lbl">About Omega Agent</span>
    </button>

    <div class="fm-sep" role="separator"></div>

    <button type="button" class="fm-row danger" role="menuitem" onclick={() => run('file.exit')}>
      <Icon name="sign_out" size={16} />
      <span class="fm-lbl">Exit</span>
    </button>
  </div>
{/if}

<style>
  .catcher {
    position: fixed;
    inset: 0;
    z-index: 50;
  }
  .file-menu {
    position: fixed;
    top: 56px;
    left: 6px;
    width: 380px;
    max-height: calc(100vh - 76px);
    overflow-y: auto;
    z-index: 60;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--line);
    border-radius: 4px;
    box-shadow: 0 8px 24px var(--shade-18);
    padding: 4px 0;
  }
  .fm-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 14px;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .fm-row:hover:not(:disabled) {
    background: var(--hover);
  }
  .fm-row.danger:hover {
    background: var(--danger-fill);
    color: var(--on-color);
  }
  .fm-lbl {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fm-path {
    max-width: 170px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--dim);
    font-size: 11px;
  }
  .fm-row kbd {
    color: var(--dim);
    font-size: 11px;
  }
  .fm-head {
    padding: 8px 14px 4px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.5px;
    color: var(--dim);
    text-transform: uppercase;
  }
  .fm-sep {
    height: 1px;
    margin: 4px 10px;
    background: var(--line);
  }
</style>
