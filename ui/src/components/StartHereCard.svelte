<script lang="ts">
  import type { StartHereStep } from '../lib/guidance.ts';

  interface Props {
    steps: StartHereStep[];
    onStepAction: (step: StartHereStep) => void;
    onHide: () => void;
  }

  let { steps, onStepAction, onHide }: Props = $props();

  let doneCount = $derived(steps.filter((s) => s.done).length);
  let firstOpenId = $derived(steps.find((s) => !s.done)?.id ?? null);
  let pct = $derived(steps.length > 0 ? Math.round((doneCount / steps.length) * 100) : 0);
</script>

<section class="sth-card" aria-label="Start here checklist">
  <div class="sth-head">
    <div>
      <strong>Start here</strong>
      <span class="sth-sub">{doneCount} of {steps.length} done</span>
    </div>
    <button type="button" class="sth-hide" onclick={onHide}>Hide</button>
  </div>

  <div class="sth-bar" role="progressbar" aria-valuenow={doneCount} aria-valuemin={0} aria-valuemax={steps.length}>
    <div class="sth-fill" style={`width:${pct}%`}></div>
  </div>

  <ol class="sth-list">
    {#each steps as step (step.id)}
      <li class="sth-row" class:done={step.done}>
        <span class="sth-check" aria-hidden="true">{step.done ? '✓' : '○'}</span>
        <span class="sth-title">{step.title}</span>
        {#if !step.done || step.keepActionWhenDone}
          <button
            type="button"
            class="sth-btn"
            class:primary={step.id === firstOpenId}
            onclick={() => onStepAction(step)}
          >
            {step.actionLabel}
          </button>
        {/if}
      </li>
    {/each}
  </ol>
</section>

<style>
  .sth-card {
    max-width: 560px;
    width: 100%;
    padding: 14px 16px;
    border: 1px solid var(--line);
    background: var(--panel);
    display: flex;
    flex-direction: column;
    gap: 10px;
    text-align: left;
  }
  .sth-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .sth-sub {
    margin-left: 8px;
    font-size: 11.5px;
    color: var(--dim);
  }
  .sth-hide {
    border: none;
    background: transparent;
    color: var(--dim);
    font-size: 11.5px;
    cursor: pointer;
  }
  .sth-hide:hover {
    color: var(--fg);
  }
  .sth-bar {
    height: 5px;
    background: var(--bg2);
    overflow: hidden;
  }
  .sth-fill {
    height: 100%;
    background: var(--acc);
  }
  .sth-list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sth-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }
  .sth-row.done .sth-title {
    color: var(--dim);
    text-decoration: line-through;
  }
  .sth-check {
    width: 16px;
    text-align: center;
    color: var(--ok);
    font-weight: 700;
  }
  .sth-row:not(.done) .sth-check {
    color: var(--dim);
  }
  .sth-title {
    flex: 1;
  }
  .sth-btn {
    padding: 3px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    cursor: pointer;
  }
  .sth-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
</style>
