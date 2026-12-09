<script lang="ts">
  import { GLOSSARY_TERMS } from '../lib/guidance.ts';

  interface Props {
    term: string;
    label?: string;
  }

  let { term, label }: Props = $props();
  let def = $derived(GLOSSARY_TERMS[term.toLowerCase()] ?? '');
</script>

{#if def}
  <span class="term-tip" title={def} aria-label={`${label ?? term}: ${def}`}>
    {label ?? term}
  </span>
{:else}
  <span>{label ?? term}</span>
{/if}

<style>
  .term-tip {
    border-bottom: 1px dotted var(--dim);
    cursor: help;
  }
</style>
