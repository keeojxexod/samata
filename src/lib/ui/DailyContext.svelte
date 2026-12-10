<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import PageIcon from '../components/PageIcon.svelte';
  import StatusIcon from './StatusIcon.svelte';
  import { api } from '../api';
  import { clock } from '../clock.svelte';
  import { addDays, formatReminderAt, pageDisplayTitle, repeatSentence, toISODate } from '../dates';
  import { t } from '../i18n';
  import { split } from '../split.svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import { tabs } from '../tabs.svelte';
  import { ALL_PAGES_DB_ID, TASKS_DB_ID, type PageMeta, type ReminderBlock } from '../types';

  let { date }: { date: string } = $props();

  interface ActivityItem {
    page: PageMeta;
    kind: 'created' | 'edited';
    stamp: number;
  }

  let reminders = $state<ReminderBlock[]>([]);
  let reqId = 0;

  async function loadReminders(targetDate: string, today: string) {
    const mine = ++reqId;
    try {
      const missedFrom = targetDate === today ? addDays(targetDate, -14) : null;
      const list = await api.listRemindersForDate(targetDate, missedFrom);
      if (mine === reqId) reminders = list;
    } catch {
      if (mine === reqId) reminders = [];
    }
  }

  $effect(() => {
    void loadReminders(date, clock.today);
  });

  onMount(() => {
    const refresh = () => void loadReminders(date, clock.today);
    window.addEventListener('td:reminders-changed', refresh);
    window.addEventListener('td:refresh-links', refresh);
    window.addEventListener('td:sync-applied', refresh);
    return () => {
      window.removeEventListener('td:reminders-changed', refresh);
      window.removeEventListener('td:refresh-links', refresh);
      window.removeEventListener('td:sync-applied', refresh);
    };
  });

  const items = $derived.by(() => {
    const out: ActivityItem[] = [];
    for (const p of store.all) {
      if (
        p.deletedAt ||
        p.kind === 'database' ||
        p.kind === 'daily' ||
        p.id === ALL_PAGES_DB_ID ||
        p.id === TASKS_DB_ID ||
        p.parentId === TASKS_DB_ID ||
        store.isRow(p)
      ) {
        continue;
      }
      const created = p.createdAt > 0 && toISODate(new Date(p.createdAt)) === date;
      const edited = p.updatedAt > 0 && toISODate(new Date(p.updatedAt)) === date;
      if (!created && !edited) continue;
      out.push({
        page: p,
        kind: created ? 'created' : 'edited',
        stamp: created ? p.createdAt : p.updatedAt,
      });
    }
    return out.sort((a, b) => {
      if (a.kind !== b.kind) return a.kind === 'created' ? -1 : 1;
      return b.stamp - a.stamp;
    });
  });

  function pathOf(pid: string) {
    return store
      .ancestors(pid)
      .map((a) => pageDisplayTitle(a, clock.today) || t('common.untitled'))
      .join(' / ');
  }

  function isPastAt(at: string): boolean {
    const d = at.slice(0, 10);
    const tm = at.slice(11, 16);
    if (d < clock.today) return true;
    if (d === clock.today && tm) return tm < clock.time;
    return false;
  }

  function statusGroup(status: string | null): 'todo' | 'doing' | 'done' {
    if (status === 'done' || status === 'canceled') return 'done';
    if (status === 'in_progress' || status === 'waiting') return 'doing';
    return 'todo';
  }

  function open(e: MouseEvent, id: string, reminder?: { time?: string | null; text?: string }) {
    if (e.altKey) {
      split.show(id);
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      tabs.openPage(id, { focus: false });
      return;
    }
    if (reminder) {
      ui.focusNode = { type: 'reminder', time: reminder.time ?? undefined, text: reminder.text };
    }
    store.open(id);
  }
</script>

