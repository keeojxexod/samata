/**
 * Works out the reminders for the next few days and hands them to the Rust
 * side, which shows them as system notifications on time (even while the
 * window is minimized). Resent whenever assignments, events or the settings
 * change, and each morning.
 */

import { api } from './api';
import { clock } from './clock.svelte';
import { addDays, formatDailyTitle, formatReminderAt, formatTime, minutes, occurrences, pageDisplayTitle, parseDate, toISODate } from './dates';
import { planner } from './planner.svelte';
import { prefs, type RemindAssignments, type RemindEvents } from './prefs.svelte';
import { store } from './store.svelte';
import type { Assignment, CalEvent, Course, InlineReminderOccurrence, Reminder } from './types';
import { t } from './i18n';
import { ui } from './ui.svelte';

/** How far ahead reminders are scheduled (the list is rebuilt daily). */
const DAYS_AHEAD = 3;
/** How far back to look on startup for notifications missed while the app was closed. */
const MISSED_LOOKBACK_DAYS = 14;
const GRACE_MS = 5 * 60_000;

/** Local time of a date and "HH:MM", in ms since the epoch. */
function at(date: string, time: string): number {
  const d = parseDate(date);
  const m = minutes(time);
  d.setHours(Math.floor(m / 60), m % 60, 0, 0);
  return d.getTime();
}

export function computeReminders(
  assignments: Assignment[],
  events: CalEvent[],
  courses: Map<string, Course>,
  opts: {
    assignments: RemindAssignments;
    events: RemindEvents;
    today: string;
    now: number;
  },
): Reminder[] {
  const { today, now } = opts;
  const last = addDays(today, DAYS_AHEAD);
  const out: Reminder[] = [];
  const add = (r: Reminder) => {
    if (r.at > now) out.push(r);
  };

  for (const a of assignments) {
    if (a.deletedAt || a.status === 'done' || !a.dueDate) continue;
    if (a.dueDate < today || a.dueDate > last) continue;
    const course = a.courseId ? courses.get(a.courseId)?.name : undefined;
    const title = a.title || t('planner.reminders.untitledAssignment');
    const time = a.dueTime ? formatTime(a.dueTime) : null;
    if (opts.assignments === 'evening') {
      const day = addDays(a.dueDate, -1);
      add({
        key: `a:${a.id}:evening:${a.dueDate}`,
        at: at(day, '18:00'),
        title,
        body: [time ? t('planner.reminders.dueTomorrowAt', { time }) : t('planner.reminders.dueTomorrow'), course].filter(Boolean).join(' · '),
      });
    } else if (opts.assignments === 'morning') {
      add({
        key: `a:${a.id}:morning:${a.dueDate}`,
        at: at(a.dueDate, '09:00'),
        title,
        body: [time ? t('planner.reminders.dueTodayAt', { time }) : t('planner.reminders.dueToday'), course].filter(Boolean).join(' · '),
      });
    }
    // A due time gets a last call an hour before, whatever the setting.
    if (opts.assignments !== 'off' && a.dueTime) {
      add({
        key: `a:${a.id}:hour:${a.dueDate}T${a.dueTime}`,
        at: at(a.dueDate, a.dueTime) - 60 * 60_000,
        title,
        body: [t('planner.reminders.dueInAnHour', { time: formatTime(a.dueTime) }), course].filter(Boolean).join(' · '),
      });
    }
  }

  const lead = opts.events;
  if (lead > 0) {
    for (const e of events) {
      if (e.deletedAt || !e.startTime) continue;
      for (const occ of occurrences(e, today, last)) {
        if (occ.start < today) continue;
        const course = e.courseId ? courses.get(e.courseId)?.name : undefined;
        add({
          key: `e:${occ.key}:${e.startTime}:${lead}`,
          at: at(occ.start, e.startTime) - lead * 60_000,
          title: e.title || t('planner.reminders.untitledEvent'),
          body: [t('planner.reminders.startsIn', { count: lead, time: formatTime(e.startTime) }), e.location, course].filter(Boolean).join(' · '),
        });
      }
    }
  }
  return out.sort((x, y) => x.at - y.at);
}

