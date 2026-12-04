<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { clock } from '../clock.svelte';
  import { formatReminderAt, nextReminderOccurrence, repeatSentence } from '../dates';
  import type { Repeat } from '../types';

  let {
    at,
    repeat = 'none',
    until = null,
    onEdit,
  }: {
    at: string;
    repeat?: Repeat;
    until?: string | null;
    onEdit?: (anchor: HTMLElement) => void;
  } = $props();

  const nextAt = $derived(nextReminderOccurrence(at, repeat, until, clock.today, clock.time));
  const isPast = $derived.by(() => {
    if (repeat !== 'none') return nextAt === null;
    const date = at.slice(0, 10);
    const time = at.slice(11, 16);
    if (!date) return false;
    if (date < clock.today) return true;
    if (date === clock.today && time) return time < clock.time;
    return false;
  });
  const effectiveAt = $derived(repeat === 'none' ? at : (nextAt ?? at));
  const label = $derived(formatReminderAt(effectiveAt, clock.today));
  const repeatTip = $derived(repeat !== 'none' ? repeatSentence(repeat, until) : '');

  function handleClick(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    onEdit?.(e.currentTarget as HTMLElement);
  }
</script>

<button
  type="button"
  class="reminder-chip"
  class:past={isPast}
  data-reminder-at={at}
  data-reminder-repeat={repeat !== 'none' ? repeat : undefined}
  data-reminder-until={repeat !== 'none' && until ? until : undefined}
  title={repeatTip || undefined}
  onclick={handleClick}
  onmousedown={(e) => e.stopPropagation()}
>
  <span class="bell"><Icon name="bell" size={14} stroke={2} /></span><span class="text">{label}</span>{#if repeat !== 'none'}<span class="rep" aria-hidden="true"><Icon name="repeat" size={13} stroke={2} /></span>{/if}
</button>

<style>
  .reminder-chip {
    display: inline-block;
    height: auto;
    min-height: 0;
    border: none;
    padding: 0.05em calc(0.34em - 2px);
    margin: 0 1px;
    border-radius: 6px;
    font-family: inherit;
    font-size: inherit;
    font-weight: inherit;
    letter-spacing: inherit;
    line-height: 1.25;
    vertical-align: baseline;
    white-space: nowrap;
    cursor: pointer;
    box-sizing: border-box;
    color: var(--accent);
    background: transparent;
    box-shadow: none;
    transition:
      background-color var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .reminder-chip:hover {
    background: color-mix(in srgb, var(--accent) 9%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .reminder-chip.past {
    color: var(--text-3);
    background: transparent;
    box-shadow: none;
  }
  .reminder-chip.past:hover {
    color: var(--text-2);
    background: var(--fill);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text) 10%, transparent);
  }
  .bell,
  .rep {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 0.92em;
    height: 0.92em;
    vertical-align: -0.12em;
    line-height: 1;
  }
  .bell {
    margin-right: 0.22em;
  }
  .rep {
    margin-left: 0.22em;
    opacity: 0.78;
  }
  .bell :global(svg),
  .rep :global(svg) {
    width: 0.92em;
    height: 0.92em;
  }
  .text {
    line-height: inherit;
    font-variant-numeric: tabular-nums;
  }
</style>
