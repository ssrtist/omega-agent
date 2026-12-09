<script lang="ts">
  interface Props {
    size?: number;
  }
  let { size = 18 }: Props = $props();
</script>

<span
  class="brand-mark"
  style="width:{size}px;height:{size}px;font-size:{Math.max(9, Math.round(size * 0.5))}px"
  aria-hidden="true"
>
  SH
</span>

<style>
  .brand-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 3px;
    background: var(--acc);
    color: var(--on-accent);
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    user-select: none;
    flex-shrink: 0;
  }
</style>
