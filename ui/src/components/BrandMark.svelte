<script lang="ts">
  interface Props {
    size?: number;
  }
  let { size = 18 }: Props = $props();
</script>

<span
  class="brand-mark"
  style="width:{size}px;height:{size}px;font-size:{Math.max(11, Math.round(size * 0.62))}px"
  aria-hidden="true"
>
  Ω
</span>

<style>
  .brand-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    background: var(--brand-bg);
    color: var(--brand-fg);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    user-select: none;
    flex-shrink: 0;
  }
</style>
