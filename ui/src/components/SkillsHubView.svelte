<script lang="ts">
  import { onMount } from 'svelte';
  import { call, pickDialog } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  interface Props {
    mode?: 'skills' | 'agents';
  }
  let { mode = 'skills' }: Props = $props();

  let skills = $state<{ id: string; name: string; description: string; version: string; scope: string; path: string; hasRequirements: boolean }[]>([]);
  let backups = $state<{ name: string; batch: string; path: string }[]>([]);
  let agents = $state<{ id: string; name: string; description: string; scope: string; path: string }[]>([]);
  let filter = $state('');

  async function loadAll() {
    const [sk, bk, ag] = await Promise.all([
      call<typeof skills>('skills_list').catch(() => []),
      call<typeof backups>('skills_backups').catch(() => []),
      call<typeof agents>('custom_agents_list').catch(() => []),
    ]);
    skills = Array.isArray(sk) ? sk : [];
    backups = Array.isArray(bk) ? bk : [];
    agents = Array.isArray(ag) ? ag : [];
  }

  onMount(loadAll);

  async function installFromFolder() {
    const picked = await pickDialog('folder', store.workspace, 'Select skill folder');
    const folder = picked[0];
    if (!folder) return;
    try {
      const res = await call<{ name?: string; needsDeps?: { file?: string } | null }>('skills_source_install', {
        path: folder,
        replace: true,
      });
      await loadAll();
      const extra = res?.needsDeps?.file ? ` Note: includes ${res.needsDeps.file} (install packages manually).` : '';
      store.showToast(`Installed skill "${res?.name ?? 'skill'}".${extra}`, 'ok');
    } catch (e) {
      store.showToast(`Skill install failed: ${String(e)}`, 'error');
    }
  }

  async function uninstallSkill(name: string) {
    try {
      await call('skills_uninstall', { name });
      await loadAll();
      store.showToast(`Moved "${name}" to skills-backup.`, 'info');
    } catch (e) {
      store.showToast(`Could not remove skill: ${String(e)}`, 'error');
    }
  }

  async function restoreBackup(b: { name: string; path: string }) {
    try {
      await call('skills_restore', { name: b.name, path: b.path });
      await loadAll();
      store.showToast(`Restored "${b.name}".`, 'ok');
    } catch (e) {
      store.showToast(`Restore failed: ${String(e)}`, 'error');
    }
  }

  let visibleSkills = $derived(
    skills.filter((s) =>
      !filter.trim() || `${s.name} ${s.description}`.toLowerCase().includes(filter.trim().toLowerCase()),
    ),
  );
</script>

<div class="sk-wrap">
  {#if mode === 'skills'}
    <header class="sk-head">
      <div>
        <h2>Skills hub ({skills.length})</h2>
        <p class="dim">Discovered from ~\.gemini\skills\ and workspace .agents\skills\.</p>
      </div>
      <div class="sk-acts">
        <input type="text" class="sk-in" bind:value={filter} placeholder="Filter skills…" />
        <button type="button" class="sk-btn primary" onclick={installFromFolder}>Install from folder…</button>
        <button type="button" class="sk-btn" onclick={loadAll}>↻ Refresh</button>
      </div>
    </header>

    <div class="sk-list">
      {#each visibleSkills as sk (sk.path)}
        <article class="sk-card">
          <div class="sk-row">
            <div>
              <strong>{sk.name}</strong>
              {#if sk.version}<span class="dim"> v{sk.version}</span>{/if}
              <span class="sk-tag">{sk.scope}</span>
            </div>
            <div class="sk-acts">
              <button
                type="button"
                class="sk-btn"
                onclick={() => call('reveal', { path: sk.path }).catch(() => {})}
              >
                Reveal
              </button>
              {#if sk.scope === 'global'}
                <button type="button" class="sk-btn danger" onclick={() => uninstallSkill(sk.id)}>
                  Move to backup
                </button>
              {/if}
            </div>
          </div>
          {#if sk.description}
            <p class="dim">{sk.description}</p>
          {/if}
        </article>
      {/each}
    </div>

    {#if backups.length > 0}
      <section class="sk-bak">
        <h3>Backed-up skills</h3>
        {#each backups as b (b.path)}
          <div class="sk-row">
            <span>{b.name} <span class="dim">({b.batch})</span></span>
            <button type="button" class="sk-btn" onclick={() => restoreBackup(b)}>Restore</button>
          </div>
        {/each}
      </section>
    {/if}
  {:else}
    <header class="sk-head">
      <div>
        <h2>Custom agents ({agents.length})</h2>
        <p class="dim">Discovered from ~\.gemini\agents\ and workspace .agents\.</p>
      </div>
      <button type="button" class="sk-btn" onclick={loadAll}>↻ Refresh</button>
    </header>
    {#if agents.length === 0}
      <div class="sk-empty">No custom agent markdown definitions found yet.</div>
    {:else}
      <div class="sk-list">
        {#each agents as ag (ag.path)}
          <article class="sk-card">
            <div class="sk-row">
              <strong>{ag.name}</strong>
              <span class="sk-tag">{ag.scope}</span>
            </div>
            {#if ag.description}<p class="dim">{ag.description}</p>{/if}
          </article>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .sk-wrap {
    flex: 1;
    overflow: auto;
    padding: 16px 20px;
    max-width: 860px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .sk-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
    flex-wrap: wrap;
  }
  .sk-head h2 {
    margin: 0;
    font-size: 16px;
  }
  .sk-head p {
    margin: 3px 0 0;
    font-size: 12px;
  }
  .sk-acts {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .sk-in {
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .sk-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .sk-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .sk-btn.danger {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .sk-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sk-card {
    padding: 10px 12px;
    border: 1px solid var(--line);
    background: var(--panel);
  }
  .sk-card p {
    margin: 4px 0 0;
    font-size: 12px;
  }
  .sk-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }
  .sk-tag {
    margin-left: 6px;
    padding: 1px 6px;
    border: 1px solid var(--line);
    font-size: 11px;
    color: var(--dim);
  }
  .sk-bak {
    padding: 10px 12px;
    border: 1px dashed var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sk-bak h3 {
    margin: 0;
    font-size: 12.5px;
  }
  .sk-empty {
    padding: 16px;
    border: 1px dashed var(--line);
    color: var(--dim);
    font-size: 12px;
    font-style: italic;
  }
</style>
