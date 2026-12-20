<script lang="ts">
  import { onMount } from 'svelte';
  import { call } from '../lib/api.ts';
  import { isMacPlatform } from '../lib/commands.ts';
  import {
    filterSettingsIndex,
    SETTINGS_PAGES,
    type SettingsPageId,
  } from '../lib/palette.ts';
  import { store } from '../lib/store.svelte.ts';
  import ConnectorsEditor from './ConnectorsEditor.svelte';

  const isMac = isMacPlatform();
  let search = $state('');
  let restartNeeded = $state(false);
  let repoRootsText = $state('');
  let updateUrlText = $state('');
  let defaultPolicyVal = $state<'allow-all' | 'scoped' | 'read-only'>('allow-all');
  let workCacheBytes = $state(0);
  let engineRules = $state<Record<string, string>>({});

  // Instructions editor state (INS-01..08, CT-34)
  let instCategory = $state('global');
  let standingText = $state('');
  let startupText = $state('');
  let previewExpanded = $state('');
  let previewMissing = $state<string[]>([]);

  // Account profiles UI state
  let newAccountLabel = $state('');
  let renamingProfileId = $state<string | null>(null);
  let renameDraft = $state('');

  let activePage = $derived(store.settingsPage);
  let searchResults = $derived(search.trim() ? filterSettingsIndex(search) : []);

  let instructionCategories = $derived([
    { id: 'global', label: 'Global' },
    { id: 'blank', label: 'Blank session' },
    { id: 'repo', label: 'Git repo' },
    { id: 'other', label: 'My items' },
    ...store.workTypes.filter((w) => !w.builtin).map((w) => ({ id: w.id, label: w.label })),
  ]);

  onMount(async () => {
    const [cfg, cacheSt, rules] = await Promise.all([
      call<Record<string, unknown>>('get_config').catch(() => ({})),
      call<{ totalBytes?: number }>('work_cache_stats').catch(() => ({ totalBytes: 0 })),
      call<Record<string, string>>('engine_rules_text').catch(() => ({})),
    ]);
    const roots = Array.isArray((cfg as Record<string, unknown>).repoRoots)
      ? ((cfg as Record<string, unknown>).repoRoots as string[])
      : [];
    repoRootsText = roots.join('\n');
    updateUrlText = String((cfg as Record<string, unknown>).updateUrl ?? '');
    const dp = String((cfg as Record<string, unknown>).defaultPolicy ?? 'allow-all');
    if (dp === 'allow-all' || dp === 'scoped' || dp === 'read-only') {
      defaultPolicyVal = dp;
    }
    workCacheBytes = Number(cacheSt?.totalBytes ?? 0);
    engineRules = rules ?? {};
    loadCategoryDraft('global');
  });

  function loadCategoryDraft(cat: string) {
    instCategory = cat;
    const inst = store.instructions;
    if (cat === 'global') {
      standingText = inst.global?.standing ?? '';
      startupText = inst.global?.startup ?? '';
    } else {
      const c = inst.categories?.[cat];
      standingText = c?.standing ?? '';
      startupText = c?.startup ?? 'Look at {kind} {item}: {title} and tell me what it needs from me.';
    }
    void refreshInstructionPreview();
  }

  async function saveCategoryInstructions() {
    store.saveInstructionCategory(instCategory, standingText, startupText);
    await refreshInstructionPreview();
  }

  async function refreshInstructionPreview() {
    const res = await call<{ expanded?: string; missing?: string[] }>('instruction_preview', {
      template: startupText,
      context: {
        item: 'T-42',
        title: 'Example item',
        kind: 'item',
        type: instCategory,
        workspace: store.workspace,
        link: `[Example item](item:${instCategory}/T-42)`,
        'field.owner': 'Ada',
      },
    }).catch(() => ({ expanded: startupText, missing: [] }));
    previewExpanded = res?.expanded ?? '';
    previewMissing = Array.isArray(res?.missing) ? res.missing : [];
  }

  function insertToken(tok: string) {
    startupText = `${startupText}${startupText.endsWith(' ') || !startupText ? '' : ' '}{${tok}}`;
    void saveCategoryInstructions();
  }

  async function saveConfigField(values: Record<string, unknown>) {
    try {
      await call('set_config', { values });
      restartNeeded = true;
      store.showToast('Saved to config.json (applies on next launch).', 'ok');
    } catch (e) {
      store.showToast(`Could not save config: ${String(e)}`, 'error');
    }
  }

  async function clearAllWorkCaches() {
    const res = await call<{ totalBytes?: number }>('work_cache_clear', {}).catch(() => ({
      totalBytes: 0,
    }));
    workCacheBytes = Number(res?.totalBytes ?? 0);
    store.showToast('Cleared all encrypted work caches.', 'ok');
  }

  function formatBytes(n: number): string {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  }
