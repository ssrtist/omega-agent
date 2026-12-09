<script lang="ts">
  import { onMount } from 'svelte';
  import { call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  interface Props {
    onClose: () => void;
  }
  let { onClose }: Props = $props();

  interface AutoItem {
    id: string;
    name: string;
    trigger: string;
    prompt: string;
    cwd: string;
    model: string;
    policy: string;
    intervalMinutes: number;
    dailyTime: string;
    chainFromSession: string;
    targetSession: string;
    paused: boolean;
    lastRunAt: number;
    history: { at: number; status: string; summary: string; sessionId: string }[];
  }

  let items = $state<AutoItem[]>([]);
  let creating = $state(false);
  let name = $state('');
  let trigger = $state<'manual' | 'interval' | 'daily' | 'chain'>('manual');
  let prompt = $state('');
  let intervalMinutes = $state(60);

  async function refresh() {
    const res = await call<AutoItem[]>('automations_list').catch(() => []);
    items = Array.isArray(res) ? res : [];
  }

  onMount(refresh);

  async function saveNew() {
    if (!name.trim() || !prompt.trim()) return;
    try {
      const res = await call<AutoItem[]>('automation_save', {
        item: {
          id: '',
          name: name.trim(),
          trigger,
          prompt: prompt.trim(),
          cwd: store.workspace,
          model: store.selectedModel || 'auto',
          policy: store.selectedPolicy,
          intervalMinutes: Number(intervalMinutes) || 60,
          dailyTime: '09:00',
          chainFromSession: '',
          targetSession: '',
          paused: false,
          lastRunAt: 0,
          history: [],
        },
      });
      items = Array.isArray(res) ? res : [];
      creating = false;
      name = '';
      prompt = '';
      store.startHereState = { ...store.startHereState, automationCreated: true };
      store.showToast('Automation saved.', 'ok');
    } catch (e) {
      store.showToast(`Could not save automation: ${String(e)}`, 'error');
    }
  }

  async function runNow(a: AutoItem) {
    onClose();
    store.openNewDraft();
    const id = store.activeTabId;
    if (id) {
      await store.sendFromComposer(id, a.prompt, 'send');
      await call('automation_record_run', {
        id: a.id,
        status: 'ok',
        summary: 'Started session run',
        sessionId: store.activeTabId ?? '',
      }).catch(() => {});
    }
  }

  async function togglePauseAll(paused: boolean) {
    const res = await call<AutoItem[]>('automations_pause_all', { paused }).catch(() => items);
    items = Array.isArray(res) ? res : items;
    store.showToast(paused ? 'Paused all automations.' : 'Resumed all automations.', 'info');
  }

  async function removeItem(id: string) {
    const res = await call<AutoItem[]>('automation_delete', { id }).catch(() => items);
    items = Array.isArray(res) ? res : items;
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<div class="am-scrim" role="presentation" onclick={onClose}>
  <div class="am-box" role="dialog" aria-modal="true" aria-label="Automations" tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <header class="am-head">
      <div>
        <h2>Automations ({items.length})</h2>
        <p class="dim">Scheduled, manual and chained prompts for this project folder.</p>
      </div>
      <div class="am-acts">
        <button type="button" class="am-btn primary" onclick={() => (creating = !creating)}>+ New automation</button>
        <button type="button" class="am-btn" onclick={() => togglePauseAll(true)}>Pause all</button>
        <button type="button" class="am-btn" onclick={() => togglePauseAll(false)}>Resume all</button>
        <button type="button" class="am-btn" onclick={onClose}>Close</button>
      </div>
    </header>

    {#if creating}
      <div class="am-form">
        <label>
          <span>Name</span>
          <input type="text" bind:value={name} placeholder="Morning status check" />
        </label>
        <label>
          <span>Trigger</span>
          <select bind:value={trigger}>
            <option value="manual">Manual</option>
            <option value="interval">Every N minutes</option>
            <option value="daily">Daily</option>
            <option value="chain">Chain after session finishes</option>
          </select>
        </label>
        {#if trigger === 'interval'}
          <label>
            <span>Interval (minutes)</span>
            <input type="number" min="5" max="1440" bind:value={intervalMinutes} />
          </label>
        {/if}
        <label>
          <span>Prompt</span>
          <textarea rows="3" bind:value={prompt} placeholder="Summarize recent commits and open TODOs."></textarea>
        </label>
        <div class="am-acts">
          <button type="button" class="am-btn primary" onclick={saveNew}>Save automation</button>
          <button type="button" class="am-btn" onclick={() => (creating = false)}>Cancel</button>
        </div>
      </div>
    {/if}

    <div class="am-list">
      {#if items.length === 0}
        <div class="am-empty">No automations configured in this workspace yet.</div>
      {:else}
        {#each items as a (a.id)}
          <article class="am-card">
            <div class="am-row">
              <div>
                <strong>{a.name}</strong>
                <span class="dim"> · {a.trigger}{a.paused ? ' · paused' : ''}</span>
              </div>
              <div class="am-acts">
                <button type="button" class="am-btn primary" onclick={() => runNow(a)}>Run now</button>
                <button type="button" class="am-btn danger" onclick={() => removeItem(a.id)}>Delete</button>
              </div>
            </div>
            <p class="dim">{a.prompt}</p>
            {#if a.history && a.history.length > 0}
              <div class="dim">Last run: {a.history[0].status} ({a.history[0].summary})</div>
            {/if}
          </article>
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .am-scrim {
    position: fixed;
    inset: 0;
    z-index: 65;
    background: var(--shade-2);
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .am-box {
    width: min(720px, 92vw);
    max-height: 82vh;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: 0 12px 32px var(--shade-3);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
  }
  .am-head,
  .am-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
    flex-wrap: wrap;
  }
  .am-head h2 {
    margin: 0;
    font-size: 15px;
  }
  .am-head p {
    margin: 2px 0 0;
    font-size: 12px;
  }
  .am-acts {
    display: flex;
    gap: 6px;
  }
  .am-form {
    padding: 10px 12px;
    border: 1px solid var(--line);
    background: var(--bg2);
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  .am-form label {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .am-form input,
  .am-form select,
  .am-form textarea {
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .am-list {
    flex: 1;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .am-card {
    padding: 10px 12px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 12px;
  }
  .am-card p {
    margin: 4px 0;
  }
  .am-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .am-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .am-btn.danger {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .am-empty {
    padding: 16px;
    border: 1px dashed var(--line);
    color: var(--dim);
    font-size: 12px;
    font-style: italic;
  }
</style>
