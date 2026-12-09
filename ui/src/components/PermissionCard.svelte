<script lang="ts">
  import type { OpenPermission } from '../lib/permissions.ts';
  import Icon from './Icon.svelte';

  interface Props {
    perm: OpenPermission;
    hasQuestion?: boolean;
    onAnswer: (choice: 'once' | 'session' | 'deny', alwaysPrefix?: string) => void;
  }

  let { perm, hasQuestion = false, onAnswer }: Props = $props();

  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => {
      now = Date.now();
    }, 1000);
    return () => clearInterval(t);
  });

  let remainingSec = $derived.by(() => {
    if (perm.attended && !perm.unattended) return null;
    const elapsed = Math.floor((now - perm.at) / 1000);
    return Math.max(0, perm.timeoutSec - elapsed);
  });

  let canSession = $derived(perm.options.includes('allow_always'));
  let titleText = $derived(
    perm.toolKind === 'execute'
      ? 'Antigravity wants to run a command'
      : `Antigravity asks to use a tool: ${perm.title || perm.toolKind}`,
  );
</script>

<section class="perm-card" aria-label="Permission request">
  <div class="pc-head">
    <div class="pc-title">
      <Icon name="shield" size={15} />
      <strong>{titleText}</strong>
    </div>
    <div class="pc-meta">
      {#if remainingSec !== null}
        <span class="pc-timer">Auto-denies in {remainingSec}s</span>
      {/if}
    </div>
  </div>

  <pre class="pc-cmd">{perm.command}</pre>

  <div class="pc-info">
    {#if perm.cwd}
      <span class="mono pc-cwd" title={perm.cwd}>{perm.cwd}</span>
    {/if}
    <span class="pc-why">{perm.why || 'Not in your always-allowed commands.'}</span>
  </div>

  <div class="pc-actions">
    <button
      type="button"
      class="pc-btn primary"
      title="Allow once (Alt+O)"
      onclick={() => onAnswer('once')}
    >
      Allow once <kbd>Alt+O</kbd>
    </button>

    {#if canSession}
      <button
        type="button"
        class="pc-btn"
        title={hasQuestion ? 'Allow this exact command for this session' : 'Allow this exact command for this session (Alt+S)'}
        onclick={() => onAnswer('session')}
      >
        Allow for this session{#if !hasQuestion} <kbd>Alt+S</kbd>{/if}
      </button>
    {/if}

    {#if perm.suggest}
      <button
        type="button"
        class="pc-btn accent"
        title={`Save '${perm.suggest}' to always-allowed commands and run once`}
        onclick={() => onAnswer('once', perm.suggest ?? undefined)}
      >
        Always allow commands starting with <code>{perm.suggest}</code>
      </button>
    {/if}

    <div class="pc-spacer"></div>

    <button
      type="button"
      class="pc-btn danger"
      title="Deny (Alt+D)"
      onclick={() => onAnswer('deny')}
    >
      Deny <kbd>Alt+D</kbd>
    </button>
  </div>
</section>

<style>
  .perm-card {
    margin: 6px 12px 4px;
    padding: 10px 12px;
    border: 1px solid var(--warn);
    border-left: 3px solid var(--warn);
    border-radius: 6px;
    background: color-mix(in srgb, var(--warn) 10%, var(--bg));
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .pc-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--fg);
  }
  .pc-timer {
    font-size: 11px;
    color: var(--warn);
    font-weight: 600;
  }
  .pc-cmd {
    margin: 0;
    padding: 7px 9px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    font-family: var(--mono);
    font-size: 12px;
    color: var(--fg);
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 110px;
    overflow: auto;
  }
  .pc-info {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    font-size: 11.5px;
    color: var(--dim);
  }
  .pc-cwd {
    max-width: 340px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .pc-spacer {
    flex: 1;
  }
  .pc-btn {
    padding: 4px 10px;
    border-radius: 4px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
  }
  .pc-btn:hover {
    background: var(--hover);
  }
  .pc-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
  .pc-btn.accent {
    border-color: var(--acc);
    color: var(--acc);
  }
  .pc-btn.danger {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .pc-btn.danger:hover {
    background: color-mix(in srgb, var(--err) 12%, var(--bg));
  }
  kbd {
    font-family: var(--mono);
    font-size: 11px;
    opacity: 0.8;
  }
  code {
    font-family: var(--mono);
    font-size: 11.5px;
  }
</style>
