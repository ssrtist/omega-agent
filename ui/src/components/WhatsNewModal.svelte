<script lang="ts">
  import { WHATS_NEW_ITEMS } from '../lib/guidance.ts';

  interface Props {
    fromVersion: string;
    toVersion: string;
    onShowTopic: (topic: string) => void;
    onReleaseNotes: () => void;
    onClose: () => void;
  }

  let { fromVersion, toVersion, onShowTopic, onReleaseNotes, onClose }: Props = $props();
</script>

<div class="wnw-backdrop" role="presentation">
  <div class="wnw-modal" role="dialog" aria-modal="true" aria-label="What's new">
    <header class="wnw-head">
      <div>
        <h2>What's new in Simple Harness {toVersion}</h2>
        {#if fromVersion}
          <p class="wnw-sub">You upgraded from {fromVersion} to {toVersion}.</p>
        {/if}
      </div>
      <button type="button" class="wnw-x" aria-label="Close" onclick={onClose}>×</button>
    </header>

    <ul class="wnw-list">
      {#each WHATS_NEW_ITEMS as item}
        <li>
          <div class="wnw-text">
            <strong>{item.title}</strong>
            <span>{item.summary}</span>
          </div>
          <button type="button" class="wnw-btn" onclick={() => onShowTopic(item.topic)}>
            Show me
          </button>
        </li>
      {/each}
    </ul>

    <footer class="wnw-foot">
      <button type="button" class="wnw-btn" onclick={onReleaseNotes}>Release notes</button>
      <button type="button" class="wnw-btn primary" onclick={onClose}>Got it</button>
    </footer>
  </div>
</div>

<style>
  .wnw-backdrop {
    position: fixed;
    inset: 0;
    background: var(--backdrop-dialog);
    z-index: 95;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .wnw-modal {
    width: min(560px, 92vw);
    background: var(--bg);
    border: 1px solid var(--line);
    box-shadow: 0 8px 28px var(--shade-35);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .wnw-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
  }
  .wnw-head h2 {
    margin: 0;
    font-size: 15px;
  }
  .wnw-sub {
    margin: 3px 0 0;
    font-size: 12px;
    color: var(--dim);
  }
  .wnw-x {
    border: none;
    background: transparent;
    color: var(--dim);
    font-size: 18px;
    cursor: pointer;
  }
  .wnw-list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .wnw-list li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border: 1px solid var(--line);
    background: var(--panel);
  }
  .wnw-text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .wnw-text span {
    color: var(--dim);
    font-size: 11.5px;
  }
  .wnw-foot {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .wnw-btn {
    padding: 4px 12px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    cursor: pointer;
  }
  .wnw-btn.primary {
    background: var(--acc);
    border-color: var(--acc);
    color: var(--on-accent);
  }
</style>
