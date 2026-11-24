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

  const c = $derived(color ? colorVar(color) : 'currentColor');
  const normalizedId = $derived(id.toLowerCase().replace(/[- ]/g, '_'));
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
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" stroke-dasharray="2.5 2" />
    </svg>
  {:else if normalizedId === 'in_progress' || normalizedId === 'doing'}
    <!-- In Progress: half-filled pie circle -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" />
      <path d="M8 2 A6 6 0 0 1 8 14 Z" fill="var(--sg-color)" />
    </svg>
  {:else if normalizedId === 'waiting'}
    <!-- Waiting: circle with clock hands -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" />
      <path d="M8 4.5V8L10.5 9.5" stroke="var(--sg-color)" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if normalizedId === 'done' || group === 'done'}
    <!-- Done: solid circle with checkmark -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6.2" fill="var(--sg-color)" />
      <path d="M5.2 8.2L7.2 10.2L11 6.2" stroke="var(--bg-card, #ffffff)" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if normalizedId === 'canceled'}
    <!-- Canceled: circle with diagonal line -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" />
      <path d="M5.5 5.5L10.5 10.5M10.5 5.5L5.5 10.5" stroke="var(--sg-color)" stroke-width="1.6" stroke-linecap="round" />
    </svg>
  {:else if group === 'doing'}
    <!-- Generic doing: quarter or half pie -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" />
      <path d="M8 2 A6 6 0 0 1 8 14 Z" fill="var(--sg-color)" />
    </svg>
  {:else}
    <!-- Todo / default: clean hollow circle -->
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none">
      <circle cx="8" cy="8" r="6" stroke="var(--sg-color)" stroke-width="1.8" />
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