function toInlineReminder(occ: InlineReminderOccurrence, today: string): Reminder | null {
  const date = occ.at.slice(0, 10);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return null;
  const time = occ.at.slice(11, 16) || '09:00';
  const page = store.byId.get(occ.pageId);
  const pageTitle = page ? pageDisplayTitle(page, today) : '';
  const title = occ.text || pageTitle || t('planner.reminders.inlineFallback');
  const when = formatReminderAt(occ.at, today);
  const body = pageTitle && pageTitle !== title ? `${when} · ${pageTitle}` : when;
  return {
    key: occ.key,
    at: at(date, time),
    title,
    body,
  };
}

let timer: ReturnType<typeof setTimeout> | undefined;
let rev = $state(0);
let startupDone = false;
let todayInlineBlocks = $state<{ status: string | null; times: string[] }[]>([]);
let todayPlannerTimes = $state<number[]>([]);

export const remindersState = $state({ todayUpcomingCount: 0 });

async function refreshTodayInlineBlocks(today: string) {
  try {
    const blocks = await api.listRemindersForDate(today, null);
    todayInlineBlocks = blocks.map((b) => ({
      status: b.status,
      times: b.times.length ? b.times : [b.at],
    }));
  } catch {
    todayInlineBlocks = [];
  }
}

if (typeof window !== 'undefined') {
  const bump = () => {
    rev++;
  };
  window.addEventListener('td:reminders-changed', bump);
  window.addEventListener('td:refresh-links', bump);
  window.addEventListener('td:sync-applied', bump);
  window.addEventListener('td:missed-reminders', (e) => {
    const count = Number((e as CustomEvent<{ count?: number }>).detail?.count ?? 0);
    if (count > 0) {
      ui.toast(
        t('planner.reminders.missedBody', { count }),
        { label: formatDailyTitle(clock.today, clock.today), run: () => store.openDaily(clock.today) },
        7000,
      );
    }
  });
}

$effect.root(() => {
  $effect(() => {
    if (!store.loaded) return;
    void rev;
    void refreshTodayInlineBlocks(clock.today);
  });

  $effect(() => {
    const today = clock.today;
    const nowTime = clock.time;
    const nowMs = Date.now();
    let count = 0;
    for (const block of todayInlineBlocks) {
      if (block.status === 'done' || block.status === 'canceled') continue;
      for (const rawAt of block.times) {
        if (rawAt.slice(0, 10) !== today) continue;
        const tm = rawAt.slice(11, 16) || '09:00';
        if (tm >= nowTime) count++;
      }
    }
    for (const atMs of todayPlannerTimes) {
      if (atMs >= nowMs && toISODate(new Date(atMs)) === today) count++;
    }
    remindersState.todayUpcomingCount = count;
  });

  $effect(() => {
    if (!planner.loaded) return;
    void rev;
    const today = clock.today;
    const assignments = planner.assignments;
    const events = planner.events;
    const courses = planner.courseById;
    const remindAssignments = prefs.remindAssignments;
    const remindEvents = prefs.remindEvents;
    clearTimeout(timer);
    timer = setTimeout(() => {
      void (async () => {
        const now = Date.now();
        const isStartup = !startupDone;
        const from = isStartup ? addDays(today, -MISSED_LOOKBACK_DAYS) : today;
        const to = addDays(today, DAYS_AHEAD);
        const plannerList = computeReminders(assignments, events, courses, {
          assignments: remindAssignments,
          events: remindEvents,
          today,
          now,
        });
        todayPlannerTimes = plannerList.filter((r) => toISODate(new Date(r.at)) === today).map((r) => r.at);
        const inlineOccs = await api.listRemindersInRange(from, to).catch(() => []);
        const inlineList = inlineOccs
          .map((occ) => toInlineReminder(occ, today))
          .filter((r): r is Reminder => !!r && (isStartup || r.at > now - GRACE_MS));
        const combined = [...plannerList, ...inlineList].sort((a, b) => a.at - b.at);
        startupDone = true;
        await api
          .setReminders(
            combined,
            isStartup
              ? {
                  startup: true,
                  missedTitle: t('planner.reminders.missedTitle'),
                  missedBody: t('planner.reminders.missedBody'),
                }
              : undefined,
          )
          .catch(() => {});
      })();
    }, 350);
  });
});
