<script lang="ts">
  import { resolveIcon } from '../lib/icons.ts';

  interface Props {
    name: string;
    size?: number;
    label?: string;
    fallbackKind?: 'email' | 'messages' | 'list';
  }

  let { name, size = 16, label, fallbackKind }: Props = $props();
  let svg = $derived(resolveIcon(name, fallbackKind));
</script>

<span
  class="icon"
  style="width:{size}px;height:{size}px"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {@html svg}
</span>
