<script lang="ts">
  import '@xterm/xterm/css/xterm.css';
  import { FitAddon } from '@xterm/addon-fit';
  import { SearchAddon } from '@xterm/addon-search';
  import { WebLinksAddon } from '@xterm/addon-web-links';
  import { Terminal } from '@xterm/xterm';
  import { onDestroy, onMount, untrack } from 'svelte';
  import { call, ptyAttach, ptyOpen, ptyResize, ptyWrite } from '../lib/api.ts';
  import { renderMarkdown } from '../lib/md.ts';
  import { foldEvents } from '../lib/model.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { WorkspaceTab } from '../lib/tabs.ts';
  import {
    buildTerminalChatPrompt,
    parseOsc52Clipboard,
    parseTerminalChatReply,
    pickTerminalTheme,
    wrapMultilinePowerShell,
  } from '../lib/terminal.ts';

  interface Props {
    tab: WorkspaceTab;
  }

  let { tab }: Props = $props();

  let hostEl: HTMLDivElement | undefined = $state();
  let chatInputEl: HTMLInputElement | undefined = $state();
  let term: Terminal | null = null;
  let fit: FitAddon | null = null;
  let search: SearchAddon | null = null;
  let resizeObs: ResizeObserver | null = null;

  const initTab = untrack(() => tab);
  let ptyId = $state(initTab.ptyId ?? '');
  let shellKind = $state(initTab.terminalKind ?? 'shell');
  let shellName = $state('pwsh');
  let cwd = $state(initTab.terminalCwd ?? store.workspace);
  let lastCmd = $state<{ cmd: string; exitCode: number } | null>(null);
  let pendingCmdText = '';
  let exited = $state(false);
  let exitCode = $state<number | null>(null);
  const ptyDecoder = new TextDecoder('utf-8', { fatal: false });
  let cachedWatchPattern = '';
  let cachedWatchRe: RegExp | null = null;

  // Find bar (Ctrl+Shift+F, TRM-04)
  let findOpen = $state(false);
  let findQuery = $state('');

  // Terminal Chat state (TCH-01..07)
  let chatExpanded = $state(false);
  let chatHeightPct = $state(33);
  let chatInput = $state('');
  let chatSessionId = $state(initTab.terminalChatSessionId ?? '');
  let selectionChip = $state('');
  let includeTail = $state(true);
  let includeLastCmd = $state(false);
  let watchOpen = $state(false);
  let watchMode = $state<'finish' | 'regex'>('finish');
  let watchRegex = $state('');
  let watchActive = $state(false);
  let recentPlainText = '';

  let isPowerShellTab = $derived(shellKind === 'shell' || shellKind === 'skill');
  let chatConv = $derived(chatSessionId ? store.conversations[chatSessionId] : null);
  let chatItems = $derived(
    chatConv ? foldEvents(chatConv.events, chatConv.streamingDelta, Boolean(chatSessionId && store.tabs.find((t) => t.id === chatSessionId)?.running)) : [],
  );

  // Sync terminal theme with shell + app HC theme (TRM-03)
  $effect(() => {
    if (term) {
      term.options.theme = pickTerminalTheme(shellName, store.theme);
    }
  });

  function readTailLines(maxLines: number): string {
    if (!term) return '';
    const buf = term.buffer.active;
    const total = buf.length;
    const start = Math.max(0, total - maxLines);
    const lines: string[] = [];
    for (let i = start; i < total; i++) {
      const ln = buf.getLine(i);
      if (ln) lines.push(ln.translateToString(true));
    }
    return lines.join('\n').trim().slice(-20_000);
  }

  function handleChunk(bytes: Uint8Array) {
    if (!term) return;
    term.write(bytes);
    if (watchActive && watchMode === 'regex' && watchRegex.trim()) {
      recentPlainText = (recentPlainText + ptyDecoder.decode(bytes, { stream: true })).slice(-8000);
      try {
        if (watchRegex !== cachedWatchPattern) {
          cachedWatchPattern = watchRegex;
          cachedWatchRe = new RegExp(watchRegex, 'i');
        }
        if (cachedWatchRe?.test(recentPlainText)) {
          watchActive = false;
          store.showToast(`Terminal watch matched "${watchRegex}".`, 'warn', 'Ask', () => {
            chatExpanded = true;
            chatInputEl?.focus();
          });
        }
      } catch {
        cachedWatchRe = null;
      }
    }
  }

  function insertCodeIntoTerminal(code: string, run: boolean) {
    if (!ptyId || exited) return;
    const payload = wrapMultilinePowerShell(code);
    ptyWrite(ptyId, run ? `${payload}\r` : payload).catch(() => {});
    term?.focus();
  }

  async function askTerminalChat(overrideQuestion?: string) {
    const q = (overrideQuestion ?? chatInput).trim();
    if (!q) return;
    chatInput = '';
    chatExpanded = true;

    const tail = includeTail ? readTailLines(store.terminalChatLines) : '';
    const prompt = buildTerminalChatPrompt(q, {
      cwd,
      shell: shellName,
      selection: selectionChip || undefined,
      tailText: selectionChip ? undefined : tail,
      lastCommand: includeLastCmd && lastCmd ? lastCmd : undefined,
    });
    selectionChip = '';

    const folderLabel = cwd.split(/[\\/]/).filter(Boolean).pop() || 'Terminal';
    const res = await call<{ id: string }>('send_prompt', {
      id: chatSessionId || undefined,
      prompt,
      cwd,
      name: `Terminal · ${folderLabel}`,
      policy: store.selectedPolicy,
      model: 'auto',
      acp: false,
      now: true,
    }).catch((e) => {
      store.showToast(`Terminal Chat failed: ${String(e)}`, 'error');
      return null;
    });

    if (res?.id) {
      chatSessionId = res.id;
      store.tabs = store.tabs.map((t) =>
        t.id === tab.id ? { ...t, terminalChatSessionId: res.id } : t,
      );
      const prev = store.ensureConv(res.id);
      store.conversations = {
        ...store.conversations,
        [res.id]: {
          ...prev,
          events: [
            ...prev.events,
            {
              id: `tc-u-${Date.now()}`,
              type: 'user.message',
              timestamp: new Date().toISOString(),
              data: { content: q },
            },
          ],
        },
      };
    }
  }

  onMount(async () => {
    if (!hostEl) return;
    term = new Terminal({
      fontFamily: "Cascadia Mono, Consolas, 'Courier New', monospace",
      fontSize: 13,
      minimumContrastRatio: 1,
      scrollback: 5000,
      theme: pickTerminalTheme(shellName, store.theme),
    });
    fit = new FitAddon();
    search = new SearchAddon();
    term.loadAddon(fit);
    term.loadAddon(search);
    term.loadAddon(
      new WebLinksAddon((_e, uri) => {
        store.openLink(uri, uri, cwd);
      }),
    );
    term.open(hostEl);
    fit.fit();

    // TRM-05: OSC 52 clipboard write (refuses reads `?`)
    term.parser.registerOscHandler(52, (data) => {
      const text = parseOsc52Clipboard(data);
      if (text !== null) {
        navigator.clipboard?.writeText(text).catch(() => {});
        store.showToast('Copied.', 'ok');
      }
      return true;
    });

    // TRM-06: OSC 7 current working directory tracking
    term.parser.registerOscHandler(7, (data) => {
      const m = data.match(/^file:\/\/\/(.+)$/i);
      if (m) {
        const nextCwd = decodeURIComponent(m[1]).replace(/\//g, '\\');
        if (nextCwd && nextCwd !== cwd) {
          cwd = nextCwd;
          const folderLabel = nextCwd.split(/[\\/]/).filter(Boolean).pop() || nextCwd;
          store.tabs = store.tabs.map((t) =>
            t.id === tab.id
              ? { ...t, terminalCwd: nextCwd, title: `${shellName}: ${folderLabel}` }
              : t,
          );
        }
      }
      return true;
    });

    // TRM-06: OSC 633;E command line & OSC 133;D exit code
    term.parser.registerOscHandler(633, (data) => {
      if (data.startsWith('E;')) {
        pendingCmdText = data.slice(2).trim();
      }
      return true;
    });
    term.parser.registerOscHandler(133, (data) => {
      if (data.startsWith('D;')) {
        const code = Number(data.slice(2)) || 0;
        if (pendingCmdText) {
          lastCmd = { cmd: pendingCmdText, exitCode: code };
          pendingCmdText = '';
        }
        if (watchActive && watchMode === 'finish') {
          watchActive = false;
          store.showToast(`Command finished (exit ${code}).`, code === 0 ? 'ok' : 'warn', 'Ask', () => {
            chatExpanded = true;
            chatInputEl?.focus();
          });
        }
      }
      return true;
    });

    // TRM-04: Terminal key handling & Omega Agent layout-key passthrough
    term.attachCustomKeyEventHandler((ev) => {
      if (ev.type !== 'keydown') return true;
      // Pass Alt+1..4 / Alt+` and Ctrl+Tab / Ctrl+Shift+PgUp/PgDn to Omega Agent
      if (ev.altKey && !ev.ctrlKey && (['1', '2', '3', '4'].includes(ev.key) || ev.code === 'Backquote')) {
        return false;
      }
      if (ev.ctrlKey && (ev.key === 'Tab' || (ev.shiftKey && (ev.key === 'PageUp' || ev.key === 'PageDown')))) {
        return false;
      }
      // Ctrl+C copies when selection exists, else sends ^C
      if (ev.ctrlKey && !ev.shiftKey && ev.key.toLowerCase() === 'c') {
        const sel = term?.getSelection();
        if (sel) {
          navigator.clipboard?.writeText(sel).catch(() => {});
          term?.clearSelection();
          store.showToast('Copied.', 'ok');
          return false;
        }
      }
      // Ctrl+V pastes
      if (ev.ctrlKey && !ev.shiftKey && ev.key.toLowerCase() === 'v') {
        navigator.clipboard?.readText().then((t) => {
          if (t && ptyId) ptyWrite(ptyId, t).catch(() => {});
        }).catch(() => {});
        return false;
      }
      // Ctrl+Shift+F opens find bar
      if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === 'f') {
        ev.preventDefault();
        findOpen = !findOpen;
        return false;
      }
      // Ctrl+Shift+A opens Terminal Chat with current selection (TCH-04)
      if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === 'a' && isPowerShellTab) {
        ev.preventDefault();
        const sel = term?.getSelection() ?? '';
        if (sel.trim()) selectionChip = sel.trim();
        chatExpanded = true;
        requestAnimationFrame(() => chatInputEl?.focus());
        return false;
      }
      return true;
    });

    term.onData((data) => {
      if (ptyId && !exited) {
        ptyWrite(ptyId, data).catch(() => {});
      }
    });

    // Attach to existing PTY or open a fresh ConPTY
    if (ptyId) {
      const snap = await ptyAttach(ptyId, handleChunk).catch(() => null);
      if (snap?.snapshot) {
        const bin = atob(snap.snapshot);
        const arr = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
        term.write(arr);
      }
      if (snap && snap.exit !== null) {
        exited = true;
        exitCode = snap.exit;
      }
    } else {
      try {
        const opened = await ptyOpen(
          {
            kind: shellKind,
            cwd,
            sessionId: tab.terminalSessionId,
            cols: term.cols,
            rows: term.rows,
          },
          handleChunk,
        );
        ptyId = opened.id;
        shellName = opened.shell;
        cwd = opened.folder;
        term.options.theme = pickTerminalTheme(shellName, store.theme);
        store.tabs = store.tabs.map((t) =>
          t.id === tab.id ? { ...t, ptyId: opened.id, terminalCwd: opened.folder } : t,
        );
      } catch (e) {
        term.writeln(`\r\nCould not start terminal: ${String(e)}`);
        exited = true;
      }
    }

    resizeObs = new ResizeObserver(() => {
      if (!fit || !term) return;
      try {
        fit.fit();
        if (ptyId && !exited) {
          ptyResize(ptyId, term.cols, term.rows).catch(() => {});
        }
      } catch {
        // ignore layout race
      }
    });
    resizeObs.observe(hostEl);
    term.focus();
  });

  onDestroy(() => {
    resizeObs?.disconnect();
    term?.dispose();
    term = null;
  });

  function onTerminalDrop(e: DragEvent) {
    e.preventDefault();
    const txt = e.dataTransfer?.getData('text/plain');
    if (txt && ptyId && !exited) {
      // TCH-05: Dropped text is typed onto command line without Enter
      ptyWrite(ptyId, wrapMultilinePowerShell(txt)).catch(() => {});
      term?.focus();
    }
  }