{#if reminders.length}
  <section class="daily-context daily-reminders">
    <h3 class="group-title">
      <span class="head">
        <Icon name="bell" size={14} stroke={2} />
        {t('pages.daily.remindersTitle')} · {t('pages.daily.remindersCount', { count: reminders.length })}
      </span>
    </h3>
    <div class="group">
      {#each reminders as r, idx (`${r.pageId}-${r.at}-${idx}`)}
        {@const source = store.byId.get(r.pageId)}
        {@const sourceName = source ? pageDisplayTitle(source, clock.today) || t('common.untitled') : ''}
        <button
          class="group-row link"
          onclick={(e) => open(e, r.pageId, { time: r.remindTime, text: r.title })}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
          onauxclick={(e) => e.button === 1 && (e.preventDefault(), tabs.openPage(r.pageId, { focus: false }))}
        >
          <span class="icon">
            {#if r.kind === 'taskItem'}
              <StatusIcon id={r.status ?? 'todo'} group={statusGroup(r.status)} size={15} />
            {:else if source?.icon}
              <PageIcon icon={source.icon} />
            {:else}
              <Icon name="bell" size={15} />
            {/if}
          </span>
          <span class="text">
            <span class="title" class:done={r.kind === 'taskItem' && (r.status === 'done' || r.status === 'canceled')}>
              {r.text || sourceName || t('pages.daily.reminderFallback')}
            </span>
            {#if sourceName && !(source?.kind === 'daily' && source.title === date)}
              <span class="path">{sourceName}</span>
            {/if}
          </span>
          <span class="rem-times">
            {#each r.times as at}
              <span
                class="rem-pill"
                class:past={r.isMissed || isPastAt(at)}
                title={r.repeat !== 'none' ? repeatSentence(r.repeat, r.until) : undefined}
              >
                <Icon name="bell" size={11} stroke={2} />
                <span>{at.slice(0, 10) !== date ? formatReminderAt(at, clock.today) : (at.slice(11, 16) || t('common.today'))}</span>
                {#if r.repeat !== 'none'}
                  <Icon name="repeat" size={10} stroke={2} />
                {/if}
              </span>
            {/each}
          </span>
          <Icon name="chevron-right" size={14} stroke={2} />
        </button>
      {/each}
    </div>
  </section>
{/if}

{#if items.length}
  <section class="daily-context">
    <h3 class="group-title">
      <span class="head">
        <Icon name="clock" size={14} stroke={2} />
        {t('pages.daily.activityTitle')} · {t('pages.daily.activityCount', { count: items.length })}
      </span>
    </h3>
    <div class="group">
      {#each items as item (item.page.id)}
        {@const p = item.page}
        <button
          class="group-row link"
          onclick={(e) => open(e, p.id)}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
          onauxclick={(e) => e.button === 1 && (e.preventDefault(), tabs.openPage(p.id, { focus: false }))}
        >
          <span class="icon">
            {#if p.icon}<PageIcon icon={p.icon} />{:else}<Icon name="page" size={16} />{/if}
          </span>
          <span class="text">
            <span class="title">{pageDisplayTitle(p, clock.today) || t('common.untitled')}</span>
            {#if pathOf(p.id)}<span class="path">{pathOf(p.id)}</span>{/if}
          </span>
          <span class="badge" class:created={item.kind === 'created'}>
            {item.kind === 'created' ? t('pages.daily.created') : t('pages.daily.edited')}
          </span>
          <Icon name="chevron-right" size={14} stroke={2} />
        </button>
      {/each}
    </div>
  </section>
{/if}

<style>
  .daily-context {
    margin: 28px 0 0;
    font-family: var(--font-ui);
  }
  .head {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .link {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 12px;
    min-height: 42px;
    padding: 8px 12px;
    text-align: left;
    color: var(--text-3);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .link:hover {
    background: var(--fill);
  }
  .link:first-child {
    border-top-left-radius: var(--r-md);
    border-top-right-radius: var(--r-md);
  }
  .link:last-child {
    border-bottom-left-radius: var(--r-md);
    border-bottom-right-radius: var(--r-md);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 20px;
    font-size: 16px;
    flex: none;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-size: var(--fs-body-ui);
    font-weight: 500;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title.done {
    color: var(--text-3);
    text-decoration: line-through;
  }
  .path {
    font-size: 12px;
    color: var(--text-3);
    margin-top: 1px;
  }
  .badge {
    flex: none;
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--fill-2);
    color: var(--text-2);
  }
  .badge.created {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .rem-times {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .rem-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 11%, transparent);
  }
  .rem-pill.past {
    color: var(--text-3);
    background: var(--fill-2);
    opacity: 0.72;
  }
</style>
