<script lang="ts">
  import { onMount } from 'svelte';
  import { call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  interface Props {
    onClose: () => void;
  }
  let { onClose }: Props = $props();

  const STEPS = ['Welcome', 'Location', 'Check', 'Install', 'Connectors', 'Sign in', 'Finish'] as const;
  let stepIdx = $state(0);
  let dest = $state('');
  let addPath = $state(true);
  let startMenu = $state(true);
  let desktop = $state(false);
  let doctorCoreOk = $state(true);
  let doctorChecks = $state<{ id: string; label: string; status: string; detail: string }[]>([]);
  let installResult = $state<{ ok?: boolean; error?: string; copied?: number } | null>(null);
  let busy = $state(false);

  onMount(async () => {
    const info = await call<{ defaultDest?: string }>('installer_info').catch(() => null);
    if (info?.defaultDest) dest = info.defaultDest;
    await runChecks();
  });

  async function runChecks() {
    busy = true;
    try {
      const res = await call<{
        coreOk?: boolean;
        checks?: { id: string; label: string; status: string; detail: string }[];
      }>('doctor_run', { probeAcp: false }).catch(() => null);
      doctorCoreOk = Boolean(res?.coreOk);
      doctorChecks = Array.isArray(res?.checks) ? res.checks : [];
    } finally {
      busy = false;
    }
  }

  async function performInstall() {
    busy = true;
    installResult = null;
    try {
      installResult = await call<{ ok?: boolean; error?: string; copied?: number }>('installer_run', {
        dest,
        addPath,
        startMenu,
        desktop,
      });
    } catch (e) {
      installResult = { ok: false, error: String(e) };
    } finally {
      busy = false;
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<div class="sw-scrim" role="presentation">
  <div class="sw-box" role="dialog" aria-modal="true" aria-label="Simple Harness Setup" tabindex="-1">
    <header class="sw-head">
      <h2>Simple Harness Setup (v{store.version})</h2>
      <div class="sw-steps">
        {#each STEPS as s, i}
          <span class="sw-st" class:active={i === stepIdx} class:done={i < stepIdx}>
            {i + 1}. {s}
          </span>
        {/each}
      </div>
    </header>

    <div class="sw-body">
      {#if stepIdx === 0}
        <h3>Welcome to Simple Harness</h3>
        <p>Per-user desktop workplace for Antigravity CLI (agy). No administrator rights required.</p>
      {:else if stepIdx === 1}
        <h3>Install location</h3>
        <label class="sw-fld">
          <span>Destination folder (per-user HKCU)</span>
          <input type="text" bind:value={dest} />
        </label>
        <label class="sw-chk"><input type="checkbox" bind:checked={addPath} /> Add to user PATH</label>
        <label class="sw-chk"><input type="checkbox" bind:checked={startMenu} /> Create Start menu shortcut</label>
        <label class="sw-chk"><input type="checkbox" bind:checked={desktop} /> Create Desktop shortcut</label>
      {:else if stepIdx === 2}
        <h3>Prerequisites check</h3>
        {#each doctorChecks as c}
          <div class="sw-chk-row">
            <strong>[{c.status.toUpperCase()}] {c.label}</strong>
            <span class="dim">{c.detail}</span>
          </div>
        {/each}
        <button type="button" class="sw-btn" onclick={runChecks} disabled={busy}>Check again</button>
      {:else if stepIdx === 3}
        <h3>Install files</h3>
        <p class="mono dim">Target: {dest}</p>
        <button type="button" class="sw-btn primary" onclick={performInstall} disabled={busy || !doctorCoreOk}>
          {busy ? 'Installing…' : 'Install now'}
        </button>
        {#if installResult}
          <div class="sw-res">
            {installResult.ok ? `Installed cleanly (${installResult.copied ?? 0} files).` : `Install failed: ${installResult.error}`}
          </div>
        {/if}
      {:else if stepIdx === 4}
        <h3>Connectors (optional)</h3>
        <p>Import a profile or add work types anytime from Settings ▸ Connectors.</p>
        <button type="button" class="sw-btn" onclick={() => (store.profileImportOpen = true)}>
          Import a profile…
        </button>
      {:else if stepIdx === 5}
        <h3>Antigravity CLI sign-in</h3>
        <p>Engine: <strong>{store.engineName} {store.engineVersion ?? ''}</strong></p>
        {#if store.accountLogin}
          <p>
            Active account: <strong>{store.accountLabel || store.accountLogin}</strong>
            <span class="dim">({store.accountLogin})</span>
          </p>
        {/if}
        {#if store.accountProfiles.length > 1}
          <div class="sw-acts">
            {#each store.accountProfiles as prof (prof.id)}
              <button
                type="button"
                class="sw-btn"
                class:primary={prof.active}
                disabled={store.accountBusy || !prof.hasCredential}
                onclick={() => store.switchAccount(prof.id)}
              >
                {prof.label}
              </button>
            {/each}
          </div>
        {/if}
        <div class="sw-acts">
          <button type="button" class="sw-btn" onclick={() => store.runCommand('account.signin')}>
            {store.accountLogin ? 'Add another account…' : 'Sign in via agy…'}
          </button>
        </div>
      {:else}
        <h3>Ready to launch</h3>
        <div class="sw-acts">
          <button
            type="button"
            class="sw-btn"
            class:primary={store.uiMode === 'simple'}
            onclick={() => store.setUiMode('simple')}
          >
            Simple layout
          </button>
          <button
            type="button"
            class="sw-btn"
            class:primary={store.uiMode === 'power'}
            onclick={() => store.setUiMode('power')}
          >
            Power layout
          </button>
        </div>
      {/if}
    </div>

    <footer class="sw-foot">
      <button type="button" class="sw-btn" onclick={onClose}>Close</button>
      <div class="sw-acts">
        {#if stepIdx > 0}
          <button type="button" class="sw-btn" onclick={() => (stepIdx -= 1)}>Back</button>
        {/if}
        {#if stepIdx < STEPS.length - 1}
          <button
            type="button"
            class="sw-btn primary"
            disabled={stepIdx === 2 && !doctorCoreOk}
            onclick={() => (stepIdx += 1)}
          >
            Next
          </button>
        {:else}
          <button type="button" class="sw-btn primary" onclick={onClose}>Launch Simple Harness</button>
        {/if}
      </div>
    </footer>
  </div>
</div>

<style>
  .sw-scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    background: var(--shade-2);
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .sw-box {
    width: min(760px, 94vw);
    max-height: 86vh;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: 0 12px 32px var(--shade-3);
    display: flex;
    flex-direction: column;
  }
  .sw-head {
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bg2);
  }
  .sw-head h2 {
    margin: 0 0 8px;
    font-size: 15px;
  }
  .sw-steps {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 11.5px;
  }
  .sw-st {
    color: var(--dim);
  }
  .sw-st.active {
    color: var(--acc);
    font-weight: 700;
  }
  .sw-st.done {
    color: var(--ok);
  }
  .sw-body {
    flex: 1;
    padding: 16px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 12.5px;
  }
  .sw-body h3 {
    margin: 0;
    font-size: 14px;
  }
  .sw-fld {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .sw-fld input {
    padding: 5px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .sw-chk {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sw-chk-row {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 12px;
  }
  .sw-res {
    padding: 8px;
    border: 1px solid var(--line);
    background: var(--bg2);
  }
  .sw-foot {
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    background: var(--bg2);
    display: flex;
    justify-content: space-between;
  }
  .sw-acts {
    display: flex;
    gap: 6px;
  }
  .sw-btn {
    padding: 4px 12px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .sw-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
</style>