</script>

<div class="set-shell">
  <div class="set-top">
    <input
      type="text"
      class="set-search"
      bind:value={search}
      placeholder="Search settings (for example: permissions, zoom, connectors)"
      aria-label="Search settings"
    />
    {#if restartNeeded}
      <div class="set-restart">
        <span>Some changes apply on next launch.</span>
        <button type="button" class="s-btn primary" onclick={() => store.requestClose('restart')}>
          Restart now
        </button>
      </div>
    {/if}
  </div>

  <div class="set-body">
    <nav class="set-nav" aria-label="Settings pages">
      {#each SETTINGS_PAGES as pg (pg.id)}
        <button
          type="button"
          class="sn-item"
          class:active={!search.trim() && activePage === pg.id}
          onclick={() => {
            search = '';
            store.settingsPage = pg.id;
          }}
        >
          {pg.label}
        </button>
      {/each}
    </nav>

    <div class="set-main">
      <div class="set-inner">
      {#if search.trim()}
        <h2>Search results</h2>
        {#if searchResults.length === 0}
          <p class="dim">No setting matches "{search.trim()}".</p>
        {:else}
          <div class="sr-list">
            {#each searchResults as item (item.id)}
              <button
                type="button"
                class="sr-row"
                onclick={() => {
                  search = '';
                  store.settingsPage = item.page;
                }}
              >
                <span class="sr-pg">{item.pageLabel}</span>
                <strong>{item.label}</strong>
                {#if item.configRestart}
                  <span class="s-badge">applies on next launch</span>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      {:else if activePage === 'general'}
        <h2>General</h2>
        <p class="dim">Layout mode, default folder, notifications and onboarding hints.</p>
        <fieldset class="s-grp">
          <legend>Layout</legend>
          <label class="s-rad">
            <input
              type="radio"
              name="uiMode"
              checked={store.uiMode === 'simple'}
              onchange={() => store.setUiMode('simple')}
            />
            <span><strong>Simple</strong> (everyday controls only)</span>
          </label>
          <label class="s-rad">
            <input
              type="radio"
              name="uiMode"
              checked={store.uiMode === 'power'}
              onchange={() => store.setUiMode('power')}
            />
            <span><strong>Power</strong> (all controls, Automations, Context table and Engine rules)</span>
          </label>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Notifications</legend>
          <label class="s-chk">
            <input type="checkbox" bind:checked={store.notifyWorkToasts} />
            <span>New work items (Windows toasts when Omega Agent is not in front)</span>
          </label>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Voice Dictation ({isMac ? 'Right Option ⌥' : 'Right Ctrl'})</legend>
          <p class="dim">
            Double-tap <strong>{isMac ? 'Right Option (⌥)' : 'Right Ctrl'}</strong> for hands-free streaming dictation, or <strong>hold {isMac ? 'Right Option (⌥)' : 'Right Ctrl'}</strong> for Push-to-Talk.
          </p>
          <div class="s-row">
            <span>Speech engine (offline)</span>
            <select
              bind:value={store.voiceEngine}
              onchange={() => store.scheduleSaveGlobal()}
            >
              {#if isMac}
                <option value="auto">Auto (Local Whisper → macOS Speech)</option>
                <option value="whisper">Local faster-whisper only</option>
                <option value="macos">macOS Native Speech (SFSpeechRecognizer)</option>
              {:else}
                <option value="auto">Auto (Local Whisper → Windows Offline)</option>
                <option value="whisper">Local faster-whisper only</option>
                <option value="windows">Windows Offline Speech (System.Speech)</option>
              {/if}
            </select>
          </div>
          <div class="s-row">
            <span>Whisper Python path (optional)</span>
            <input
              type="text"
              placeholder={isMac
                ? 'Auto: ~/.omega/voice/.venv/bin/python3 or python3'
                : 'Auto: C:\\working\\tools\\whisper-small\\.venv\\Scripts\\python.exe'}
              bind:value={store.voicePythonPath}
              onchange={() => store.scheduleSaveGlobal()}
            />
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Hints &amp; Profiles</legend>
          <label class="s-chk">
            <input
              type="checkbox"
              checked={store.hintsEnabled}
              onchange={(e) => {
                store.hintsEnabled = (e.target as HTMLInputElement).checked;
                store.scheduleSaveGlobal();
              }}
            />
            <span>Show hints at startup</span>
          </label>
          <div class="s-acts">
            <button type="button" class="s-btn" onclick={() => store.runCommand('help.hints')}>
              Show hints now
            </button>
            <button type="button" class="s-btn" onclick={() => store.runCommand('file.profile_export')}>
              Export profile…
            </button>
            <button type="button" class="s-btn" onclick={() => store.runCommand('file.profile_import')}>
              Import profile…
            </button>
          </div>
        </fieldset>
      {:else if activePage === 'appearance'}
        <h2>Appearance</h2>
        <p class="dim">Theme, zoom, density, animations and ribbon style.</p>
        <fieldset class="s-grp">
          <legend>Theme</legend>
          <div class="s-acts">
            {#each [
              ['light', 'Light'],
              ['dark', 'Dark'],
            ] as [th, lbl]}
              <button
                type="button"
                class="s-btn"
                class:primary={store.theme === th}
                onclick={() => store.setTheme(th as 'light' | 'dark')}
              >
                {lbl}
              </button>
            {/each}
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Zoom &amp; Density</legend>
          <div class="s-row">
            <span>Zoom ({Math.round(store.zoom * 100)}%)</span>
            <div class="s-acts">
              <button type="button" class="s-btn" onclick={() => store.applyZoom(store.zoom - 0.1)}>−</button>
              <button type="button" class="s-btn" onclick={() => store.applyZoom(1.0)}>100%</button>
              <button type="button" class="s-btn" onclick={() => store.applyZoom(store.zoom + 0.1)}>+</button>
            </div>
          </div>
          <div class="s-row">
            <span>Density</span>
            <select
              value={store.density}
              onchange={(e) => store.setDensity((e.target as HTMLSelectElement).value as 'comfortable' | 'compact')}
            >
              <option value="comfortable">Comfortable</option>
              <option value="compact">Compact</option>
            </select>
          </div>
          <div class="s-row">
            <span>Terminal Chat: last lines (10 to 5000)</span>
            <input
              type="number"
              min="10"
              max="5000"
              bind:value={store.terminalChatLines}
              onchange={() => store.scheduleSaveGlobal()}
            />
          </div>
        </fieldset>
      {:else if activePage === 'sessions'}
        <h2>Sessions &amp; models</h2>
        <p class="dim">Default permissions policy, Antigravity engine rules and discovered models.</p>
        <fieldset class="s-grp">
          <legend>Default permissions <span class="s-badge">applies on next launch</span></legend>
          <div class="s-acts">
            {#each [
              ['allow-all', 'Allow all (Recommended)'],
              ['scoped', 'Scoped (ACP)'],
              ['read-only', 'Read-only'],
            ] as [pol, lbl]}
              <button
                type="button"
                class="s-btn"
                class:primary={defaultPolicyVal === pol}
                onclick={() => {
                  defaultPolicyVal = pol as 'allow-all' | 'scoped' | 'read-only';
                  saveConfigField({ defaultPolicy: pol });
                }}
              >
                {lbl}
              </button>
            {/each}
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Antigravity models ({store.discoveredModels.length})</legend>
          <div class="s-acts">
            <button
              type="button"
              class="s-btn"
              onclick={() => call('models_refresh').then(() => store.showToast('Models refreshed.', 'ok')).catch(() => {})}
            >
              Refresh now
            </button>
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Engine behavior</legend>
          <label class="s-check">
            <input
              type="checkbox"
              bind:checked={store.encourageParallelTools}
              onchange={() => store.scheduleSaveGlobal()}
            />
            <span>Encourage parallel tool calls per step/turn (faster &amp; more token-efficient)</span>
          </label>
        </fieldset>
        <details class="s-grp">
          <summary>Engine rules sent via ACP systemPrompt.append</summary>
          <div class="s-rules">
            {#each Object.entries(engineRules) as [k, text]}
              <div class="s-rule-row">
                <strong class="mono">{k}</strong>
                <p>{text}</p>
              </div>
            {/each}
          </div>
        </details>
      {:else if activePage === 'agents'}
        <h2>Agents &amp; automation</h2>
        <p class="dim">Ask questions, relays, custom agents and workspace automations.</p>
        <fieldset class="s-grp">
          <legend>Questions (omega-ask)</legend>
          <div class="s-row">
            <span>Wait for an answer (minutes)</span>
            <input
              type="number"
              min="1"
              max="1440"
              bind:value={store.askTimeoutMin}
              onchange={() => store.scheduleSaveGlobal()}
            />
          </div>
          <div class="s-row">
            <span>Relay completion</span>
            <select bind:value={store.relayNotify} onchange={() => store.scheduleSaveGlobal()}>
              <option value="prompt">Inbox + prompt (default)</option>
              <option value="inbox">Inbox only</option>
              <option value="off">Off</option>
            </select>
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Automations</legend>
          <div class="s-acts">
            <button type="button" class="s-btn primary" onclick={() => store.runCommand('automate.dialog')}>
              Open Automations…
            </button>
            <button type="button" class="s-btn" onclick={() => store.runCommand('library.agents')}>
              Open Custom agents…
            </button>
          </div>
        </fieldset>
      {:else if activePage === 'connectors'}
        <ConnectorsEditor />
        <fieldset class="s-grp">
          <legend>Git repo roots <span class="s-badge">applies on next launch</span></legend>
          <textarea rows="3" bind:value={repoRootsText}></textarea>
          <div class="s-acts">
            <button
              type="button"
              class="s-btn"
              onclick={() =>
                saveConfigField({
                  repoRoots: repoRootsText
                    .split(/\r?\n/)
                    .map((s) => s.trim())
                    .filter(Boolean),
                })}
            >
              Save repo roots
            </button>
          </div>
        </fieldset>
      {:else if activePage === 'skills'}
        <h2>Skills</h2>
        <p class="dim">Manage Antigravity skills installed in ~\.gemini\skills\ and workspace .agents\skills\.</p>
        <button type="button" class="s-btn primary" onclick={() => store.runCommand('library.skills')}>
          Open the Skills hub…
        </button>
      {:else if activePage === 'instructions'}
        <h2>Instructions</h2>
        <p class="dim">Standing instructions (injected via systemPrompt.append) and startup prompts with tokens.</p>
        <div class="inst-tabs">
          {#each instructionCategories as cat (cat.id)}
            <button
              type="button"
              class="s-btn"
              class:primary={instCategory === cat.id}
              onclick={() => loadCategoryDraft(cat.id)}
            >
              {cat.label}
            </button>
          {/each}
        </div>
        <fieldset class="s-grp">
          <legend>Standing instructions ({instCategory})</legend>
          <textarea
            rows="3"
            bind:value={standingText}
            onblur={saveCategoryInstructions}
            placeholder="Appended to Antigravity system prompt without modifying git repos…"
          ></textarea>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Startup prompt &amp; tokens</legend>
          <div class="s-acts">
            {#each ['item', 'title', 'kind', 'type', 'link', 'workspace', 'field.owner'] as tok}
              <button type="button" class="s-btn" onclick={() => insertToken(tok)}>
                {'{' + tok + '}'}
              </button>
            {/each}
          </div>
          <textarea
            rows="3"
            bind:value={startupText}
            oninput={refreshInstructionPreview}
            onblur={saveCategoryInstructions}
          ></textarea>
          <div class="inst-prev">
            <strong>Preview:</strong> {previewExpanded}
            {#if previewMissing.length > 0}
              <div class="dim">Not available here: {previewMissing.join(', ')}</div>
            {/if}
          </div>
        </fieldset>
      {:else if activePage === 'project'}
        <h2>Project folder</h2>
        <p class="mono">{store.workspace}</p>
        <div class="s-acts">
          <button type="button" class="s-btn" onclick={() => store.runCommand('file.reveal_folder')}>
            Reveal in File Explorer
          </button>
          <button type="button" class="s-btn" onclick={() => store.runCommand('file.open_folder')}>
            Open another project folder…
          </button>
        </div>
      {:else if activePage === 'accounts'}
        <h2>Accounts</h2>
        <p class="dim">
          Switch between saved Antigravity CLI account profiles, inspect quota and manage connector secrets.
        </p>

        <fieldset class="s-grp">
          <legend>Active Antigravity account</legend>
          <div class="s-row">
            <div>
              {#if store.accountLogin}
                <strong>{store.accountLabel || store.accountLogin}</strong>
                <span class="dim">({store.accountLogin})</span>
                {#if store.accountAuthMethod}
                  <span class="s-badge">{store.accountAuthMethod}</span>
                {/if}
              {:else}
                <strong class="acc-warn">Not signed in</strong>
              {/if}
            </div>
            <div class="s-acts">
              <button type="button" class="s-btn" onclick={() => store.refreshQuota(true)}>
                Refresh quota
              </button>
              {#if store.accountLogin}
                <button type="button" class="s-btn" onclick={() => store.signOutAccount()}>
                  Sign out
                </button>
              {/if}
            </div>
          </div>
          <div class="dim">
            Engine: <strong>{store.engineName} {store.engineVersion}</strong> ·
            <strong>{store.quotaSummary ?? 'Quota: not fetched yet'}</strong>
          </div>
          {#if store.quotaEntries.length > 0}
            <div class="acc-buckets">
              {#each store.quotaEntries as b}
                <div class="acc-bucket">
                  <span>{b.family} ({b.window})</span>
                  <strong>{b.remaining_pct}% left</strong>
                  {#if b.resets_at}
                    <span class="dim">resets {b.resets_at}</span>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </fieldset>

        <fieldset class="s-grp">
          <legend>Saved account profiles ({store.accountProfiles.length})</legend>
          <div class="s-row">
            <input
              type="text"
              class="s-wide"
              bind:value={newAccountLabel}
              placeholder="Optional profile label (for example: Personal, Work)"
              aria-label="New account profile label"
            />
            <button
              type="button"
              class="s-btn primary"
              onclick={() => {
                const lbl = newAccountLabel.trim();
                newAccountLabel = '';
                void store.addAccount(lbl);
              }}
            >
              + Add account…
            </button>
            {#if store.accountLogin}
              <button
                type="button"
                class="s-btn"
                onclick={() => {
                  const lbl = newAccountLabel.trim();
                  newAccountLabel = '';
                  void store.saveCurrentAccount(lbl);
                }}
              >
                Save current login
              </button>
            {/if}
          </div>

          {#if store.accountProfiles.length === 0}
            <p class="dim">No saved account profiles yet. Sign in to save your first account.</p>
          {:else}
            <div class="acc-list">
              {#each store.accountProfiles as prof (prof.id)}
                <div class="acc-card" class:active={prof.active}>
                  <div class="acc-card-info">
                    {#if renamingProfileId === prof.id}
                      <div class="s-acts">
                        <input
                          type="text"
                          bind:value={renameDraft}
                          aria-label="Profile label"
                          onkeydown={(e) => {
                            if (e.key === 'Enter' && renameDraft.trim()) {
                              void store.renameAccount(prof.id, renameDraft.trim());
                              renamingProfileId = null;
                            } else if (e.key === 'Escape') {
                              renamingProfileId = null;
                            }
                          }}
                        />
                        <button
                          type="button"
                          class="s-btn primary"
                          onclick={() => {
                            if (renameDraft.trim()) {
                              void store.renameAccount(prof.id, renameDraft.trim());
                            }
                            renamingProfileId = null;
                          }}
                        >
                          Save
                        </button>
                        <button type="button" class="s-btn" onclick={() => (renamingProfileId = null)}>
                          Cancel
                        </button>
                      </div>
                    {:else}
                      <div>
                        <strong>{prof.label}</strong>
                        <span class="dim">({prof.email})</span>
                        {#if prof.active}
                          <span class="s-badge">Active</span>
                        {/if}
                        {#if !prof.hasCredential}
                          <span class="s-badge">Missing credential</span>
                        {/if}
                      </div>
                      <div class="dim">
                        {prof.lastQuota?.summary ?? 'No cached quota yet'}
                      </div>
                    {/if}
                  </div>
                  <div class="s-acts">
                    {#if !prof.active}
                      <button
                        type="button"
                        class="s-btn primary"
                        disabled={store.accountBusy || !prof.hasCredential}
                        onclick={() => store.switchAccount(prof.id)}
                      >
                        Switch
                      </button>
                    {/if}
                    <button
                      type="button"
                      class="s-btn"
                      onclick={() => {
                        renamingProfileId = prof.id;
                        renameDraft = prof.label;
                      }}
                    >
                      Rename
                    </button>
                    <button
                      type="button"
                      class="s-btn danger"
                      onclick={() => {
                        store.modal = {
                          id: 'remove-account',
                          title: `Remove profile "${prof.label}"?`,
                          body: prof.active
                            ? 'This removes the saved credential snapshot and signs out of the active account.'
                            : 'This removes the saved credential snapshot from Windows Credential Manager.',
                          buttons: [
                            { id: 'remove', label: 'Remove', danger: true },
                            { id: 'cancel', label: 'Cancel', defaultFocus: true },
                          ],
                          onResult: (btn) => {
                            store.modal = null;
                            if (btn === 'remove') {
                              void store.removeAccount(prof.id, true);
                            }
                          },
                        };
                      }}
                    >
                      Remove
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </fieldset>

        <fieldset class="s-grp">
          <legend>Connector secrets</legend>
          <div class="s-row">
            <span class="dim">API keys and tokens for custom work types live in Windows Credential Manager.</span>
            <button type="button" class="s-btn" onclick={() => (store.settingsPage = 'connectors')}>
              Manage connector secrets…
            </button>
          </div>
        </fieldset>
      {:else if activePage === 'advanced'}
        <h2>Advanced</h2>
        <p class="dim">Configuration files, history chunking, encrypted work caches and diagnostics.</p>
        <fieldset class="s-grp">
          <legend>Updates <span class="s-badge">applies on next launch</span></legend>
          <div class="s-row">
            <input
              type="text"
              class="s-wide"
              bind:value={updateUrlText}
              placeholder="https://example.com/releases.json (empty = updates off)"
            />
            <button type="button" class="s-btn" onclick={() => saveConfigField({ updateUrl: updateUrlText.trim() })}>
              Save
            </button>
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Work caches (DPAPI encrypted)</legend>
          <div class="s-row">
            <span>Total encrypted disk cache: <strong>{formatBytes(workCacheBytes)}</strong></span>
            <button type="button" class="s-btn danger" onclick={clearAllWorkCaches}>
              Clear work caches
            </button>
          </div>
        </fieldset>
        <fieldset class="s-grp">
          <legend>Diagnostics &amp; Home folder</legend>
          <p class="mono dim">{store.shHome}</p>
          <div class="s-acts">
            <button type="button" class="s-btn" onclick={() => store.runCommand('help.doctor')}>
              Open Doctor
            </button>
            <button
              type="button"
              class="s-btn"
              onclick={() => call('reveal', { path: store.shHome }).catch(() => {})}
            >
              Reveal Omega Agent home
            </button>
          </div>
        </fieldset>
      {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .set-shell {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .set-top {
    padding: 10px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--bg2);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .set-search {
    flex: 1;
    min-width: 240px;
    max-width: 520px;
    padding: 5px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12.5px;
  }
  .set-restart {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--warn);
  }
  .set-body {
    flex: 1;
    display: flex;
    overflow: hidden;
  }
  .set-nav {
    width: 190px;
    flex-shrink: 0;
    border-right: 1px solid var(--line);
    background: var(--bg2);
    padding: 8px 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow: auto;
  }
  .sn-item {
    border: 0;
    background: transparent;
    color: var(--fg);
    text-align: left;
    padding: 6px 10px;
    font-size: 12.5px;
    border-radius: 3px;
    cursor: pointer;
  }
  .sn-item:hover {
    background: var(--hover);
  }
  .sn-item.active {
    background: var(--sel);
    font-weight: 600;
  }
  .set-main {
    flex: 1;
    overflow: auto;
    padding: 16px 20px;
  }
  .set-inner {
    max-width: 860px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .set-main h2 {
    margin: 0;
    font-size: 16px;
  }
  .s-grp {
    border: 1px solid var(--line);
    background: var(--panel);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12.5px;
  }
  .s-grp legend {
    font-weight: 600;
    padding: 0 4px;
    font-size: 12px;
  }
  .s-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .s-rad,
  .s-chk {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .s-acts,
  .inst-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .s-btn {
    padding: 4px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
    border-radius: 3px;
  }
  .s-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .s-btn.danger {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .s-badge {
    margin-left: 6px;
    padding: 1px 6px;
    border: 1px solid var(--line);
    font-size: 11px;
    color: var(--dim);
    font-weight: 400;
  }
  .set-main textarea,
  .set-main input[type='text'],
  .set-main input[type='number'],
  .set-main select {
    padding: 4px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .s-wide {
    flex: 1;
    min-width: 240px;
  }
  .sr-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .sr-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--fg);
    cursor: pointer;
    text-align: left;
    font-size: 12.5px;
  }
  .sr-row:hover {
    background: var(--sel);
  }
  .sr-pg {
    font-size: 11px;
    color: var(--dim);
    min-width: 110px;
  }
  .s-rules {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 6px;
  }
  .s-rule-row p {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--dim);
  }
  .inst-prev {
    padding: 8px 10px;
    background: var(--bg2);
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .acc-warn {
    color: var(--danger-text);
  }
  .acc-buckets,
  .acc-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .acc-bucket {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 12px;
    padding: 4px 8px;
    background: var(--bg2);
    border: 1px solid var(--line);
  }
  .acc-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
  }
  .acc-card.active {
    border-color: var(--acc);
    background: var(--bg2);
  }
  .acc-card-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
</style>
