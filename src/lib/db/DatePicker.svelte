<script lang="ts">
  /**
   * Picks a date: type it ("Friday", "Oct 20", "tomorrow 3pm") or click a
   * day. An end date makes a range; a time is optional.
   */
  import { onMount, tick, untrack } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Switch from '../ui/Switch.svelte';
  import { clock } from '../clock.svelte';
  import { prefs } from '../prefs.svelte';
  import { ui } from '../ui.svelte';
  import { formatDateValue, hasTime, isoDate, parseDate, toDate } from './schema';
  import { t } from '../i18n';
  import { fmt } from '../i18n/format';
  import { REPEAT_LABELS } from '../dates';
  import Rich from '../i18n/Rich.svelte';
  import type { DateValue, Repeat } from '../types';

  let {
    value,
    onchange,
    typed,
    simple = false,
    withTime = false,
    repeat = 'none',
    until = null,
    onsubmit,
    onremove,
  }: {
    value: DateValue | null;
    onchange: (v: DateValue | null) => void;
    /** A key typed to open the picker: typing carries on from it. */
    typed?: string;
    /** Hide end-date and time-of-day switches (e.g. when picking a single calendar date). */
    simple?: boolean;
    /** Always show a time input + Add/Save confirmation button (e.g. for inline reminders). */
    withTime?: boolean;
    /** Initial repeat rule when `withTime` is enabled for inline reminders. */
    repeat?: Repeat;
    /** Initial repeat end date (`YYYY-MM-DD`) when `withTime` is enabled. */
    until?: string | null;
    /** Combined reminder submit callback when picking date + time + repeat. */
    onsubmit?: (res: { at: string; repeat: Repeat; until: string | null }) => void;
    /** Optional Remove action shown beside Save when editing an existing item. */
    onremove?: () => void;
  } = $props();

  const defaultTime = () => {
    const h = Number(clock.time.slice(0, 2));
    return h < 23 ? `${String(h + 1).padStart(2, '0')}:00` : '23:30';
  };

  let text = $state(untrack(() => typed ?? (value ? formatDateValue(value) : '')));
  let root: HTMLDivElement;
  let input: HTMLInputElement;
  /** Which end a click on the grid sets. */
  let picking = $state<'start' | 'end'>('start');
  const startDay = $derived(value?.start.slice(0, 10) ?? null);
  const endDay = $derived(value?.end?.slice(0, 10) ?? null);
  const timed = $derived(!!value && hasTime(value.start));
  let focusedDay = $state(untrack(() => value?.start.slice(0, 10) || clock.today));
  let pickedTime = $state(untrack(() => (value?.start && hasTime(value.start) ? value.start.slice(11, 16) : defaultTime())));
  let pickedRepeat = $state<Repeat>(untrack(() => repeat ?? 'none'));
  let month = $state(untrack(() => (value?.start ?? clock.today).slice(0, 7)));

  onMount(() => {
    let alive = true;
    const isSimple = untrack(() => simple);
    void tick().then(() => {
      if (!alive) return;
      if (isSimple) {
        root?.focus();
      } else {
        input?.focus();
        if (untrack(() => typed) === undefined) input?.select();
      }
    });
    if (!isSimple) {
      return () => {
        alive = false;
      };
    }
    const onWinKey = (e: KeyboardEvent) => {
      if (ui.menu) return;
      onRootKeydown(e);
    };
    window.addEventListener('keydown', onWinKey, true);
    return () => {
      alive = false;
      window.removeEventListener('keydown', onWinKey, true);
    };
  });

  function stepFocusedDay(delta: number) {
    const d = toDate(focusedDay || clock.today);
    d.setDate(d.getDate() + delta);
    const next = isoDate(d);
    focusedDay = next;
    if (next.slice(0, 7) !== month) month = next.slice(0, 7);
  }

  function onRootKeydown(e: KeyboardEvent) {
    if (!simple) return;
    if (document.activeElement === input || e.target === input) return;
    const moves: Record<string, number> = {
      ArrowLeft: -1,
      ArrowRight: 1,
      ArrowUp: -7,
      ArrowDown: 7,
    };
    const delta = moves[e.key];
    if (delta !== undefined) {
      e.preventDefault();
      e.stopPropagation();
      stepFocusedDay(delta);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      if (withTime) submitDateTime();
      else pickDay(focusedDay);
    }
  }

  function submitDateTime() {
    const at = `${focusedDay}T${pickedTime || '09:00'}`;
    if (onsubmit) {
      onsubmit({
        at,
        repeat: pickedRepeat,
        until: null,
      });
    } else {
      onchange({ start: at });
    }
  }

  // Keep the text box in step with clicks and switches (not before the
  // first change, so a typed start isn't wiped).
  let seen = untrack(() => value);
  $effect(() => {
    if (value === seen) return;
    seen = value;
    text = value ? formatDateValue(value) : '';
  });

  function commitText(submit = true) {
    // Unchanged (focus just moved to the grid): nothing to read.
    if (value && text === formatDateValue(value)) return;
    if (!text.trim()) {
      if (!withTime) onchange(null);
      return;
    }
    const v = parseDate(text);
    if (v) {
      if (withTime) {
        focusedDay = v.start.slice(0, 10);
        month = focusedDay.slice(0, 7);
        if (hasTime(v.start)) pickedTime = v.start.slice(11, 16);
        if (submit) submitDateTime();
        return;
      }
      onchange(v);
      month = v.start.slice(0, 7);
    }
  }

  const timeOf = (s: string | undefined) => (s && hasTime(s) ? s.slice(11) : '09:00');

  function pickDay(day: string) {
    if (withTime) {
      focusedDay = day;
      month = day.slice(0, 7);
      text = formatDateValue({ start: `${day}T${pickedTime || '09:00'}` });
      return;
    }
    if (!value || picking === 'start') {
      const start = timed ? `${day}T${timeOf(value?.start)}` : day;
      const end = value?.end && value.end.slice(0, 10) >= day ? value.end : undefined;
      onchange(end ? { start, end } : { start });
      if (value?.end !== undefined) picking = 'end';
    } else {
      const end = timed ? `${day}T${timeOf(value.end ?? value.start)}` : day;
      onchange(day < startDay! ? { start: end, end: value.start } : { start: value.start, end });
      picking = 'start';
    }
  }

  function toggleEnd() {
    if (!value) return;
    if (value.end !== undefined) onchange({ start: value.start });
    else {
      onchange({ start: value.start, end: value.start });
      picking = 'end';
    }
  }

  function toggleTime() {
    if (!value) return;
    if (timed) onchange({ start: value.start.slice(0, 10), ...(value.end ? { end: value.end.slice(0, 10) } : {}) });
    else onchange({ start: `${value.start}T09:00`, ...(value.end ? { end: `${value.end.slice(0, 10)}T10:00` } : {}) });
  }

  function setTime(which: 'start' | 'end', time: string) {
    if (!value || !time) return;
    const base = which === 'start' ? value.start : (value.end ?? value.start);
    const next = `${base.slice(0, 10)}T${time}`;
    onchange(which === 'start' ? { ...value, start: next } : { ...value, end: next });
  }

  function shift(n: number) {
    const d = toDate(`${month}-01`);
    d.setMonth(d.getMonth() + n);
    month = isoDate(d).slice(0, 7);
  }

  const monthLabel = $derived(fmt.date(toDate(`${month}-01`), { month: 'long', year: 'numeric' }));
  const weekdays = $derived.by(() => {
    const names = fmt.weekdayNames('narrow');
    return Array.from({ length: 7 }, (_, i) => names[(prefs.weekStart + i) % 7]);
  });
  const days = $derived.by(() => {
    const first = toDate(`${month}-01`);
    const back = (first.getDay() - prefs.weekStart + 7) % 7;
    const start = new Date(first);
    start.setDate(1 - back);
    return Array.from({ length: 42 }, (_, i) => {
      const d = new Date(start);
      d.setDate(start.getDate() + i);
      return isoDate(d);
    });
  });
  const inRange = (day: string) => !!startDay && !!endDay && day > startDay && day < endDay;

  function quick(offset: number) {
    const d = toDate(clock.today);
    d.setDate(d.getDate() + offset);
    pickDay(isoDate(d));
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="dp" bind:this={root} tabindex={simple ? -1 : undefined}>
  <input
    class="pop-input"
    bind:this={input}
    bind:value={text}
    placeholder={t('dbEdit.date.placeholder')}
    onkeydown={(e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        commitText(true);
      }
    }}
    onblur={() => commitText(false)}
    aria-label={t('dbEdit.date.field')}
  />
  <div class="quick">
    <button class="chip" onclick={() => quick(0)}>{t('common.today')}</button>
    <button class="chip" onclick={() => quick(1)}>{t('common.tomorrow')}</button>
    <button class="chip" onclick={() => quick(7)}>{t('dbEdit.date.inAWeek')}</button>
  </div>
  <div class="cal-head">
    <span class="month">{monthLabel}</span>
    <button class="icon-btn small" onclick={() => shift(-1)} aria-label={t('dbEdit.date.previousMonth')}><Icon name="chevron-left" size={14} /></button>
    <button class="icon-btn small" onclick={() => (month = clock.today.slice(0, 7))} aria-label={t('dbEdit.date.thisMonth')}><Icon name="today" size={14} /></button>
    <button class="icon-btn small" onclick={() => shift(1)} aria-label={t('dbEdit.date.nextMonth')}><Icon name="chevron-right" size={14} /></button>
  </div>
  <div class="grid" role="grid">
    {#each weekdays as w, i (i)}<span class="wd">{w}</span>{/each}
    {#each days as day (day)}
      <button
        class="day round"
        class:other={day.slice(0, 7) !== month}
        class:today={day === clock.today}
        class:sel={simple ? day === focusedDay : day === startDay || day === endDay}
        class:range={inRange(day)}
        onclick={() => {
          focusedDay = day;
          pickDay(day);
        }}
        aria-label={day}
      >
        {fmt.number(Number(day.slice(8)))}
      </button>
    {/each}
  </div>
  {#if !simple}
  <div class="pop-sep"></div>
  <div class="pop-row">
    <span class="label">{t('dbEdit.date.endDate')}</span>
    <Switch on={value?.end !== undefined} label={t('dbEdit.date.endDate')} onchange={toggleEnd} />
  </div>
  <div class="pop-row">
    <span class="label">{t('dbEdit.date.time')}</span>
    <Switch on={timed} label={t('dbEdit.date.includeTime')} onchange={toggleTime} />
  </div>
  {/if}
  {#if !withTime && timed && value}
    {@const startTime = value.start.slice(11, 16)}
    {@const endTime = (value.end ?? '').slice(11, 16)}
    <div class="pop-row times">
      {#if value.end !== undefined}
        <Rich key="dbEdit.date.timeRange">
          {#snippet start()}{@render startInput(startTime)}{/snippet}
          {#snippet to(text: string)}<span class="to">{text}</span>{/snippet}
          {#snippet end()}<input type="time" class="pop-input" value={endTime} onchange={(e) => setTime('end', (e.currentTarget as HTMLInputElement).value)} aria-label={t('dbEdit.date.endTime')} />{/snippet}
        </Rich>
      {:else}
        {@render startInput(startTime)}
      {/if}
    </div>
  {/if}
  {#if value?.end !== undefined}
    <p class="hint">{picking === 'start' ? t('dbEdit.date.clickToSetStart') : t('dbEdit.date.clickToSetEnd')}</p>
  {/if}
  {#if withTime}
  <div class="pop-sep"></div>
  <div class="pop-row time-pick-row">
    <span class="label">{t('dbEdit.date.time')}</span>
    <input
      type="time"
      class="pop-input"
      bind:value={pickedTime}
      onkeydown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          e.stopPropagation();
          submitDateTime();
        }
      }}
      aria-label={t('dbEdit.date.startTime')}
    />
  </div>
  {#if onsubmit}
    <div class="pop-row time-pick-row">
      <span class="label">{t('sheets.event.repeat')}</span>
      <select class="pop-input" bind:value={pickedRepeat} aria-label={t('sheets.event.repeat')}>
        {#each ['none', 'daily', 'weekly', 'monthly'] as opt (opt)}
          <option value={opt}>{REPEAT_LABELS[opt]}</option>
        {/each}
      </select>
    </div>
  {/if}
  <div class="dp-actions">
    {#if onremove}
      <button
        type="button"
        class="icon-btn small dp-remove"
        onclick={onremove}
        aria-label={t('common.actions.remove')}
        title={t('common.actions.remove')}
      >
        <Icon name="trash" size={14} />
      </button>
    {/if}
    <button type="button" class="btn small primary" onclick={submitDateTime}>
      {onremove ? t('common.actions.save') : t('common.actions.add')}
    </button>
  </div>
  {/if}
  {#if !simple}
  <div class="pop-sep"></div>
  <button class="pop-item" onclick={() => onchange(null)} disabled={!value}><Icon name="x" size={14} /><span class="grow">{t('common.actions.clear')}</span></button>
  {/if}
</div>

{#snippet startInput(time: string)}
  <input type="time" class="pop-input" value={time} onchange={(e) => setTime('start', (e.currentTarget as HTMLInputElement).value)} aria-label={t('dbEdit.date.startTime')} />
{/snippet}

<style>
  .dp {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .quick {
    display: flex;
    gap: 4px;
    padding: 6px 2px 2px;
  }
  .quick .chip {
    height: 24px;
    padding: 0 10px;
    font-size: var(--fs-footnote);
  }
  .cal-head {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 2px 2px 8px;
  }
  .month {
    flex: 1;
    font-size: var(--fs-ui);
    font-weight: var(--fw-600);
  }
  .icon-btn.small {
    width: 24px;
    height: 24px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 1px;
    padding: 0 2px;
  }
  .wd {
    display: grid;
    place-items: center;
    height: 22px;
    font-size: var(--fs-caption);
    font-weight: var(--fw-600);
    color: var(--text-3);
  }
  .day {
    display: grid;
    place-items: center;
    height: 28px;
    border-radius: 50%;
    font-size: var(--fs-ui);
    font-variant-numeric: tabular-nums;
    color: var(--text);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .day:hover {
    background: var(--fill-2);
  }
  .day.other {
    color: var(--text-4);
  }
  .day.today {
    color: var(--danger);
    font-weight: var(--fw-650);
  }
  .day.range {
    border-radius: 4px;
    background: var(--fill-2);
  }
  .day.sel {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: var(--fw-600);
  }
  .dp:focus {
    outline: none;
  }
  .time-pick-row {
    gap: 8px;
    padding: 4px 2px;
  }
  .time-pick-row .pop-input {
    width: auto;
    margin-left: auto;
  }
  .dp-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    padding: 6px 2px 2px;
  }
  .dp-remove {
    margin-right: auto;
    color: var(--text-3);
  }
  .dp-remove:hover {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 10%, transparent);
  }
  .times {
    gap: 6px;
  }
  .times .pop-input {
    flex: 1;
  }
  .to {
    color: var(--text-3);
    font-size: var(--fs-ui);
  }
  .hint {
    margin: 2px 8px 4px;
    font-size: var(--fs-footnote);
    color: var(--text-3);
  }
</style>
