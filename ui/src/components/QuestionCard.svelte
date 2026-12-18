<script lang="ts">
  import { renderMarkdown } from '../lib/md.ts';
  import {
    extractQuestionProgress,
    formatChoicePrefix,
    formatInlineMarkers,
    isDestructiveChoice,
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

  let splitQ = $derived.by(() => {
    const lines = ask.question.split(/\r?\n/);
    const rawTitle = lines[0]?.trim() || 'Question';
    const parsed = extractQuestionProgress(rawTitle);
    const rest = lines.slice(1).join('\n').trim();
    return {
      progress: ask.progress || parsed.progress,
      title: parsed.text || 'Question',
      rest: rest ? formatInlineMarkers(rest) : '',
    };
  });

  let displayChoices = $derived.by(() =>
    ask.choices.map((choice, idx) => {
      const stripped = stripRecommendedTag(choice);
      const isRec = ask.recommend === idx + 1 || (!ask.recommend && stripped.isRecommended);
      return {
        raw: choice,
        label: isRec ? stripped.label : choice,
        isRec,
        destructive: isDestructiveChoice(choice),
        pref: formatChoicePrefix(idx, choiceStyle),
      };
    }),
  );

  let useRowLayout = $derived(
    displayChoices.length > 4 || displayChoices.some((c) => c.label.length > 30),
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

  <div class="ac-title md">{@html renderMarkdown(splitQ.title)}</div>

  {#if splitQ.rest}
    <div class="ac-body md">{@html renderMarkdown(splitQ.rest)}</div>
  {/if}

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
          <span class="ac-choice-text">{c.label}</span>
          {#if c.isRec}
            <span class="ac-rec-badge">★ Recommended</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .ask-card {
    margin: 6px 12px 4px;
    padding: 10px 12px;
    border: 1px solid var(--warn);
    border-left: 3px solid var(--warn);
    border-radius: 6px;
    background: color-mix(in srgb, var(--warn) 10%, var(--bg));
    display: flex;
    flex-direction: column;
    gap: 6px;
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
    padding: 1px 6px;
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
    font-size: 13px;
    font-weight: 600;
    color: var(--fg);
  }
  .ac-title :global(p) {
    margin: 0;
  }
  .ac-body {
    font-size: 12.5px;
    color: var(--fg);
    max-height: 150px;
    overflow: auto;
    padding-right: 4px;
  }
  .ac-body :global(p) {
    margin: 3px 0;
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
    gap: 5px;
  }
  .ac-pill {
    padding: 5px 10px;
    border-radius: 16px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
  }
  .ac-pill.row {
    width: 100%;
    border-radius: 6px;
    padding: 7px 10px;
    text-align: left;
    justify-content: flex-start;
    align-items: baseline;
    gap: 8px;
  }
  .ac-choice-text {
    flex: 1;
    min-width: 0;
    line-height: 1.35;
  }
  .ac-pill:hover {
    background: var(--hover);
    border-color: var(--acc);
  }
  .ac-pill.rec {
    border-color: var(--acc);
    box-shadow: 0 0 0 1px var(--acc);
  }
  .ac-pill.destructive {
    border-color: var(--err);
    color: var(--danger-text);
  }
  .ac-num {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--dim);
    flex-shrink: 0;
  }
  .ac-rec-badge {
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
