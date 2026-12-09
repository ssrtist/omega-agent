<script lang="ts">
  import type { HintItem } from '../lib/guidance.ts';

  interface Props {
    hints: HintItem[];
    onDismiss: (dontShowAgain: boolean) => void;
    onSeen: (hintId: string) => void;
  }

  let { hints, onDismiss, onSeen }: Props = $props();

  let index = $state(0);
  let dontShow = $state(false);
  let current = $derived(hints[index] ?? hints[0]);

  $effect(() => {
    if (current) onSeen(current.id);
  });

  function next() {
    if (index + 1 < hints.length) {
      index += 1;
    } else {
      onDismiss(dontShow);
    }
  }
</script>

{#if current}
  <aside class="hint-card" aria-label="Startup tip">
    <div class="hc-head">
      <span class="hc-num">{index + 1}/{hints.length}</span>
      <strong>{current.title}</strong>
      <button type="button" class="hc-x" aria-label="Close hints" onclick={() => onDismiss(dontShow)}>
        ×
      </button>
    </div>
    <p class="hc-body">{current.body}</p>
    <div class="hc-foot">
      <label class="hc-chk">
        <input type="checkbox" bind:checked={dontShow} />
        <span>Don't show hints at startup</span>
      </label>
      <button type="button" class="hc-next" onclick={next}>
        {index + 1 < hints.length ? 'Next' : 'Done'}
      </button>
    </div>
  </aside>
{/if}

<style>
  .hint-card {
    position: fixed;
    right: 14px;
    bottom: 34px;
    width: 340px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-left: 3px solid var(--acc);
    background: var(--bg);
    box-shadow: 0 4px 16px var(--shade-22);
    z-index: 65;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .hc-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
  }
  .hc-num {
    font-size: 11px;
    color: var(--dim);
    font-family: var(--mono);
  }
  .hc-head strong {
    flex: 1;
  }
  .hc-x {
    border: none;
    background: transparent;
    color: var(--dim);
    font-size: 15px;
    cursor: pointer;
  }
  .hc-body {
    margin: 0;
    font-size: 12px;
    color: var(--fg);
  }
  .hc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 2px;
  }
  .hc-chk {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--dim);
  }
  .hc-next {
    padding: 3px 10px;
    border: 1px solid var(--acc);
    background: var(--acc);
    color: var(--on-accent);
    font-size: 11.5px;
    cursor: pointer;
  }
</style>
