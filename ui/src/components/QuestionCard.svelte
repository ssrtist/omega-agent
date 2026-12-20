<script lang="ts">
  import { renderMarkdown } from '../lib/md.ts';
  import {
    formatChoicePrefix,
    isDestructiveChoice,
    splitChoiceLabelAndDetail,
    splitQuestionAndDescription,
    stripRecommendedTag,
    type ChoiceStyle,
    type OpenAsk,
  } from '../lib/permissions.ts';
  import Icon from './Icon.svelte';

  interface Props {
    ask: OpenAsk;
    choiceStyle?: ChoiceStyle;
    onAnswer: (answer: string) => void;
    onSkip: () => void;
  }

  let { ask, choiceStyle = '1.', onAnswer, onSkip }: Props = $props();

  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => {
      now = Date.now();
    }, 1000);
    return () => clearInterval(t);
  });

  let splitQ = $derived(
    splitQuestionAndDescription(ask.question, ask.description, ask.progress),
  );

  let displayChoices = $derived.by(() =>
    ask.choices.map((choice, idx) => {
      const stripped = stripRecommendedTag(choice);
      const isRec = ask.recommend === idx + 1 || (!ask.recommend && stripped.isRecommended);
      const cleanLabel = isRec ? stripped.label : choice;
      const parts = splitChoiceLabelAndDetail(cleanLabel);
      return {
        raw: choice,
        label: cleanLabel,
        title: parts.title,
        detail: parts.detail,
        isRec,
        destructive: isDestructiveChoice(choice),
        pref: formatChoicePrefix(idx, choiceStyle),
      };
    }),
  );

  // Stacked readable rows whenever there are >2 choices, any choice has a detail line, or any title is long
  let useRowLayout = $derived(
    displayChoices.length > 2 ||
      displayChoices.some((c) => Boolean(c.detail) || c.title.length > 28),
  );

  let waitingLabel = $derived.by(() => {
    if (ask.fallback || !ask.timeout) return '';
    const elapsedS = Math.max(0, Math.floor((now - ask.created) / 1000));
    const remS = Math.max(0, ask.timeout - elapsedS);
    const mins = Math.floor(remS / 60);
    const secs = remS % 60;
    return `${mins}:${String(secs).padStart(2, '0')} left`;
  });

  let headText = $derived(
    ask.from ? `${ask.from} asks` : 'Antigravity asks',
  );
</script>

<section class="ask-card" aria-label="Agent question">
  <div class="ac-head">
    <div class="ac-who">
      <Icon name="question_circle" size={15} />
      <strong>{headText}</strong>
      {#if splitQ.progress}
        <span class="ac-progress mono">{splitQ.progress}</span>
      {/if}
      {#if waitingLabel}
        <span class="ac-timer">· {waitingLabel}</span>
      {/if}
    </div>
    <button
      type="button"
      class="ac-skip"
      title="Skip question (Alt+S)"
      onclick={onSkip}
    >
      Skip <kbd>Alt+S</kbd>
    </button>
  </div>

  <!-- 1. Question -->
  <div class="ac-title md">{@html renderMarkdown(splitQ.title)}</div>

  <!-- 2. Plain Description -->
  {#if splitQ.description}
    <div class="ac-desc md">{@html renderMarkdown(splitQ.description)}</div>
  {/if}

  <!-- 3. Choices (with recommendation clearly marked) -->
  {#if displayChoices.length > 0}
    <div class="ac-choices" class:rows={useRowLayout}>
      {#each displayChoices as c}
        <button
          type="button"
          class="ac-pill"
          class:row={useRowLayout}
          class:rec={c.isRec}
          class:destructive={c.destructive}
          title={c.isRec && !c.destructive ? 'Recommended (Alt+R)' : c.label}
          onclick={() => onAnswer(c.label)}
        >
          {#if c.pref}<span class="ac-num">{c.pref}</span>{/if}
          <span class="ac-choice-body">
            <span class="ac-choice-top">
              <span class="ac-choice-title">{c.title}</span>
              {#if c.isRec}
                <span class="ac-rec-badge">★ Recommended</span>
              {/if}
            </span>
            {#if c.detail}
              <span class="ac-choice-detail">{c.detail}</span>
            {/if}
          </span>
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .ask-card {
    margin: 8px 12px 6px;
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--warn) 65%, var(--line));
    border-left: 3px solid var(--warn);
    border-radius: 8px;
    background: color-mix(in srgb, var(--warn) 7%, var(--bg));
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ac-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ac-who {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--warn);
  }
  .ac-timer {
    color: var(--dim);
    font-weight: 400;
  }
  .ac-progress {
    padding: 1px 7px;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--line));
    background: var(--bg);
    color: var(--fg);
    font-size: 11px;
    font-weight: 600;
  }
  .ac-skip {
    padding: 2px 8px;
    border-radius: 4px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 11.5px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }
  .ac-skip:hover {
    background: var(--hover);
  }
  .ac-title {
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.38;
    color: var(--fg);
  }
  .ac-title :global(p) {
    margin: 0;
  }
  .ac-desc {
    font-size: 12.5px;
    font-weight: 400;
    line-height: 1.5;
    color: var(--dim);
    max-height: 140px;
    overflow: auto;
    padding-right: 4px;
  }
  .ac-desc :global(p) {
    margin: 2px 0;
  }
  .ac-choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding-top: 2px;
  }
  .ac-choices.rows {
    flex-direction: column;
    flex-wrap: nowrap;
    gap: 6px;
  }
  .ac-pill {
    padding: 6px 12px;
    border-radius: 16px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12.5px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .ac-pill.row {
    width: 100%;
    border-radius: 6px;
    padding: 8px 11px;
    text-align: left;
    justify-content: flex-start;
    align-items: flex-start;
    gap: 9px;
  }
  .ac-choice-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ac-choice-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .ac-choice-title {
    font-weight: 600;
    line-height: 1.35;
    color: var(--fg);
  }
  .ac-choice-detail {
    font-size: 12px;
    font-weight: 400;
    line-height: 1.42;
    color: var(--dim);
  }
  .ac-pill:hover {
    background: var(--hover);
    border-color: var(--acc);
  }
  .ac-pill.rec {
    border-color: var(--acc);
    border-left: 3px solid var(--acc);
    background: color-mix(in srgb, var(--acc) 7%, var(--bg));
  }
  .ac-pill.rec:hover {
    background: color-mix(in srgb, var(--acc) 12%, var(--bg));
  }
  .ac-pill.destructive {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .ac-num {
    font-family: var(--mono);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--dim);
    flex-shrink: 0;
    line-height: 1.5;
  }
  .ac-rec-badge {
    padding: 1px 7px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--acc) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--acc) 45%, transparent);
    font-size: 11px;
    font-weight: 600;
    color: var(--acc);
    flex-shrink: 0;
    white-space: nowrap;
  }
  kbd {
    font-family: var(--mono);
    font-size: 11px;
    opacity: 0.8;
  }
</style>
