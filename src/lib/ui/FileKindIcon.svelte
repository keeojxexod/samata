<script lang="ts">
  /** Two-tone icon for each file kind from a unified 24x24 rounded-stroke set. */
  import { KINDS, type FileKind } from '../library.svelte';

  let { kind, size = 15 }: { kind: FileKind; size?: number } = $props();

  const color = $derived(KINDS[kind]?.color ?? 'var(--c-gray)');
</script>

<svg
  class="file-kind-icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke={color}
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if kind === 'image'}
    <rect x="3" y="4" width="18" height="16" rx="3" fill="none" />
    <circle cx="8.5" cy="9.5" r="1.5" fill={color} stroke="none" />
    <path d="M21 16l-5-5-4.5 4.5-2.5-2.5L3 19" />
  {:else if kind === 'pdf'}
    <rect x="4" y="3" width="16" height="18" rx="2.5" fill="none" />
    <path d="M8.5 9.5h7M8.5 13h7M8.5 16.5h4.5" />
  {:else if kind === 'doc'}
    <rect x="4" y="3" width="16" height="18" rx="2.5" fill="none" />
    <path d="M8.5 9.5h7M8.5 13h7M8.5 16.5h5" />
  {:else if kind === 'sheet'}
    <rect x="3" y="4" width="18" height="16" rx="2.5" fill="none" />
    <path d="M3 9.5h18M9.5 9.5V20M15 9.5V20M3 14.5h18" />
  {:else if kind === 'slides'}
    <rect x="3" y="4" width="18" height="13" rx="2.5" fill="none" />
    <path d="M12 17v4M8 21h8" />
    <path d="M8 10.5l3-2.5 2.5 2 3-2.5" />
  {:else if kind === 'audio'}
    <rect x="3" y="4" width="18" height="16" rx="3" fill="none" />
    <path d="M10 15.5V8.5l6-1.5v7" />
    <circle cx="8.5" cy="15.5" r="1.5" />
    <circle cx="14.5" cy="14" r="1.5" />
  {:else if kind === 'video'}
    <rect x="3" y="5" width="18" height="14" rx="3" fill="none" />
    <polygon points="10,9 16,12 10,15" fill={color} />
  {:else if kind === 'archive'}
    <rect x="4" y="4" width="16" height="16" rx="2.5" fill="none" />
    <path d="M12 4v10M10 7h4M10 10h4M10 14h4v3h-4z" />
  {:else if kind === 'code'}
    <rect x="3" y="4" width="18" height="16" rx="3" fill="none" />
    <path d="M9.5 9.5L6.5 12l3 2.5M14.5 9.5l3 2.5-3 2.5M12.5 8.5l-1 7" />
  {:else if kind === 'app'}
    <rect x="3" y="4" width="18" height="16" rx="3" fill="none" />
    <path d="M7.5 10l2.5 2-2.5 2M12 14h4.5" />
  {:else if kind === 'text'}
    <rect x="4" y="3" width="16" height="18" rx="2.5" fill="none" />
    <path d="M8.5 9.5h7M8.5 13h7M8.5 16.5h7" />
  {:else}
    <rect x="4" y="3" width="16" height="18" rx="2.5" fill="none" />
    <circle cx="12" cy="12" r="2" fill={color} stroke="none" />
  {/if}
</svg>

<style>
  .file-kind-icon {
    flex: none;
    display: inline-block;
  }
</style>
