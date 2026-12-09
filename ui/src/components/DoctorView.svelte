<script lang="ts">
  import { onMount } from 'svelte';
  import { call, pickDialog } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  interface DoctorCheck {
    id: string;
    label: string;
    core: boolean;
    status: 'ok' | 'warn' | 'fail' | 'info';
    detail: string;
    fix: { kind: string; id?: string; label: string; target?: string } | null;
  }

  let checks = $state<DoctorCheck[]>([]);
  let coreOk = $state(true);
  let loading = $state(false);
  let updateMsg = $state('');
  let includeWorkCaches = $state(false);
  let backupMsg = $state('');

  async function runDoctor() {
    loading = true;
    try {
      const res = await call<{ checks?: DoctorCheck[]; coreOk?: boolean }>('doctor_run', {
        probeAcp: true,
      }).catch(() => null);
      if (res) {
        checks = Array.isArray(res.checks) ? res.checks : [];
        coreOk = Boolean(res.coreOk);
      }
    } finally {
      loading = false;
    }
  }

  onMount(runDoctor);

  async function handleFix(fix: NonNullable<DoctorCheck['fix']>) {
    if (fix.kind === 'connectors') {
      store.openSettingsPage('connectors');
    } else if (fix.kind === 'action' && fix.id === 'agy-login') {
      await call('agy_login').catch(() => {});
    } else if (fix.kind === 'link' && fix.target) {
      store.openLink(fix.target, fix.label);
    }
  }

  async function checkUpdates() {
    updateMsg = 'Checking…';
    type UpdateRes = {
      configured?: boolean;
      message?: string;
      newer?: boolean;
      latest?: string;
      applyBlocked?: string;
      error?: string;
    };
    const res: UpdateRes = await call<UpdateRes>('update_check').catch(
      (e): UpdateRes => ({ error: String(e), configured: true }),
    );
    if (res?.error) {
      updateMsg = res.error;
    } else if (!res?.configured) {
      updateMsg = res?.message || 'Updates are not configured';
    } else if (res.newer) {
      updateMsg = res.applyBlocked
        ? `Version ${res.latest} found, blocked: ${res.applyBlocked}`
        : `New version ${res.latest} is available.`;
    } else {
      updateMsg = `Simple Harness v${store.version} is up to date.`;
    }
  }

  async function runBackup() {
    backupMsg = 'Creating backup…';
    try {
      const res = await call<{ path?: string; files?: number }>('state_backup', {
        includeWorkCaches,
      });
      backupMsg = `Backed up ${res?.files ?? 0} files to ${res?.path ?? ''}`;
      store.showToast(backupMsg, 'ok');
    } catch (e) {
      backupMsg = `Backup failed: ${String(e)}`;
    }
  }

  async function runRestore() {
    const picked = await pickDialog('file', store.shHome, 'Select Simple Harness backup zip');
    const zipPath = picked[0];
    if (!zipPath) return;
    try {
      const res = await call<{ files?: number; guard?: string }>('state_restore', {
        path: zipPath,
      });
      store.showToast(
        `Restored ${res?.files ?? 0} files (safety backup at ${res?.guard ?? ''}). Restarting…`,
        'ok',
      );
      await store.requestClose('restart');
    } catch (e) {
      store.showToast(`Restore failed: ${String(e)}`, 'error');
    }
  }
</script>

<div class="doc-wrap">
  <header class="doc-head">
    <div>
      <h2>Doctor &amp; Diagnostics</h2>
      <p class="dim">
        {coreOk ? 'All core requirements are ready.' : 'One or more core checks need attention.'}
      </p>
    </div>
    <div class="doc-acts">
      <button type="button" class="d-btn primary" disabled={loading} onclick={runDoctor}>
        {loading ? 'Checking…' : '↻ Re-check'}
      </button>
      <button type="button" class="d-btn" onclick={() => store.runCommand('account.signin')}>
        Sign in via agy…
      </button>
    </div>
  </header>

  <div class="doc-list">
    {#each checks as chk (chk.id)}
      <article class="doc-row">
        <span class="d-st" class:ok={chk.status === 'ok'} class:warn={chk.status === 'warn'} class:fail={chk.status === 'fail'}>
          {chk.status.toUpperCase()}
        </span>
        <div class="d-info">
          <strong>{chk.label}{#if chk.core} <span class="dim">(core)</span>{/if}</strong>
          <div class="dim">{chk.detail}</div>
        </div>
        {#if chk.fix}
          <button type="button" class="d-btn" onclick={() => chk.fix && handleFix(chk.fix)}>
            {chk.fix.label}
          </button>
        {/if}
      </article>
    {/each}
  </div>

  <section class="doc-sec">
    <h3>Updates</h3>
    <div class="doc-acts">
      <button type="button" class="d-btn" onclick={checkUpdates}>Check for updates</button>
      {#if updateMsg}
        <span class="dim">{updateMsg}</span>
      {/if}
    </div>
  </section>

  <section class="doc-sec">
    <h3>Backup &amp; Restore state</h3>
    <p class="dim">Secrets live in Windows Credential Manager and are never included in backups.</p>
    <label class="d-chk">
      <input type="checkbox" bind:checked={includeWorkCaches} />
      <span>Include work caches (DPAPI-encrypted; readable only by this Windows user on this PC)</span>
    </label>
    <div class="doc-acts">
      <button type="button" class="d-btn primary" onclick={runBackup}>Backup state…</button>
      <button type="button" class="d-btn" onclick={runRestore}>Restore state…</button>
    </div>
    {#if backupMsg}
      <div class="dim mono">{backupMsg}</div>
    {/if}
  </section>
</div>

<style>
  .doc-wrap {
    flex: 1;
    overflow: auto;
    padding: 16px 20px;
    max-width: 860px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .doc-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
    flex-wrap: wrap;
  }
  .doc-head h2,
  .doc-sec h3 {
    margin: 0;
  }
  .doc-head h2 {
    font-size: 16px;
  }
  .doc-sec h3 {
    font-size: 13.5px;
  }
  .doc-head p,
  .doc-sec p {
    margin: 3px 0 0;
    font-size: 12px;
  }
  .doc-acts {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .doc-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .doc-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 12.5px;
  }
  .d-st {
    min-width: 48px;
    text-align: center;
    padding: 2px 6px;
    font-size: 11px;
    font-weight: 700;
    border: 1px solid var(--line);
  }
  .d-st.ok {
    color: var(--ok);
    border-color: var(--ok);
  }
  .d-st.warn {
    color: var(--warn);
    border-color: var(--warn);
  }
  .d-st.fail {
    color: var(--danger-text);
    border-color: var(--err);
  }
  .d-info {
    flex: 1;
    min-width: 0;
  }
  .doc-sec {
    padding: 12px 14px;
    border: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  .d-chk {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .d-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .d-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
</style>
