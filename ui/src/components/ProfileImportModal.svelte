<script lang="ts">
  import { call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  interface Props {
    onClose: () => void;
  }
  let { onClose }: Props = $props();

  interface ProfilePreview {
    name: string;
    exportedFrom: string;
    workTypes: {
      id: string;
      label: string;
      kind: string;
      source: string;
      program: string;
      status: 'new' | 'changed' | 'same';
      changedFields: string[];
      secretsCount: number;
    }[];
    instructionCategories: string[];
    hasTriageLabels: boolean;
  }

  let rawJson = $state('');
  let previewErr = $state('');
  let preview = $state<ProfilePreview | null>(null);
  let decisions = $state<Record<string, string>>({});
  let applyInstructions = $state(true);
  let applyTriageLabels = $state(true);

  async function inspectJson() {
    previewErr = '';
    preview = null;
    try {
      const res = await call<ProfilePreview>('profile_import_preview', { text: rawJson });
      preview = res;
      const nextDec: Record<string, string> = {};
      for (const wt of res.workTypes ?? []) {
        nextDec[wt.id] = wt.status === 'same' ? 'keep' : wt.status === 'changed' ? 'replace' : 'import';
      }
      decisions = nextDec;
    } catch (e) {
      previewErr = String(e);
    }
  }

  async function applyImport() {
    try {
      const res = await call<{ importedIds?: string[] }>('profile_import_apply', {
        text: rawJson,
        workTypeDecisions: decisions,
        applyInstructions,
        applyTriageLabels,
      });
      await store.refreshWorkTypes();
      store.showToast(
        `Profile imported (${res?.importedIds?.length ?? 0} work types added disabled and marked Needs review).`,
        'ok',
      );
      onClose();
    } catch (e) {
      previewErr = String(e);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<div class="pi-scrim" role="presentation" onclick={onClose}>
  <div class="pi-box" role="dialog" aria-modal="true" aria-label="Import profile" tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <header class="pi-head">
      <div>
        <h2>Import profile</h2>
        <p class="dim">Review every diff before applying. Imported connectors always start disabled and Needs review.</p>
      </div>
      <button type="button" class="pi-btn" onclick={onClose}>Close</button>
    </header>

    <textarea
      rows="6"
      class="pi-in mono"
      bind:value={rawJson}
      placeholder="Paste simple-harness-profile JSON here…"
      aria-label="Profile JSON"
    ></textarea>

    <div class="pi-acts">
      <button type="button" class="pi-btn primary" onclick={inspectJson}>Preview diff</button>
    </div>

    {#if previewErr}
      <div class="pi-err">{previewErr}</div>
    {/if}

    {#if preview}
      <section class="pi-diff">
        <div><strong>{preview.name}</strong> <span class="dim">({preview.exportedFrom})</span></div>
        {#if preview.workTypes.length > 0}
          <div class="pi-wt-list">
            {#each preview.workTypes as wt (wt.id)}
              <div class="pi-wt-row">
                <div class="pi-wt-info">
                  <strong>{wt.label}</strong>
                  <span class="pi-badge">{wt.status}</span>
                  <span class="pi-badge warn">Needs review</span>
                  <div class="dim mono">
                    {wt.id} · {wt.source} · {wt.program || '(no program)'}
                    {#if wt.changedFields.length > 0} · changed: {wt.changedFields.join(', ')}{/if}
                  </div>
                </div>
                <select
                  value={decisions[wt.id] ?? 'import'}
                  onchange={(e) => (decisions = { ...decisions, [wt.id]: (e.target as HTMLSelectElement).value })}
                >
                  {#if wt.status === 'new'}
                    <option value="import">Import (disabled)</option>
                    <option value="skip">Skip</option>
                  {:else}
                    <option value="replace">Replace mine</option>
                    <option value="keep">Keep mine</option>
                    <option value="copy">Import as a copy</option>
                  {/if}
                </select>
              </div>
            {/each}
          </div>
        {/if}

        <label class="pi-chk">
          <input type="checkbox" bind:checked={applyInstructions} />
          <span>Import instruction categories ({preview.instructionCategories.length})</span>
        </label>
        {#if preview.hasTriageLabels}
          <label class="pi-chk">
            <input type="checkbox" bind:checked={applyTriageLabels} />
            <span>Import triage labels</span>
          </label>
        {/if}

        <div class="pi-acts">
          <button type="button" class="pi-btn primary" onclick={applyImport}>Apply selected</button>
          <button type="button" class="pi-btn" onclick={onClose}>Cancel</button>
        </div>
      </section>
    {/if}
  </div>
</div>

<style>
  .pi-scrim {
    position: fixed;
    inset: 0;
    z-index: 65;
    background: var(--shade-2);
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .pi-box {
    width: min(740px, 92vw);
    max-height: 84vh;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: 0 12px 32px var(--shade-3);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
  }
  .pi-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
  }
  .pi-head h2 {
    margin: 0;
    font-size: 15px;
  }
  .pi-head p {
    margin: 2px 0 0;
    font-size: 12px;
  }
  .pi-in {
    width: 100%;
    padding: 6px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
  }
  .pi-err {
    padding: 6px 10px;
    border: 1px solid var(--err);
    color: var(--danger-text);
    font-size: 12px;
  }
  .pi-diff {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
    font-size: 12px;
  }
  .pi-wt-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .pi-wt-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
  }
  .pi-wt-info {
    min-width: 0;
    flex: 1;
  }
  .pi-badge {
    margin-left: 6px;
    padding: 1px 6px;
    border: 1px solid var(--line);
    font-size: 11px;
  }
  .pi-badge.warn {
    border-color: var(--warn);
    color: var(--warn);
  }
  .pi-chk {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .pi-acts {
    display: flex;
    gap: 6px;
  }
  .pi-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .pi-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
</style>
