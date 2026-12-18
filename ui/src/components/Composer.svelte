<script lang="ts">
  import { call, pickDialog } from '../lib/api.ts';
  import {
    isDestructiveChoice,
    matchTypedChoice,
    stripRecommendedTag,
  } from '../lib/permissions.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { WorkspaceTab } from '../lib/tabs.ts';
  import Icon from './Icon.svelte';
  import PermissionCard from './PermissionCard.svelte';
  import QuestionCard from './QuestionCard.svelte';

  interface Props {
    tab: WorkspaceTab;
    text?: string;
    textareaEl?: HTMLTextAreaElement;
  }

  let { tab, text = $bindable(''), textareaEl = $bindable() }: Props = $props();

  let ctrlHeld = $state(false);
  let histIndex = $state(-1);
  let savedDraft = $state('');
  let dragOver = $state(false);
  let dragShift = $state(false);
  let slashOpen = $state(false);
  let slashIdx = $state(0);
  let editingQueueIdx = $state<number | null>(null);
  let editingQueueText = $state('');
  let listeningVoice = $state(false);

  let prevTabId = tab.id;
  $effect(() => {
    if (tab.id !== prevTabId) {
      prevTabId = tab.id;
      histIndex = -1;
      savedDraft = '';
    }
  });

  const SLASH_CMDS = [
    { cmd: '/agent', desc: 'Set custom agent for next turns' },
    { cmd: '/agents', desc: 'Open Custom agents view' },
    { cmd: '/skill', desc: 'Insert a skill prompt prefix' },
    { cmd: '/skills', desc: 'Open Skills hub' },
  ];

  let draft = $derived(store.draftSettings[tab.id]);
  let chips = $derived(store.composerChips[tab.id] ?? []);
  let queue = $derived(store.queues[tab.id]);
  let pendingPerms = $derived(store.getActivePermissions(tab.id));
  let activeAsk = $derived(store.getActiveAsk(tab.id));
  let ctxInfo = $derived(store.contextMap[tab.id]);
  let showRedLine = $derived(
    tab.kind === 'session' && Boolean(ctxInfo && ctxInfo.pct >= 85),
  );
  let isShellMode = $derived(text.trimStart().startsWith('!'));
  let isStarting = $derived(store.startingDraftId === tab.id);

  let filteredSlash = $derived.by(() => {
    if (!slashOpen) return [];
    const q = text.trim().toLowerCase();
    return SLASH_CMDS.filter((c) => !q.startsWith('/') || c.cmd.startsWith(q));
  });

  let primaryLabel = $derived.by(() => {
    if (isShellMode) return 'Run ▶';
    if (isStarting) return 'Starting…';
    if (activeAsk && !ctrlHeld) return 'Answer ▶';
    if (tab.kind === 'draft') return 'Start ▶';
    if (tab.running && ctrlHeld) return 'Steer ⤳';
    if (tab.running) return 'Queue ▶';
    return 'Send ▶';
  });

  let topModels = $derived(store.discoveredModels.filter((m) => m.group === 'top'));
  let moreModels = $derived(store.discoveredModels.filter((m) => m.group === 'more'));
  let activeModelId = $derived(tab.kind === 'draft' && draft ? draft.model : store.selectedModel);
  let activeEffortVal = $derived(tab.kind === 'draft' && draft ? draft.effort : store.selectedEffort);
  let activeModelObj = $derived(store.discoveredModels.find((m) => m.id === activeModelId) ?? null);
  let availableEfforts = $derived(activeModelObj?.efforts ?? []);

  function onModelChange(val: string) {
    const picked = store.discoveredModels.find((m) => m.id === val);
    const nextEffList = picked?.efforts ?? [];
    const curEff = activeEffortVal;
    const nextEff =
      nextEffList.length === 0
        ? ''
        : curEff && nextEffList.includes(curEff)
          ? curEff
          : '';
    store.selectedModel = val;
    store.selectedEffort = nextEff;
    if (tab.kind === 'draft' && draft) {
      store.draftSettings = {
        ...store.draftSettings,
        [tab.id]: { ...draft, model: val, effort: nextEff },
      };
    }
    focusBox();
  }

  function focusBox() {
    requestAnimationFrame(() => textareaEl?.focus());
  }

  function onInput() {
    if (histIndex >= 0) histIndex = -1;
    if (tab.kind === 'draft' && text.trim().length > 0 && !tab.edited) {
      store.tabs = store.tabs.map((t) => (t.id === tab.id ? { ...t, edited: true } : t));
    }
    slashOpen = text.startsWith('/') && !text.includes('\n') && !text.includes(' ');
    slashIdx = 0;
  }

  async function submit(ctrlSend = false) {
    const val = text;
    if (!val.trim()) return;
    text = '';
    slashOpen = false;
    histIndex = -1;
    savedDraft = '';
    // ASK-05..07: When a question is open, Enter answers it (Ctrl+Enter sends a normal prompt)
    if (activeAsk && !ctrlSend && !val.trimStart().startsWith('!')) {
      const idx = matchTypedChoice(val, activeAsk.choices.length, store.choiceStyle);
      if (idx !== null) {
        const picked = activeAsk.choices[idx];
        if (isDestructiveChoice(picked)) {
          store.showToast('Click destructive choices directly to confirm.', 'warn');
          text = val;
          return;
        }
        await store.answerAsk(activeAsk, stripRecommendedTag(picked).label);
        focusBox();
        return;
      }
      await store.answerAsk(activeAsk, val.trim());
      focusBox();
      return;
    }
    await store.sendFromComposer(tab.id, val, ctrlSend && tab.running ? 'steer' : 'send');
    focusBox();
  }

  function applySlash(cmd: string) {
    slashOpen = false;
    if (cmd === '/agents') {
      text = '';
      store.runCommand('library.agents');
    } else if (cmd === '/skills') {
      text = '';
      store.runCommand('library.skills');
    } else if (cmd === '/skill') {
      text = 'Use the  skill: ';
      focusBox();
    } else if (cmd === '/agent') {
      text = '';
      store.modal = {
        id: 'pick-agent',
        title: 'Choose custom agent',
        body: 'Enter a custom agent name (leave empty to clear):',
        inputLabel: 'Agent name',
        inputValue: store.selectedAgent,
        buttons: [
          { id: 'ok', label: 'Apply', primary: true, defaultFocus: true },
          { id: 'cancel', label: 'Cancel' },
        ],
        onResult: (btn, val) => {
          store.modal = null;
          if (btn === 'ok') {
            store.selectedAgent = (val ?? '').trim();
          }
          focusBox();
        },
      };
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Control') ctrlHeld = true;

    if (e.ctrlKey && e.code === 'Space') {
      e.preventDefault();
      slashOpen = !slashOpen;
      slashIdx = 0;
      return;
    }

    if (slashOpen && filteredSlash.length > 0) {
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        slashIdx = (slashIdx + 1) % filteredSlash.length;
        return;
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault();
        slashIdx = (slashIdx - 1 + filteredSlash.length) % filteredSlash.length;
        return;
      }
      if (e.key === 'Enter') {
        e.preventDefault();
        applySlash(filteredSlash[slashIdx].cmd);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        slashOpen = false;
        return;
      }
    }

    // CMP-02: Up/Down prompt history on first/last line (or while actively stepping through history)
    const hist = store.promptHistory[tab.id] ?? [];
    if (e.key === 'ArrowUp' && !e.shiftKey && !e.ctrlKey && !e.altKey && textareaEl && hist.length > 0) {
      const beforeCaret = text.slice(0, textareaEl.selectionStart);
      const steppingHistory = histIndex >= 0 && text === hist[histIndex];
      if (steppingHistory || !beforeCaret.includes('\n')) {
        e.preventDefault();
        if (histIndex === -1) savedDraft = text;
        histIndex = Math.min(hist.length - 1, histIndex + 1);
        text = hist[histIndex];
        requestAnimationFrame(() => textareaEl?.setSelectionRange(0, 0));
        return;
      }
    }
    if (e.key === 'ArrowDown' && !e.shiftKey && !e.ctrlKey && !e.altKey && histIndex >= 0 && textareaEl) {
      const afterCaret = text.slice(textareaEl.selectionEnd);
      const steppingHistory = text === hist[histIndex];
      if (steppingHistory || !afterCaret.includes('\n')) {
        e.preventDefault();
        histIndex -= 1;
        text = histIndex < 0 ? savedDraft : hist[histIndex];
        const nextLen = text.length;
        requestAnimationFrame(() => textareaEl?.setSelectionRange(nextLen, nextLen));
        return;
      }
    }
    if (e.key === 'Escape' && histIndex >= 0) {
      e.preventDefault();
      histIndex = -1;
      text = savedDraft;
      return;
    }

    // Enter sends/queues; Shift+Enter inserts newline; Ctrl+Enter steers while running
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      submit(e.ctrlKey && Boolean(tab.running));
    }
  }

  function onKeyUp(e: KeyboardEvent) {
    if (e.key === 'Control') ctrlHeld = false;
  }

  function onBlurWindow() {
    ctrlHeld = false;
  }

  // CMP-13: Resizable top grip
  function onGripMouseDown(e: MouseEvent) {
    e.preventDefault();
    const startY = e.clientY;
    const startH = textareaEl?.offsetHeight ?? 72;
    const maxH = Math.max(120, Math.floor(window.innerHeight * 0.4));
    const onMove = (ev: MouseEvent) => {
      const next = Math.max(64, Math.min(maxH, startH + (startY - ev.clientY)));
      store.setComposerHeight(next);
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }

  // CMP-04: Drag & drop files or text onto composer
  async function onDrop(e: DragEvent) {
    e.preventDefault();
    const asText = e.shiftKey;
    dragOver = false;
    const files = Array.from(e.dataTransfer?.files ?? []);
    for (const file of files) {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let bin = '';
      for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
      const dataBase64 = btoa(bin);
      const saved = await call<{ path: string }>('save_attachment', {
        name: file.name,
        dataBase64,
      }).catch(() => null);
      if (saved?.path) {
        if (asText) {
          const ref = saved.path.includes(' ') ? `@"${saved.path}"` : `@${saved.path}`;
          text = text ? `${text} ${ref}` : ref;
        } else {
          store.addChip(tab.id, { kind: 'file', label: file.name, value: saved.path });
        }
      }
    }
    if (files.length === 0) {
      const droppedText = e.dataTransfer?.getData('text/plain')?.trim();
      if (droppedText) {
        if (asText) {
          text = text ? `${text}\n${droppedText}` : droppedText;
        } else {
          const isUrl = /^https?:\/\//i.test(droppedText);
          store.addChip(tab.id, {
            kind: isUrl ? 'url' : 'text',
            label: droppedText.slice(0, 40),
            value: droppedText,
          });
        }
      }
    }
    focusBox();
  }

  // CMP-14: Push-to-talk WebView2 SpeechRecognition with Win+H fallback
  function toggleVoice() {
    const w = window as unknown as {
      SpeechRecognition?: new () => {
        lang: string;
        onresult: (e: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void;
        onend: () => void;
        onerror: () => void;
        start: () => void;
        stop: () => void;
      };
      webkitSpeechRecognition?: new () => {
        lang: string;
        onresult: (e: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void;
        onend: () => void;
        onerror: () => void;
        start: () => void;
        stop: () => void;
      };
    };
    const Rec = w.SpeechRecognition ?? w.webkitSpeechRecognition;
    if (!Rec) {
      store.showToast('Voice input is not built in. Use Win+H (Windows dictation).', 'info');
      focusBox();
      return;
    }
    const rec = new Rec();
    rec.lang = 'en-US';
    listeningVoice = true;
    rec.onresult = (ev) => {
      const spoken = ev.results?.[0]?.[0]?.transcript ?? '';
      if (spoken) text = text ? `${text} ${spoken}` : spoken;
    };
    rec.onend = () => {
      listeningVoice = false;
      focusBox();
    };
    rec.onerror = () => {
      listeningVoice = false;
      store.showToast('Voice input is not built in. Use Win+H (Windows dictation).', 'info');
      focusBox();
    };
    rec.start();
  }

  async function browseDraftFolder() {
    const picked = await pickDialog('folder', draft?.cwd || store.workspace, 'Select session folder');
    if (picked[0] && draft) {
      store.draftSettings = {
        ...store.draftSettings,
        [tab.id]: { ...draft, cwd: picked[0] },
      };
    }
    focusBox();
  }
</script>

<svelte:window onblur={onBlurWindow} />

<!-- Queue strip above composer (QUE-01) -->
{#if queue && queue.items.length > 0}
  <div class="queue-strip">
    <div class="qs-head">
      <span>Queued prompts ({queue.items.length}) · run in order (FIFO)</span>
      <button type="button" class="qs-btn" onclick={() => store.clearQueueWithUndo(tab.id)}>
        Clear all
      </button>
    </div>
    <div class="qs-list">
      {#each queue.items as qitem, idx}
        <div class="qs-row">
          <span class="qs-num">{idx + 1}.</span>
          {#if editingQueueIdx === idx}
            <input
              type="text"
              class="qs-edit"
              bind:value={editingQueueText}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  store.updateQueueItem(tab.id, idx, editingQueueText);
                  editingQueueIdx = null;
                } else if (e.key === 'Escape') {
                  editingQueueIdx = null;
                }
              }}
            />
          {:else}
            <button
              type="button"
              class="qs-text"
              title="Click to edit queued prompt"
              onclick={() => {
                editingQueueIdx = idx;
                editingQueueText = qitem.prompt;
              }}
            >
              {qitem.prompt}
            </button>
          {/if}
          <button type="button" class="qs-mini" disabled={idx === 0} aria-label="Move up" onclick={() => store.moveQueueItem(tab.id, idx, -1)}>
            ↑
          </button>
          <button
            type="button"
            class="qs-mini"
            disabled={idx === queue.items.length - 1}
            aria-label="Move down"
            onclick={() => store.moveQueueItem(tab.id, idx, 1)}
          >
            ↓
          </button>
          <button type="button" class="qs-mini" aria-label="Remove queued prompt" onclick={() => store.removeQueueItemWithUndo(tab.id, idx)}>
            ×
          </button>
        </div>
      {/each}
    </div>
  </div>
{/if}

<!-- M4: Context red-line bar (CTX-02) -->
{#if showRedLine && ctxInfo}
  <div class="redline-bar" role="status">
    <strong>Context {ctxInfo.pct}%</strong>
    <span class="rl-msg">Queued prompts are paused near the context limit.</span>
    <div class="rl-acts">
      <button type="button" class="rl-btn" onclick={() => store.sendFromComposer(tab.id, '/compact', 'send')}>
        Compact
      </button>
      <button type="button" class="rl-btn primary" onclick={() => store.startHandoff(tab.id)}>
        Hand off
      </button>
      <button type="button" class="rl-btn" onclick={() => store.releaseContextHold(tab.id)}>
        Send anyway
      </button>
    </div>
  </div>
{/if}

<!-- M3: Permission & Question cards above composer (PRM-04, ASK-04) -->
{#each pendingPerms as perm (`${perm.id}|${perm.requestId}`)}
  <PermissionCard
    {perm}
    hasQuestion={Boolean(activeAsk)}
    onAnswer={(choice, prefix) => store.answerPermission(perm.id, perm.requestId, choice, prefix)}
  />
{/each}

{#if activeAsk}
  <QuestionCard
    ask={activeAsk}
    choiceStyle={store.choiceStyle}
    onAnswer={(ans) => store.answerAsk(activeAsk, ans)}
    onSkip={() => store.skipAsk(activeAsk)}
  />
{/if}

<div
  class="composer"
  class:drop-active={dragOver}
  ondragover={(e) => {
    e.preventDefault();
    dragOver = true;
    dragShift = e.shiftKey;
  }}
  ondragleave={() => (dragOver = false)}
  ondrop={onDrop}
  role="region"
  aria-label="Composer"
>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="cgrip"
    role="separator"
    aria-orientation="horizontal"
    aria-label="Resize composer"
    onmousedown={onGripMouseDown}
    ondblclick={() => store.setComposerHeight(0)}
  ></div>

  {#if dragOver}
    <div class="drop-banner">
      {dragShift
        ? 'Drop to insert as text (files: an @path at the caret)'
        : 'Drop to attach as a chip · hold Shift to insert as text (files: an @path)'}
      {#if store.uiMode === 'power'}
        <div class="draft-row">
          <span class="dr-lbl">Engine</span>
          <select
            class="dr-select"
            aria-label="Session engine"
            value={draft.engine}
            onchange={(e) => {
              const val = (e.target as HTMLSelectElement).value as 'acp' | 'p';
              store.draftSettings = {
                ...store.draftSettings,
                [tab.id]: { ...draft, engine: val },
              };
            }}
          >
            <option value="acp">⚡ ACP (warm, interactive)</option>
            <option value="p">◷ Stream (one-shot -p)</option>
          </select>
        </div>
      {/if}
    </div>
  {/if}

  <!-- New-session draft extra rows (NEW-01..05) -->
  {#if tab.kind === 'draft' && draft}
    <div class="draft-rows">
      <div class="draft-row">
        <span class="dr-lbl">Folder</span>
        <input
          type="text"
          class="dr-input"
          value={draft.cwd}
          aria-label="Session folder"
          oninput={(e) => {
            store.draftSettings = {
              ...store.draftSettings,
              [tab.id]: { ...draft, cwd: (e.target as HTMLInputElement).value },
            };
          }}
        />
        <button type="button" class="dr-btn" onclick={browseDraftFolder}>
          <Icon name="folder_open" size={13} />
          <span>Browse</span>
        </button>
      </div>
      <div class="draft-row">
        <span class="dr-lbl">Name</span>
        <input
          type="text"
          class="dr-input"
          class:suggested={!draft.nameEdited}
          value={draft.name}
          aria-label="Session name"
          oninput={(e) => {
            store.draftSettings = {
              ...store.draftSettings,
              [tab.id]: {
                ...draft,
                name: (e.target as HTMLInputElement).value,
                nameEdited: true,
              },
            };
          }}
        />
      </div>
      {#if store.uiMode === 'power'}
        <div class="draft-row">
          <span class="dr-lbl">Engine</span>
          <select
            class="dr-select"
            aria-label="Session engine"
            value={draft.engine}
            onchange={(e) => {
              const val = (e.target as HTMLSelectElement).value as 'acp' | 'p';
              store.draftSettings = {
                ...store.draftSettings,
                [tab.id]: { ...draft, engine: val },
              };
            }}
          >
            <option value="acp">⚡ ACP (warm, interactive)</option>
            <option value="p">◷ Stream (one-shot -p)</option>
          </select>
        </div>
      {/if}
    </div>
  {/if}

  <!-- Context chips (CMP-03) -->
  {#if chips.length > 0 || store.selectedAgent}
    <div class="chips-row">
      {#if store.selectedAgent}
        <span class="chip agent-chip" title={`Next turns run as custom agent ${store.selectedAgent}`}>
          <span>🤖 {store.selectedAgent}</span>
          <button
            type="button"
            aria-label="Clear custom agent"
            onclick={() => {
              store.selectedAgent = '';
              focusBox();
            }}
          >
            ×
          </button>
        </span>
      {/if}
      {#each chips as chip, i (chip.id)}
        <span class="chip">
          <span class="chip-num">#{i + 1}</span>
          <strong>{chip.kind}</strong>
          <span class="chip-lbl">{chip.label}</span>
          <button
            type="button"
            aria-label={`Remove ${chip.label}`}
            onclick={() => {
              store.removeChip(tab.id, chip.id);
              focusBox();
            }}
          >
            ×
          </button>
        </span>
      {/each}
      {#if store.uiMode === 'power'}
        <div class="draft-row">
          <span class="dr-lbl">Engine</span>
          <select
            class="dr-select"
            aria-label="Session engine"
            value={draft.engine}
            onchange={(e) => {
              const val = (e.target as HTMLSelectElement).value as 'acp' | 'p';
              store.draftSettings = {
                ...store.draftSettings,
                [tab.id]: { ...draft, engine: val },
              };
            }}
          >
            <option value="acp">⚡ ACP (warm, interactive)</option>
            <option value="p">◷ Stream (one-shot -p)</option>
          </select>
        </div>
      {/if}
    </div>
  {/if}

  <!-- Slash Commands picker (CMP-08) -->
  {#if slashOpen && filteredSlash.length > 0}
    <div class="slash-menu" role="listbox" aria-label="Commands menu">
      {#each filteredSlash as sc, idx}
        <button
          type="button"
          class="slash-row"
          class:active={idx === slashIdx}
          role="option"
          aria-selected={idx === slashIdx}
          onclick={() => applySlash(sc.cmd)}
        >
          <span class="mono">{sc.cmd}</span>
          <span class="slash-desc">{sc.desc}</span>
        </button>
      {/each}
      {#if store.uiMode === 'power'}
        <div class="draft-row">
          <span class="dr-lbl">Engine</span>
          <select
            class="dr-select"
            aria-label="Session engine"
            value={draft.engine}
            onchange={(e) => {
              const val = (e.target as HTMLSelectElement).value as 'acp' | 'p';
              store.draftSettings = {
                ...store.draftSettings,
                [tab.id]: { ...draft, engine: val },
              };
            }}
          >
            <option value="acp">⚡ ACP (warm, interactive)</option>
            <option value="p">◷ Stream (one-shot -p)</option>
          </select>
        </div>
      {/if}
    </div>
  {/if}

  <div class="box-wrap">
    {#if isShellMode}
      <span class="ps-badge">PowerShell</span>
    {/if}
    <textarea
      bind:this={textareaEl}
      bind:value={text}
      rows="3"
      style={store.composerH > 0 ? `height:${store.composerH}px` : undefined}
      aria-label="Message to Antigravity"
      placeholder={activeAsk
        ? 'Answer the question (Enter answers · Ctrl+Enter sends a normal prompt)…'
        : tab.kind === 'draft'
          ? 'First prompt for the new session…'
          : 'Message Antigravity…'}
      title="Enter sends · Shift+Enter new line · / commands · ! PowerShell"
      oninput={onInput}
      onkeydown={onKeyDown}
      onkeyup={onKeyUp}
    ></textarea>
  </div>

  <!-- Control row (CMP-06, CMP-07) -->
  <div class="ctrl-row">
    <label class="ctrl-item" class:warn-lbl={store.selectedPolicy === 'allow-all'}>
      <span class="ctrl-cap">Permissions</span>
      <select
        aria-label="Permissions"
        value={tab.kind === 'draft' && draft ? draft.policy : store.selectedPolicy}
        onchange={(e) => {
          const val = (e.target as HTMLSelectElement).value as 'read-only' | 'scoped' | 'allow-all';
          store.setSessionPolicy(val);
          focusBox();
        }}
      >
        <option value="allow-all">Allow all</option>
        <option value="scoped">Scoped (asks)</option>
        <option value="read-only">Read only</option>
      </select>
    </label>

    <label class="ctrl-item">
      <span class="ctrl-cap">Model</span>
      <select
        class="model-select"
        aria-label="Model"
        title={activeModelObj?.label || activeModelId}
        value={activeModelId}
        onchange={(e) => onModelChange((e.target as HTMLSelectElement).value)}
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

    {#if availableEfforts.length > 0 || activeEffortVal !== ''}
      <label class="ctrl-item">
        <span class="ctrl-cap">Effort</span>
        <select
          aria-label="Effort"
          value={activeEffortVal}
          onchange={(e) => {
            const val = (e.target as HTMLSelectElement).value;
            store.selectedEffort = val;
            if (tab.kind === 'draft' && draft) {
              store.draftSettings = { ...store.draftSettings, [tab.id]: { ...draft, effort: val } };
            }
            focusBox();
          }}
        >
          <option value="">
            {activeModelObj?.defaultEffort ? `Default (${activeModelObj.defaultEffort})` : 'Model default'}
          </option>
          {#each (availableEfforts.length > 0 ? availableEfforts : store.efforts) as ef}
            <option value={ef}>{ef}</option>
          {/each}
        </select>
      </label>
    {/if}

    <button
      type="button"
      class="mic-btn"
      class:listening={listeningVoice}
      title="Voice input (en-US)"
      aria-label="Voice input"
      onclick={toggleVoice}
    >
      <Icon name="mic" size={14} />
    </button>

    <div class="ctrl-spacer"></div>

    {#if tab.running}
      <span class="ctrl-hint">Stop turn Esc Esc</span>
      <span class="ctrl-hint steer-hint">Ctrl ⤳</span>
    {/if}

    <button
      type="button"
      class="send-btn"
      disabled={!text.trim() || isStarting}
      title={tab.running ? 'A turn is running: Enter queues · Ctrl+Enter steers' : 'Send prompt (Enter)'}
      onclick={(e) => submit(e.ctrlKey && Boolean(tab.running))}
    >
      {primaryLabel}
    </button>
  </div>
</div>

<style>
  .queue-strip {
    border-top: 1px solid var(--line);
    background: var(--panel);
    max-height: 180px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .qs-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 12px;
    font-size: 11.5px;
    color: var(--dim);
    border-bottom: 1px solid var(--line);
  }
  .qs-list {
    overflow-y: auto;
    padding: 4px 12px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .qs-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .qs-num {
    color: var(--dim);
    font-variant-numeric: tabular-nums;
  }
  .qs-text {
    flex: 1;
    border: 0;
    background: transparent;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
    padding: 2px 4px;
  }
  .qs-text:hover {
    background: var(--hover);
  }
  .qs-edit {
    flex: 1;
    padding: 2px 6px;
    border: 1px solid var(--acc);
    border-radius: var(--radius);
    background: var(--bg);
  }
  .qs-btn,
  .qs-mini {
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    cursor: pointer;
    font-size: 11px;
    padding: 1px 6px;
  }
  .composer {
    position: relative;
    background: var(--bg2);
    border-top: 1px solid var(--line);
    padding: 4px 12px 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .composer.drop-active {
    outline: 2px dashed var(--acc);
    outline-offset: -3px;
  }
  .drop-banner {
    font-size: 11.5px;
    color: var(--acc);
    font-weight: 600;
  }
  .cgrip {
    height: 6px;
    cursor: ns-resize;
    margin: -2px 0 0;
    border-radius: 3px;
  }
  .cgrip:hover {
    background: var(--hover);
  }
  .draft-rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .draft-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .dr-lbl {
    width: 48px;
    font-size: 11.5px;
    color: var(--dim);
  }
  .dr-input {
    flex: 1;
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 12px;
  }
  .dr-input.suggested {
    font-style: italic;
    color: var(--dim);
  }
  .dr-select {
    height: 26px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .redline-bar {
    margin: 4px 12px;
    padding: 6px 10px;
    border: 1px solid var(--err);
    border-left: 3px solid var(--err);
    background: color-mix(in srgb, var(--err) 10%, var(--bg));
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .rl-msg {
    color: var(--dim);
    flex: 1;
  }
  .rl-acts {
    display: flex;
    gap: 6px;
  }
  .rl-btn {
    padding: 3px 9px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .rl-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .dr-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    cursor: pointer;
    font-size: 11.5px;
  }
  .chips-row {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .chip {
    max-width: 320px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: 10px;
    background: var(--panel);
    border: 1px solid var(--line);
    font-size: 11.5px;
  }
  .chip-num {
    font-weight: 700;
    color: var(--acc);
  }
  .chip-lbl {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip button {
    border: 0;
    background: transparent;
    cursor: pointer;
    padding: 0 2px;
  }
  .slash-menu {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 100%;
    z-index: 55;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 10px 30px var(--shade-25);
    padding: 4px;
  }
  .slash-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .slash-row.active,
  .slash-row:hover {
    background: var(--sel);
  }
  .slash-desc {
    color: var(--dim);
    font-size: 11.5px;
  }
  .box-wrap {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .ps-badge {
    position: absolute;
    top: 6px;
    right: 8px;
    padding: 1px 6px;
    border-radius: 3px;
    background: var(--shell-chip-bg);
    color: var(--shell-chip-fg);
    font-size: 11px;
    font-weight: 600;
    pointer-events: none;
  }
  textarea {
    width: 100%;
    min-height: 64px;
    resize: none;
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--fg);
  }
  .ctrl-row {
    display: flex;
    align-items: center;
    gap: 6px 8px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .ctrl-item {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
    min-width: 0;
  }
  .ctrl-cap {
    font-size: 11px;
    color: var(--dim);
    white-space: nowrap;
  }
  .ctrl-item.warn-lbl select {
    color: var(--warn);
    border-color: var(--warn);
  }
  .ctrl-item select {
    height: 24px;
    max-width: 180px;
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 11.5px;
  }
  .ctrl-item select.model-select {
    max-width: 260px;
  }
  .mic-btn {
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .mic-btn.listening {
    border-color: var(--err);
    color: var(--err);
  }
  .ctrl-spacer {
    flex: 1 1 8px;
    min-width: 4px;
  }
  .ctrl-hint {
    font-size: 11px;
    color: var(--dim);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .send-btn {
    flex-shrink: 0;
    padding: 4px 14px;
    border: 1px solid var(--acc2);
    border-radius: var(--radius);
    background: var(--acc2);
    color: var(--on-accent-strong);
    font-weight: 600;
    cursor: pointer;
    font-size: 12px;
  }
  .send-btn:hover:not(:disabled) {
    filter: brightness(0.92);
  }
</style>
