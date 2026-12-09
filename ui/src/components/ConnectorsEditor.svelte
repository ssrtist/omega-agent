<script lang="ts">
  import { call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';

  let editing = $state(false);
  let editId = $state('');
  let editLabel = $state('');
  let editKind = $state<'list' | 'email' | 'messages'>('list');
  let editSource = $state<'cli' | 'web'>('cli');
  let editPlacement = $state<'section' | 'myItems'>('section');
  let editCommand = $state('python');
  let editArgsText = $state('');
  let editCwd = $state('');
  let editVerbStyle = $state<'none' | 'subcommand'>('none');
  let editRefresh = $state(15);
  let editBudget = $state(90);
  let editSecretName = $state('');
  let editWebUrl = $state('');
  let editWebFormat = $state<'json' | 'csv' | 'html-table' | 'html-links'>('json');
  let editWebRowsPath = $state('$.items');
  let editWebVerbsJson = $state('');
  let editApprove = $state(true);
  let formError = $state('');
  let testOutput = $state('');

  // Secret paste input per typeId:secretName (cleared immediately on save, ACC-08)
  let secretDrafts = $state<Record<string, string>>({});

  function startNew() {
    editing = true;
    editId = '';
    editLabel = '';
    editKind = 'list';
    editSource = 'cli';
    editPlacement = 'section';
    editCommand = 'python';
    editArgsText = '';
    editCwd = '';
    editVerbStyle = 'none';
    editRefresh = 15;
    editBudget = 90;
    editSecretName = '';
    editWebUrl = '';
    editWebFormat = 'json';
    editWebRowsPath = '$.items';
    editWebVerbsJson = '';
    editApprove = true;
    formError = '';
    testOutput = '';
  }

  function startEdit(wt: Record<string, unknown>) {
    const def = (wt.def ?? wt) as Record<string, unknown>;
    const cli = (def.cli ?? {}) as Record<string, unknown>;
    editing = true;
    editId = String(def.id ?? '');
    editLabel = String(def.label ?? '');
    editKind = (def.kind as 'list' | 'email' | 'messages') ?? 'list';
    editSource = (def.source as 'cli' | 'web') ?? 'cli';
    editPlacement = (def.placement as 'section' | 'myItems') ?? 'section';
    editCommand = String(cli.command ?? 'python');
    editArgsText = Array.isArray(cli.args) ? cli.args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join('\n') : '';
    editCwd = String(cli.cwd ?? '');
    editVerbStyle = (cli.verbStyle as 'none' | 'subcommand') ?? 'none';
    editRefresh = Number(def.refreshMinutes ?? 15);
    editBudget = Number(def.budgetSeconds ?? 90);
    const secs = Array.isArray(def.secrets) ? (def.secrets as { name: string }[]) : [];
    editSecretName = secs[0]?.name ?? '';
    const web = (def.web ?? {}) as Record<string, unknown>;
    editWebUrl = String(web.url ?? web.baseUrl ?? '');
    editWebFormat = (web.format as 'json' | 'csv' | 'html-table' | 'html-links') ?? 'json';
    editWebRowsPath = String(web.rowsPath ?? '$.items');
    editWebVerbsJson = def.verbs ? JSON.stringify(def.verbs, null, 2) : '';
    editApprove = true;
    formError = '';
    testOutput = '';
  }

  function buildDef() {
    const args = editArgsText
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean)
      .map((l) => {
        if (l.startsWith('[')) {
          try {
            return JSON.parse(l);
          } catch {
            return l;
          }
        }
        return l;
      });
    const secrets = editSecretName.trim()
      ? [{ name: editSecretName.trim().toUpperCase(), label: editSecretName.trim(), required: true }]
      : [];
    let parsedVerbs: Record<string, unknown> = {};
    if (editSource === 'web' && editKind !== 'list' && editWebVerbsJson.trim()) {
      try {
        parsedVerbs = JSON.parse(editWebVerbsJson);
      } catch {
        parsedVerbs = {};
      }
    }
    return {
      schemaVersion: 1,
      id: editId.trim(),
      label: editLabel.trim(),
      kind: editKind,
      source: editSource,
      enabled: true,
      placement: editPlacement,
      refreshMinutes: Number(editRefresh) || 0,
      budgetSeconds: Number(editBudget) || 90,
      cacheSeconds: 60,
      cacheDays: editKind === 'list' ? 0 : 30,
      cacheMaxMB: 200,
      notify: editKind === 'list' ? 'off' : 'unread',
      cli:
        editSource === 'cli'
          ? {
              command: editCommand.trim(),
              args,
              cwd: editCwd.trim(),
              env: {},
              verbStyle: editVerbStyle,
            }
          : null,
      web:
        editSource === 'web'
          ? editKind === 'list'
            ? {
                url: editWebUrl.trim(),
                format: editWebFormat,
                rowsPath: editWebRowsPath.trim() || '$',
                auth: editSecretName.trim() ? 'header' : 'none',
                headers: editSecretName.trim()
                  ? { Authorization: `Bearer {secret:${editSecretName.trim().toUpperCase()}}` }
                  : {},
              }
            : {
                baseUrl: editWebUrl.trim(),
                auth: editSecretName.trim() ? 'header' : 'none',
                headers: editSecretName.trim()
                  ? { Authorization: `Bearer {secret:${editSecretName.trim().toUpperCase()}}` }
                  : {},
              }
          : null,
      verbs: parsedVerbs,
      secrets,
    };
  }

  async function saveForm() {
    formError = '';
    try {
      await call('work_type_save', { def: buildDef(), approve: editApprove });
      editing = false;
      await store.refreshWorkTypes();
      store.showToast(`Saved work type "${editLabel.trim()}".`, 'ok');
    } catch (e) {
      formError = String(e);
    }
  }

  async function testType(id: string) {
    testOutput = 'Testing…';
    const res = await call<Record<string, unknown>>('work_type_call', {
      id,
      verb: 'list',
      refresh: true,
    }).catch((e) => ({ ok: false, error: { message: String(e) } }));
    testOutput = JSON.stringify(res, null, 2).slice(0, 2000);
  }

  async function removeType(id: string, label: string) {
    await call('work_type_remove', { id }).catch(() => {});
    await store.refreshWorkTypes();
    store.showToast(`Removed "${label}".`, 'info', 'Undo', async () => {
      await call('work_type_undo_remove', { id }).catch(() => {});
      await store.refreshWorkTypes();
    });
  }

  async function saveSecret(typeId: string, name: string) {
    const key = `${typeId}:${name}`;
    const val = (secretDrafts[key] ?? '').trim();
    if (!val) return;
    secretDrafts = { ...secretDrafts, [key]: '' };
    try {
      const res = await call<{ fingerprint?: string }>('work_secret_set', {
        typeId,
        name,
        value: val,
      });
      await store.refreshWorkTypes();
      store.showToast(`Saved secret ${name} (${res?.fingerprint ?? 'stored'}).`, 'ok');
    } catch (e) {
      store.showToast(`Could not save secret: ${String(e)}`, 'error');
    }
  }

  async function deleteSecret(typeId: string, name: string) {
    await call('work_secret_delete', { typeId, name }).catch(() => {});
    await store.refreshWorkTypes();
    store.showToast(`Removed secret ${name}.`, 'info');
  }

  let customTypes = $derived(
    store.workTypes.filter((w) => !w.builtin) as unknown as Record<string, unknown>[],
  );
