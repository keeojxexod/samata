<script lang="ts">
  import Icon from './Icon.svelte';
  import { clock } from '../clock.svelte';
  import { addDays, addMonths, parseDate, startOfMonth, startOfWeek, weekdayNames } from '../dates';
  import { t } from '../i18n';
  import { fmt } from '../i18n/format';
  import { prefs } from '../prefs.svelte';
  import { sidebarItemMenu } from '../sidebar-items';
  import { store } from '../store.svelte';
  import { tabs } from '../tabs.svelte';

  let cursor = $state(clock.today);

  const activeDailyDate = $derived.by(() => {
    if (store.view === 'daily' && store.dailyDate) return store.dailyDate;
    if (store.view === 'page' && store.currentId) {
      const p = store.byId.get(store.currentId);
      if (p?.kind === 'daily' && !p.deletedAt) return p.title;
    }
    return null;
  });

  // Follow newly opened daily notes in the calendar cursor automatically.
  let seenActive: string | null = null;
  $effect(() => {
    const next = activeDailyDate;
    if (next && next !== seenActive) {
      seenActive = next;
      cursor = next;
    } else if (!next) {
      seenActive = null;
    }
  });

  const weekdays = $derived(weekdayNames(prefs.weekStart, 'short'));
  const monthPrefix = $derived(cursor.slice(0, 7));

  const titleLabel = $derived.by(() => {
    const raw = fmt.date(parseDate(cursor), { month: 'long', year: 'numeric' });
    return raw.charAt(0).toUpperCase() + raw.slice(1);
  });

  const days = $derived.by(() => {
    if (prefs.dailyCalendarMode === 'week') {
      const start = startOfWeek(cursor, prefs.weekStart);
      return Array.from({ length: 7 }, (_, i) => addDays(start, i));
    }
    const monthStart = startOfMonth(cursor);
    let gridStart = startOfWeek(monthStart, prefs.weekStart);
    const d = parseDate(monthStart);
    const daysInMonth = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
    // Keep 6 weeks always; if a 4-week month fits cleanly inside 4 rows, frame it with prev & next month rows.
    if (gridStart === monthStart && daysInMonth <= 28) {
      gridStart = addDays(gridStart, -7);
    }
    return Array.from({ length: 42 }, (_, i) => addDays(gridStart, i));
  });

  function step(dir: -1 | 1) {
    cursor = prefs.dailyCalendarMode === 'week' ? addDays(cursor, dir * 7) : addMonths(cursor, dir);
  }

  function goToday() {
    cursor = clock.today;
    store.openDaily(clock.today);
  }

  function toggleMode() {
    prefs.dailyCalendarMode = prefs.dailyCalendarMode === 'month' ? 'week' : 'month';
  }

  function openDay(e: MouseEvent, iso: string) {
    if (e.ctrlKey || e.metaKey) {
      tabs.openDaily(iso, { focus: false });
      return;
    }
    store.openDaily(iso);
  }
</script>

<section
  class="mini-cal"
  class:week-mode={prefs.dailyCalendarMode === 'week'}
  aria-label={t('shell.sidebar.dailyCalendar.title')}
  oncontextmenu={(e) => sidebarItemMenu(e, 'dailyCalendar')}