</script>

<div class="term-wrap" ondragover={(e) => e.preventDefault()} ondrop={onTerminalDrop} role="region" aria-label="Terminal">
  {#if findOpen}
    <div class="term-find" role="search">
      <input
        type="text"
        bind:value={findQuery}
        placeholder="Find in terminal…"
        aria-label="Find in terminal"
        onkeydown={(e) => {
          if (e.key === 'Enter') search?.findNext(findQuery, { incremental: false });
          if (e.key === 'Escape') findOpen = false;
        }}
      />
      <button type="button" class="tc-btn" onclick={() => search?.findPrevious(findQuery)}>Prev</button>
      <button type="button" class="tc-btn" onclick={() => search?.findNext(findQuery)}>Next</button>
      <button type="button" class="tc-btn" onclick={() => (findOpen = false)}>×</button>
    </div>
  {/if}

  <div bind:this={hostEl} class="term-host"></div>

  {#if exited}
    <div class="term-exit">Terminal exited{exitCode !== null ? ` (code ${exitCode})` : ''}.</div>
  {/if}

  <!-- TCH-01..07: Docked Terminal Chat strip (PowerShell tabs only) -->
  {#if isPowerShellTab}
    <div class="tchat" style={chatExpanded ? `max-height:${chatHeightPct}%` : undefined}>
      {#if chatExpanded}
        <div class="tc-history">
          {#if chatItems.length === 0}
            <div class="tc-empty">Ask a question about the terminal output below.</div>
          {:else}
            {#each chatItems as it (it.id)}
              {#if it.kind === 'user'}
                <div class="tc-msg user"><strong>You:</strong> {it.content}</div>
              {:else if it.kind === 'assistant'}
                {@const parsed = parseTerminalChatReply(it.content)}
                <div class="tc-msg asst">
                  <div class="md">{@html renderMarkdown(it.content)}</div>
                  {#if parsed.codeBlocks.length > 0}
                    <div class="tc-blocks">
                      {#each parsed.codeBlocks as blk}
                        <div class="tc-blk">
                          <span class="mono">{blk.lang}</span>
                          <button type="button" class="tc-btn" onclick={() => insertCodeIntoTerminal(blk.code, false)}>
                            Insert
                          </button>
                          <button type="button" class="tc-btn primary" onclick={() => insertCodeIntoTerminal(blk.code, true)}>
                            Run
                          </button>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
            {/each}
          {/if}
        </div>
      {/if}

      <div class="tc-strip">
        <div class="tc-chips">
          {#if selectionChip}
            <button type="button" class="tc-chip" onclick={() => (selectionChip = '')}>Selection ×</button>
          {:else if includeTail}
            <button type="button" class="tc-chip" onclick={() => (includeTail = false)}>
              Last {store.terminalChatLines} lines ×
            </button>
          {/if}
          <span class="tc-chip dim">{shellName}</span>
          {#if lastCmd && lastCmd.exitCode !== 0}
            <button
              type="button"
              class="tc-chip warn"
              onclick={() => {
                includeLastCmd = true;
                askTerminalChat(`Explain why "${lastCmd?.cmd}" failed with exit code ${lastCmd?.exitCode} and suggest a fix.`);
              }}
            >
              ⚠ Explain
            </button>
          {/if}
        </div>

        <input
          bind:this={chatInputEl}
          type="text"
          class="tc-in"
          bind:value={chatInput}
          placeholder="Ask about this terminal… (Ctrl+Shift+A in the terminal)"
          aria-label="Ask about this terminal"
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              askTerminalChat();
            } else if (e.key === 'Escape') {
              chatExpanded = false;
              term?.focus();
            }
          }}
        />
        <button type="button" class="tc-btn primary" disabled={!chatInput.trim()} onclick={() => askTerminalChat()}>
          Ask
        </button>
        <button
          type="button"
          class="tc-btn"
          class:active={watchActive}
          title="Watch terminal output"
          onclick={() => (watchOpen = !watchOpen)}
        >
          👁 Watch
        </button>
        <button
          type="button"
          class="tc-btn"
          onclick={() => (chatExpanded = !chatExpanded)}
        >
          {chatExpanded ? '▾ Chat' : '▴ Chat'}
        </button>
      </div>

      {#if watchOpen}
        <div class="tc-watch">
          <label>
            <input type="radio" name="wmode" checked={watchMode === 'finish'} onchange={() => (watchMode = 'finish')} />
            <span>When command finishes</span>
          </label>
          <label>
            <input type="radio" name="wmode" checked={watchMode === 'regex'} onchange={() => (watchMode = 'regex')} />
            <span>When output matches:</span>
          </label>
          {#if watchMode === 'regex'}
            <input type="text" class="tc-in" bind:value={watchRegex} placeholder="Regex pattern…" />
          {/if}
          <button
            type="button"
            class="tc-btn primary"
            onclick={() => {
              watchActive = true;
              watchOpen = false;
              store.showToast('Terminal watch armed.', 'info');
            }}
          >
            Arm
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .term-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg);
  }
  .term-find {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .term-find input {
    flex: 1;
    padding: 2px 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .term-host {
    flex: 1;
    min-height: 120px;
    overflow: hidden;
    padding: 4px;
  }
  .term-exit {
    padding: 4px 10px;
    background: var(--panel);
    border-top: 1px solid var(--line);
    font-size: 11.5px;
    color: var(--dim);
  }
  .tchat {
    border-top: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }
  .tc-history {
    overflow: auto;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 220px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
  }
  .tc-empty {
    font-size: 12px;
    color: var(--dim);
    font-style: italic;
  }
  .tc-msg {
    font-size: 12px;
  }
  .tc-blocks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  .tc-blk {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 6px;
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 11px;
  }
  .tc-strip {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
  }
  .tc-chips {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .tc-chip {
    padding: 2px 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11px;
    cursor: pointer;
  }
  .tc-chip.warn {
    border-color: var(--warn);
    color: var(--warn);
  }
  .tc-in {
    flex: 1;
    min-width: 120px;
    padding: 3px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
  }
  .tc-btn {
    padding: 3px 8px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
    flex-shrink: 0;
  }
  .tc-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .tc-btn.active {
    border-color: var(--acc);
    color: var(--acc);
  }
  .tc-watch {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 5px 10px;
    border-top: 1px solid var(--line);
    font-size: 11.5px;
  }
</style>
