<script lang="ts">
  import { colorVar } from '../colors';

  let {
    id = '',
    group = 'todo',
    color,
    size = 14,
    class: className = '',
  }: {
    id?: string;
    group?: 'todo' | 'doing' | 'done' | string;
    color?: string;
    size?: number;
    class?: string;
  } = $props();

  const normalizedId = $derived(id.toLowerCase().replace(/[- ]/g, '_'));
  const c = $derived.by(() => {
    if (normalizedId === 'todo' || normalizedId === 'backlog') return 'var(--text-3)';
    if (normalizedId === 'canceled') return 'color-mix(in srgb, var(--text-3) 80%, transparent)';
    if (normalizedId === 'done') return 'var(--accent)';
    if (normalizedId === 'in_progress' || normalizedId === 'doing') return 'var(--accent)';
    if (normalizedId === 'waiting') return 'color-mix(in srgb, var(--accent) 55%, var(--text-3))';
    if (color) return `color-mix(in srgb, ${colorVar(color)} 62%, var(--text-2))`;
    if (group === 'done' || group === 'doing') return 'var(--accent)';
    return 'var(--text-3)';
  });
</script>

<span
  class="status-glyph {className}"
  style:--sg-color={c}
  style:width="{size}px"
  style:height="{size}px"
  aria-hidden="true"
>
  {#if normalizedId === 'backlog'}
    <!-- Backlog: dashed outline circle -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" stroke-dasharray="2.4 2.1" />
    </svg>
  {:else if normalizedId === 'in_progress' || normalizedId === 'doing'}
    <!-- In Progress: half-filled pie circle -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" />
      <path d="M8 1.75 A6.25 6.25 0 0 1 8 14.25 Z" fill="var(--sg-color)" />
    </svg>
  {:else if normalizedId === 'waiting'}
    <!-- Waiting: circle with clock hands -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" />
      <path d="M8 4.6V8L10.4 9.5" stroke="var(--sg-color)" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if normalizedId === 'canceled'}
    <!-- Canceled: circle with cross -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" />
      <path d="M5.6 5.6L10.4 10.4M10.4 5.6L5.6 10.4" stroke="var(--sg-color)" stroke-width="1.5" stroke-linecap="round" />
    </svg>
  {:else if normalizedId === 'done' || group === 'done'}
    <!-- Done: solid circle with checkmark (exact same 14px outer diameter in 16px box) -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="7" fill="var(--sg-color)" />
      <path d="M5.1 8.2L7.1 10.2L11.1 6.1" stroke="var(--on-accent)" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if group === 'doing'}
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" />
      <path d="M8 1.75 A6.25 6.25 0 0 1 8 14.25 Z" fill="var(--sg-color)" />
    </svg>
  {:else}
    <!-- Todo / default: clean hollow circle -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.25" stroke="var(--sg-color)" stroke-width="1.5" />
    </svg>
  {/if}
</span>

<style>
  .status-glyph {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    line-height: 1;
    vertical-align: middle;
  }
  .status-glyph svg {
    display: block;
    flex: none;
  }
</style>
