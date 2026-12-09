<script lang="ts">
  import { onMount } from 'svelte';
  import type { ModalConfig } from '../lib/store.svelte.ts';
  import Icon from './Icon.svelte';

  interface Props {
    config: ModalConfig;
  }

  let { config }: Props = $props();

  let dialogEl: HTMLDivElement | undefined = $state();
  let inputVal = $state('');
  let offsetX = $state(0);
  let offsetY = $state(0);
  let dragging = $state(false);
  let startMouseX = 0;
  let startMouseY = 0;
  let startOffX = 0;
  let startOffY = 0;

  $effect(() => {
    inputVal = config.inputValue ?? '';
    offsetX = 0;
    offsetY = 0;
  });

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    requestAnimationFrame(() => {
      if (!dialogEl) return;
      const input = dialogEl.querySelector<HTMLInputElement>('input');
      if (input) {
        input.focus();
        input.select();
        return;
      }
      const defBtn = dialogEl.querySelector<HTMLButtonElement>('[data-default="true"]');
      (defBtn ?? dialogEl.querySelector<HTMLElement>('button'))?.focus();
    });
    return () => {
      prev?.focus();
    };
  });

  function onTitleMouseDown(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('button')) return;
    dragging = true;
    startMouseX = e.clientX;
    startMouseY = e.clientY;
    startOffX = offsetX;
    startOffY = offsetY;
    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
  }

  function onMouseMove(e: MouseEvent) {
    if (!dragging || !dialogEl) return;
    const rect = dialogEl.getBoundingClientRect();
    const dx = e.clientX - startMouseX;
    const dy = e.clientY - startMouseY;
    const maxX = Math.max(0, window.innerWidth / 2 + rect.width / 2 - 40);
    const maxY = Math.max(0, window.innerHeight / 2 + rect.height / 2 - 40);
    offsetX = Math.max(-maxX, Math.min(maxX, startOffX + dx));
    offsetY = Math.max(-maxY, Math.min(maxY, startOffY + dy));
  }

  function onMouseUp() {
    dragging = false;
    window.removeEventListener('mousemove', onMouseMove);
    window.removeEventListener('mouseup', onMouseUp);
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      config.onResult('cancel');
      return;
    }
    if (e.key === 'Enter' && config.inputLabel !== undefined) {
      e.preventDefault();
      const primary = config.buttons.find((b) => b.primary || b.defaultFocus) ?? config.buttons[0];
      if (primary) config.onResult(primary.id, inputVal);
      return;
    }
    if (e.key === 'Tab' && dialogEl) {
      const focusables = Array.from(
        dialogEl.querySelectorAll<HTMLElement>(
          'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex="0"]',
        ),
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="backdrop" role="presentation" onkeydown={onKeyDown}>
  <div
    bind:this={dialogEl}
    class="modal"
    role="dialog"
    aria-modal="true"
    aria-label={config.ariaLabel ?? config.title}
    style="transform: translate({offsetX}px, {offsetY}px)"
  >
    <div class="modal-head" onmousedown={onTitleMouseDown} role="presentation">
      <span class="modal-title">{config.title}</span>
      <button
        type="button"
        class="modal-close"
        aria-label="Close"
        onclick={() => config.onResult('cancel')}
      >
        <Icon name="dismiss" size={14} />
      </button>
    </div>
    <div class="modal-body">
      <p class="modal-text">{config.body}</p>
      {#if config.inputLabel !== undefined}
        <label class="modal-field">
          <span>{config.inputLabel}</span>
          <input type="text" bind:value={inputVal} />
        </label>
      {/if}
    </div>
    <div class="modal-foot">
      {#each config.buttons as btn}
        <button
          type="button"
          class="modal-btn"
          class:primary={btn.primary}
          class:danger={btn.danger}
          data-default={btn.defaultFocus ? 'true' : undefined}
          onclick={() => config.onResult(btn.id, inputVal)}
        >
          {btn.label}
        </button>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--backdrop-dialog);
  }
  .modal {
    min-width: 360px;
    max-width: 520px;
    background: var(--bg);
    color: var(--fg);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 10px 40px var(--shade-40);
    overflow: hidden;
  }
  .modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
    cursor: move;
    user-select: none;
  }
  .modal-title {
    font-weight: 600;
    font-size: 13px;
  }
  .modal-close {
    border: 0;
    background: transparent;
    padding: 3px;
    border-radius: 3px;
    cursor: pointer;
    display: inline-flex;
  }
  .modal-close:hover {
    background: var(--hover);
  }
  .modal-body {
    padding: 14px 16px;
  }
  .modal-text {
    margin: 0;
    white-space: pre-line;
  }
  .modal-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 10px;
  }
  .modal-field input {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }
  .modal-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 10px 16px 14px;
  }
  .modal-btn {
    padding: 5px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
    cursor: pointer;
    font-weight: 600;
  }
  .modal-btn:hover {
    background: var(--hover);
  }
  .modal-btn.primary {
    background: var(--acc2);
    color: var(--on-accent-strong);
    border-color: var(--acc2);
  }
  .modal-btn.danger {
    background: var(--danger-fill);
    color: var(--on-color);
    border-color: var(--danger-fill);
  }
</style>
