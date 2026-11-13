<script lang="ts">
  import { prefs } from '../prefs.svelte';

  let { size = 20, class: klass = '' }: { size?: number; class?: string } = $props();

  // If dark mode (or system dark), use white logo with transparent bg; else colored logo with transparent bg.
  const isDark = $derived.by(() => {
    if (prefs.theme === 'dark') return true;
    if (prefs.theme === 'light') return false;
    return typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches;
  });
</script>

<img
  class="logo {klass}"
  src={isDark ? '/logo-dark.png' : '/logo-light.png'}
  alt="Samata"
  draggable="false"
  width={size}
  height={size}
  style:object-fit="contain"
  style:user-select="none"
  style:-webkit-user-drag="none"
/>