</script>

<div class="ce-wrap">
  <header class="ce-head">
    <div>
      <h2>Connectors &amp; Work types</h2>
      <p class="dim">Configure read-only CLI or web connectors. Secrets stay in Windows Credential Manager.</p>
    </div>
    <button type="button" class="ce-btn primary" onclick={startNew}>+ Add work type…</button>
  </header>

  {#if editing}
    <section class="ce-form" aria-label="Edit work type">
      <h3>{editId ? `Edit ${editId}` : 'Add work type'}</h3>
      {#if formError}
        <div class="ce-err">{formError}</div>
      {/if}
      <div class="ce-grid">
        <label>
          <span>ID (lowercase-hyphens)</span>
          <input type="text" bind:value={editId} placeholder="team-items" />
        </label>
        <label>
          <span>Label</span>
          <input type="text" bind:value={editLabel} placeholder="Team items" />
        </label>
        <label>
          <span>Kind</span>
          <select bind:value={editKind}>
            <option value="list">Custom list</option>
            <option value="email">Custom email</option>
            <option value="messages">Custom text messaging</option>
          </select>
        </label>
        <label>
          <span>Source</span>
          <select bind:value={editSource}>
            <option value="cli">CLI command</option>
            <option value="web">Web URL</option>
          </select>
        </label>
        <label>
          <span>Placement</span>
          <select bind:value={editPlacement}>
            <option value="section">Work pane section</option>
            <option value="myItems">Inside My items (no timer)</option>
          </select>
        </label>
        <label>
          <span>Refresh (minutes, 0 = manual)</span>
          <input type="number" min="0" max="1440" bind:value={editRefresh} />
        </label>
      </div>

      {#if editSource === 'cli'}
        <div class="ce-grid">
          <label>
            <span>Program (exe/python/pwsh)</span>
            <input type="text" bind:value={editCommand} placeholder="python" />
          </label>
          <label>
            <span>Verb style</span>
            <select bind:value={editVerbStyle}>
              <option value="none">None (single list command)</option>
              <option value="subcommand">Subcommand (list/get/health)</option>
            </select>
          </label>
          <label>
            <span>Working folder (optional)</span>
            <input type="text" bind:value={editCwd} placeholder="Uses workspace folder" />
          </label>
          <label>
            <span>Budget (seconds, 10 to 600)</span>
            <input type="number" min="10" max="600" bind:value={editBudget} />
          </label>
        </div>
        <label class="ce-full">
          <span>Arguments (one per line; JSON array for optional/repeat groups)</span>
          <textarea rows="3" bind:value={editArgsText} placeholder="C:\path\to\connector.py"></textarea>
        </label>
        <label class="ce-full">
          <span>Declared secret env name (optional, UPPER_SNAKE_CASE, passed as SH_SECRET_NAME)</span>
          <input type="text" bind:value={editSecretName} placeholder="API_KEY" />
        </label>
      {:else}
        <div class="ce-grid">
          <label>
            <span>{editKind === 'list' ? 'Web URL (https or localhost)' : 'Base URL (https or localhost)'}</span>
            <input type="text" bind:value={editWebUrl} placeholder="https://api.example.com/items" />
          </label>
          {#if editKind === 'list'}
            <label>
              <span>Response format</span>
              <select bind:value={editWebFormat}>
                <option value="json">JSON</option>
                <option value="csv">CSV</option>
                <option value="html-table">HTML table</option>
                <option value="html-links">HTML links</option>
              </select>
            </label>
            <label>
              <span>Rows path (JSONPath subset)</span>
              <input type="text" bind:value={editWebRowsPath} placeholder="$.items" />
            </label>
          {/if}
          <label>
            <span>Bearer secret name (optional)</span>
            <input type="text" bind:value={editSecretName} placeholder="API_KEY" />
          </label>
        </div>
        {#if editKind !== 'list'}
          <label class="ce-full">
            <span>Per-verb request JSON (list/get or conversations/messages)</span>
            <textarea rows="4" bind:value={editWebVerbsJson} placeholder="JSON map of verbs"></textarea>
          </label>
        {/if}
      {/if}

      <label class="ce-trust">
        <input type="checkbox" bind:checked={editApprove} />
        <span>I trust and approve running this connector definition on my account.</span>
      </label>

      <div class="ce-acts">
        <button type="button" class="ce-btn primary" onclick={saveForm}>Save</button>
        <button type="button" class="ce-btn" onclick={() => (editing = false)}>Cancel</button>
      </div>
    </section>
  {/if}

  <div class="ce-list">
    {#if customTypes.length === 0}
      <div class="ce-empty">No custom work types configured yet. Click "+ Add work type…" to connect a CLI or web source.</div>
    {:else}
      {#each customTypes as wt (String(wt.id))}
        {@const tid = String(wt.id)}
        {@const secs = (wt.secrets as { name: string; set: boolean; fingerprint?: string }[]) ?? []}
        <article class="ce-card">
          <div class="ce-card-head">
            <div>
              <strong>{String(wt.label)}</strong>
              <span class="mono dim"> · {tid} ({String(wt.kind)} / {String(wt.source)})</span>
              {#if wt.needsReview}
                <span class="ce-badge warn">Needs review</span>
              {/if}
            </div>
            <div class="ce-acts">
              <button type="button" class="ce-btn" onclick={() => testType(tid)}>Test</button>
              {#if wt.kind === 'email' || wt.kind === 'messages'}
                <button
                  type="button"
                  class="ce-btn"
                  onclick={() => store.clearTypeWorkCachePrompt(tid, String(wt.label))}
                >
                  Clear cache
                </button>
              {/if}
              <button type="button" class="ce-btn" onclick={() => startEdit(wt)}>Edit</button>
              <button type="button" class="ce-btn danger" onclick={() => removeType(tid, String(wt.label))}>
                Remove
              </button>
            </div>
          </div>

          {#if secs.length > 0}
            <div class="ce-secrets">
              {#each secs as sec}
                {@const skey = `${tid}:${sec.name}`}
                <div class="ce-sec-row">
                  <span class="mono">{sec.name}</span>
                  <span class="dim">{sec.set ? sec.fingerprint : 'Not set'}</span>
                  <input
                    type="password"
                    placeholder="Paste secret…"
                    value={secretDrafts[skey] ?? ''}
                    oninput={(e) => (secretDrafts = { ...secretDrafts, [skey]: (e.target as HTMLInputElement).value })}
                  />
                  <button type="button" class="ce-btn" onclick={() => saveSecret(tid, sec.name)}>Save</button>
                  {#if sec.set}
                    <button type="button" class="ce-btn danger" onclick={() => deleteSecret(tid, sec.name)}>
                      Delete
                    </button>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </article>
      {/each}
    {/if}
  </div>

  {#if testOutput}
    <pre class="ce-test">{testOutput}</pre>
  {/if}
</div>

<style>
  .ce-wrap {
    flex: 1;
    overflow: auto;
    padding: 16px 20px;
    max-width: 860px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .ce-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }
  .ce-head h2 {
    margin: 0;
    font-size: 16px;
  }
  .ce-head p {
    margin: 3px 0 0;
    font-size: 12px;
  }
  .ce-form {
    padding: 12px 14px;
    border: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ce-form h3 {
    margin: 0;
    font-size: 13.5px;
  }
  .ce-err {
    padding: 6px 10px;
    border: 1px solid var(--err);
    color: var(--danger-text);
    font-size: 12px;
  }
  .ce-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 8px;
  }
  .ce-form label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11.5px;
  }
  .ce-form input[type='text'],
  .ce-form input[type='number'],
  .ce-form select,
  .ce-form textarea {
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .ce-full {
    width: 100%;
  }
  .ce-trust {
    flex-direction: row !important;
    align-items: center;
    gap: 6px !important;
  }
  .ce-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ce-card {
    padding: 10px 12px;
    border: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ce-card-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .ce-badge.warn {
    margin-left: 6px;
    padding: 1px 6px;
    border: 1px solid var(--warn);
    color: var(--warn);
    font-size: 11px;
  }
  .ce-secrets {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .ce-sec-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
  }
  .ce-sec-row input {
    padding: 3px 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
  }
  .ce-acts {
    display: flex;
    gap: 6px;
  }
  .ce-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
  }
  .ce-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .ce-btn.danger {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .ce-empty {
    padding: 18px;
    border: 1px dashed var(--line);
    color: var(--dim);
    font-style: italic;
    font-size: 12px;
  }
  .ce-test {
    margin: 0;
    padding: 10px;
    background: var(--code);
    border: 1px solid var(--line);
    font-family: var(--mono);
    font-size: 11.5px;
    max-height: 220px;
    overflow: auto;
    white-space: pre-wrap;
  }
</style>
