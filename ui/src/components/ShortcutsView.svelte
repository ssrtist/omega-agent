<script lang="ts">
  import { KEYBOARD_SHORTCUTS, matchAllWords } from '../lib/palette.ts';

  let filter = $state('');

  let groups = $derived.by(() => {
    const filtered = KEYBOARD_SHORTCUTS.filter((s) =>
      matchAllWords(filter, `${s.group} ${s.keys} ${s.action}`),
    );
    const map = new Map<string, typeof filtered>();
    for (const item of filtered) {
      const arr = map.get(item.group) ?? [];
      arr.push(item);
      map.set(item.group, arr);
    }
    return Array.from(map.entries());
  });
</script>

<div class="ks-wrap">
  <header class="ks-head">
    <div>
      <h2>Keyboard shortcuts</h2>
      <p class="dim">Press Ctrl+/ anytime to open this reference.</p>
    </div>
    <input
      type="text"
      class="ks-filter"
      bind:value={filter}
      placeholder="Filter shortcuts…"
      aria-label="Filter keyboard shortcuts"
    />
  </header>

  {#if groups.length === 0}
    <p class="dim">No shortcuts match "{filter.trim()}".</p>
  {:else}
    {#each groups as [grp, rows]}
      <section class="ks-sec">
        <h3>{grp}</h3>
        <table class="ks-tbl">
          <tbody>
            {#each rows as r}
              <tr>
                <td class="ks-key"><kbd>{r.keys}</kbd></td>
                <td>{r.action}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    {/each}
  {/if}
</div>

<style>
  .ks-wrap {
    flex: 1;
    overflow: auto;
    padding: 16px 20px;
    max-width: 820px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .ks-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
  }
  .ks-head h2 {
    margin: 0;
    font-size: 16px;
  }
  .ks-head p {
    margin: 3px 0 0;
    font-size: 12px;
  }
  .ks-filter {
    padding: 5px 10px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--fg);
    font-size: 12px;
    min-width: 200px;
  }
  .ks-sec h3 {
    margin: 0 0 6px;
    font-size: 12.5px;
    color: var(--dim);
  }
  .ks-tbl {
    width: 100%;
    border-collapse: collapse;
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 12.5px;
  }
  .ks-tbl td {
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
  }
  .ks-key {
    width: 220px;
  }
  .ks-key kbd {
    padding: 2px 6px;
    border: 1px solid var(--line);
    background: var(--bg2);
    border-radius: 3px;
    font-size: 11.5px;
  }
</style>
