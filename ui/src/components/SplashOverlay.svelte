<script lang="ts">
  import BrandMark from './BrandMark.svelte';

  interface Props {
    version: string;
    engineName: string;
  }

  let { version, engineName }: Props = $props();
</script>

<div class="splash" role="status" aria-label="Starting Omega Agent">
  <div class="splash-card">
    <BrandMark size={48} />
    <div class="splash-title">Omega Agent</div>
    <div class="splash-sub">Unified AI Session Manager · v{version} · {engineName}</div>
  </div>
</div>

<style>
  .splash {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
  }
  .splash-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 24px 36px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 8px 24px var(--shade-18);
  }
  .splash-title {
    font-size: 16px;
    font-weight: 600;
    color: var(--fg);
  }
  .splash-sub {
    font-size: 12px;
    color: var(--dim);
  }
</style>