>
  <div class="cal-head">
    <span class="cal-month">{titleLabel}</span>
    <div class="cal-controls">
      <button
        type="button"
        class="cal-btn today-btn"
        class:current={activeDailyDate === clock.today && cursor.slice(0, 7) === clock.today.slice(0, 7)}
        onclick={goToday}
        aria-label={t('shell.sidebar.dailyCalendar.today')}
        data-tip={t('shell.sidebar.dailyCalendar.today')}
      >
        <Icon name="today" size={13} stroke={1.9} />
      </button>
      <button
        type="button"
        class="cal-btn mode-btn"
        onclick={toggleMode}
        aria-label={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.week') : t('shell.sidebar.dailyCalendar.month')}
        data-tip={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.week') : t('shell.sidebar.dailyCalendar.month')}
      >
        <Icon name={prefs.dailyCalendarMode === 'month' ? 'list' : 'calendar'} size={13} stroke={1.9} />
      </button>
      <button
        type="button"
        class="cal-btn prev-btn"
        onclick={() => step(-1)}
        aria-label={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.previousMonth') : t('shell.sidebar.dailyCalendar.previousWeek')}
        data-tip={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.previousMonth') : t('shell.sidebar.dailyCalendar.previousWeek')}
      >
        <Icon name="chevron-left" size={13} stroke={2} />
      </button>
      <button
        type="button"
        class="cal-btn"
        onclick={() => step(1)}
        aria-label={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.nextMonth') : t('shell.sidebar.dailyCalendar.nextWeek')}
        data-tip={prefs.dailyCalendarMode === 'month' ? t('shell.sidebar.dailyCalendar.nextMonth') : t('shell.sidebar.dailyCalendar.nextWeek')}
      >
        <Icon name="chevron-right" size={13} stroke={2} />
      </button>
    </div>
  </div>

  <div class="cal-weekdays" aria-hidden="true">
    {#each weekdays as w}
      <span>{w}</span>
    {/each}
  </div>

  <div class="cal-grid" role="grid">
    {#each days as iso (iso)}
      {@const hasNote = store.dailyByDate.has(iso)}
      {@const isToday = iso === clock.today}
      {@const isActive = iso === activeDailyDate}
      {@const isOutside = prefs.dailyCalendarMode === 'month' && iso.slice(0, 7) !== monthPrefix}
      <button
        type="button"
        class="cal-day"
        class:today={isToday}
        class:active={isActive}
        class:outside={isOutside}
        class:has-note={hasNote}
        data-date={iso}
        aria-label={hasNote ? `${iso} — ${t('shell.sidebar.dailyCalendar.hasNote')}` : iso}
        aria-pressed={isActive}
        onclick={(e) => openDay(e, iso)}
        onmousedown={(e) => e.button === 1 && e.preventDefault()}
        onauxclick={(e) => e.button === 1 && (e.preventDefault(), tabs.openDaily(iso, { focus: false }))}
      >
        <span class="num">{fmt.number(Number(iso.slice(8)))}</span>
        <span class="dot" aria-hidden="true"></span>
      </button>
    {/each}
  </div>
</section>

<style>
  .mini-cal {
    flex: none;
    margin: 0 8px 8px;
    padding: 4px 4px 6px;
    border-radius: var(--r-md);
    background: transparent;
    border-bottom: 1px solid var(--separator);
    user-select: none;
  }

  .cal-head {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 6px;
    min-width: 0;
  }

  .cal-month {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-sidebar);
    letter-spacing: -0.01em;
    padding-left: 4px;
  }

  .cal-controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: 1px;
  }

  .cal-btn {
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--r-sm);
    color: var(--text-3);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .cal-btn:hover {
    background: var(--fill);
    color: var(--text);
  }
  .today-btn.current {
    color: var(--text);
  }

  .cal-weekdays,
  .cal-grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 1px;
  }

  .cal-weekdays {
    margin-bottom: 2px;
  }

  .cal-weekdays span {
    text-align: center;
    font-size: 10.5px;
    font-weight: 500;
    color: var(--text-3);
    line-height: 16px;
  }

  .cal-day {
    position: relative;
    height: 25px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-sm);
    font-size: 11.5px;
    line-height: 1;
    color: var(--text-sidebar);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }

  .cal-day:hover {
    background: var(--fill);
    color: var(--text);
  }

  .cal-day.outside {
    color: var(--text-3);
    opacity: 0.45;
  }

  .cal-day.today {
    color: var(--text);
    font-weight: var(--fw-650);
    box-shadow: inset 0 0 0 1px var(--separator);
  }

  .cal-day.active {
    background: var(--fill-2);
    color: var(--text);
    font-weight: var(--fw-600);
    box-shadow: none;
  }
  .cal-day.active:hover {
    background: var(--fill-2);
    color: var(--text);
  }

  .num {
    display: block;
    line-height: 13px;
  }

  .dot {
    width: 3.5px;
    height: 3.5px;
    margin-top: 1px;
    border-radius: 50%;
    background: var(--text-3);
    opacity: 0;
  }

  .cal-day.has-note .dot {
    opacity: 0.85;
  }

  .cal-day.has-note.today:not(.active) .dot {
    background: var(--text-2);
    opacity: 0.9;
  }

  .cal-day.active.has-note .dot {
    background: var(--text);
    opacity: 0.85;
  }
</style>
