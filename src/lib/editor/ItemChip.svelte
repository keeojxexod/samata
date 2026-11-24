<script lang="ts">
  /**
   * A link to a page, assignment, event or file inside a page. Pages show as
   * an underlined title; assignments carry a live check and due date.
   */
  import { split } from '../split.svelte';
  import PageIcon from '../components/PageIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import StatusCheck from '../ui/StatusCheck.svelte';
  import { clock } from '../clock.svelte';
  import { dueState, formatDate, formatDue } from '../dates';
  import { t, type MessageKey } from '../i18n';
  import { fmt } from '../i18n/format';
  import { library } from '../library.svelte';
  import { planner } from '../planner.svelte';
  import { store } from '../store.svelte';
  import { tabs } from '../tabs.svelte';
  import { databases } from '../databases.svelte';
  import { option, options } from '../db/schema';
  import { colorVar } from '../colors';
  import type { DateValue } from '../types';
  import FileTile from '../ui/FileTile.svelte';
  import StatusIcon from '../ui/StatusIcon.svelte';

  type ChipKind = 'page' | 'assignment' | 'event' | 'file';

  const NOT_HERE = {
    page: 'blocks.chip.notHere.page',
    assignment: 'blocks.chip.notHere.assignment',
    event: 'blocks.chip.notHere.event',
    file: 'blocks.chip.notHere.file',
  } satisfies Record<ChipKind, MessageKey>;
  const DELETED = {
    page: 'blocks.chip.deleted.page',
    assignment: 'blocks.chip.deleted.assignment',
    event: 'blocks.chip.deleted.event',
    file: 'blocks.chip.deleted.file',
  } satisfies Record<ChipKind, MessageKey>;

  /** When an event's session is: "Oct 14", or "Oct 14, 3:05 PM" with its time (and the year when it isn't this one). */
  function when(iso: string, time: string | null): string {
    if (!time) return formatDate(iso);
    const [y, mo, day] = iso.split('-').map(Number);
    const [h, m] = time.split(':').map(Number);
    const year = y !== new Date().getFullYear() ? ({ year: 'numeric' } as const) : {};
    // In UTC, so a time a daylight-saving change skips (2:30 on the night clocks go forward) still reads as written.
    return fmt.dateTime(Date.UTC(y, mo - 1, day, h, m), { month: 'short', day: 'numeric', ...year, hour: 'numeric', minute: '2-digit', timeZone: 'UTC' });
  }

  let {
    id,
    kind = 'page',
    block = false,
    date,
  }: { id: string; kind?: ChipKind; block?: boolean; /** One session of an event. */ date?: string } = $props();

  const page = $derived(kind === 'page' ? store.byId.get(id) : undefined);
  const assignment = $derived(kind === 'assignment' ? planner.assignmentById.get(id) : undefined);
  const event = $derived(kind === 'event' ? planner.eventById.get(id) : undefined);
  const file = $derived(kind === 'file' ? library.byId.get(id) : undefined);
  const item = $derived(page ?? assignment ?? event ?? file);
  const missing = $derived(!item || !!item.deletedAt);

  const isTask = $derived(kind === 'page' && !missing && !!databases.tasksDbId && page?.parentId === databases.tasksDbId);
  const taskRow = $derived(isTask ? databases.rows[id] : undefined);
  const taskSchema = $derived(isTask && databases.tasksDbId ? databases.schemas[databases.tasksDbId] : undefined);
  const statusProp = $derived(taskSchema?.properties.find((p) => p.type === 'status' || p.id === 'status'));
  const statusVal = $derived(taskRow && statusProp ? (databases.get(taskRow, statusProp) as string | undefined) : undefined);
  const statusOption = $derived(statusProp ? option(statusProp, statusVal) : null);
  const isTaskDone = $derived(statusOption ? statusOption.group === 'done' : false);
  const dueProp = $derived(taskSchema?.properties.find((p) => p.type === 'date' || p.id === 'due'));
  const taskDue = $derived(taskRow && dueProp ? (databases.get(taskRow, dueProp) as DateValue | undefined) : undefined);
  const priorityProp = $derived(taskSchema?.properties.find((p) => p.id === 'priority'));
  const priorityVal = $derived(taskRow && priorityProp ? (databases.get(taskRow, priorityProp) as string | undefined) : undefined);
  const priorityOpt = $derived(priorityProp && priorityVal ? option(priorityProp, priorityVal) : null);

  $effect(() => {
    if (isTask && databases.tasksDbId) {
      void databases.ensure([databases.tasksDbId]);
    }
  });
  // In the trash, it's deleted. Not here at all: someone else's (a page
  // written together links to the other person's pages) or gone for good.
  const title = $derived(
    !item
      ? t(NOT_HERE[kind] ?? NOT_HERE.page) // a kind from a newer version reads as a page
      : item.deletedAt
        ? t(DELETED[kind])
        : (page?.title ?? assignment?.title ?? event?.title ?? file?.name) || t('common.untitled'),
  );
  const urgency = $derived(assignment ? dueState(assignment, clock.today, clock.time) : 'none');

  function open(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (missing) return;
    const me = e as MouseEvent;
    if (me.button === 1 || me.ctrlKey || me.metaKey) {
      if (kind === 'page') tabs.openPage(id, { focus: false });
      return;
    }
    if (kind === 'page') {
      // Alt+click opens the page beside this one.
      if (me.altKey) split.show(id);
      else store.open(id);
    }
    else if (kind === 'assignment') planner.openAssignment(id);
    else if (kind === 'event') planner.openEvent(id, date);
    else library.preview(id);
  }
</script>

<span
  class="chip {kind}"
  class:block
  class:missing
  class:task={isTask}
  class:done={isTaskDone}
  role="link"
  tabindex="-1"
  onclick={open}
  onkeydown={(e) => e.key === 'Enter' && open(e)}
  onmousedown={(e) => e.button === 1 && e.preventDefault()}
  onauxclick={(e) => {
    if (e.button === 1) {
      e.preventDefault();
      e.stopPropagation();
      if (kind === 'page') tabs.openPage(id, { focus: false });
    }
  }}
>
  {#if assignment && !missing}
    <span class="chip-icon check">
      <StatusCheck
        done={assignment.status === 'done'}
        color={planner.courseColor(assignment.courseId)}
        size={14}
        label={assignment.status === 'done' ? t('blocks.chip.markNotDone') : t('blocks.chip.markDone')}
        ontoggle={() => planner.toggleDone(id)}
      />
    </span>
  {:else if isTask}
    <button
      type="button"
      class="chip-task-check"
      class:checked={isTaskDone}
      onclick={(e) => {
        e.stopPropagation();
        if (!databases.tasksDbId || !statusProp) return;
        const opts = options(statusProp);
        if (isTaskDone) {
          const todoOpt = opts.find((o) => o.group === 'todo') ?? opts[0];
          if (todoOpt) databases.setCell(databases.tasksDbId, id, statusProp.id, todoOpt.id);
        } else {
          const doneOpt = opts.find((o) => o.group === 'done') ?? opts.find((o) => o.id === 'done') ?? opts[opts.length - 1];
          if (doneOpt) databases.setCell(databases.tasksDbId, id, statusProp.id, doneOpt.id);
        }
      }}
      aria-label={isTaskDone ? t('database.statusOptions.done') : t('database.statusOptions.todo')}
    >
      {#if isTaskDone}
        <Icon name="check" size={10} />
      {/if}
    </button>
  {:else if file && !missing && block}
    <span class="chip-icon"><FileTile {file} size={22} thumb={false} /></span>
  {:else}
    <span class="chip-icon" style:color={event && !missing ? planner.eventColor(event) : undefined}>
      {#if page?.icon && !missing}<span class="emoji"><PageIcon icon={page.icon} /></span>
      {:else}<Icon name={kind === 'page' ? 'page' : kind === 'event' ? 'calendar' : kind === 'assignment' ? 'assignment' : 'file'} size={block ? 18 : 15} />{/if}
    </span>
  {/if}
  <span class="chip-title" class:done={assignment?.status === 'done' || isTaskDone}>{title}</span>
  {#if assignment && !missing && assignment.dueDate}
    <span class="chip-meta {urgency}">{formatDue(assignment.dueDate, assignment.dueTime, clock.today)}</span>
  {:else if isTask && taskDue}
    <span class="chip-meta">{formatDate(taskDue.start.slice(0, 10))}</span>
  {:else if event && !missing}
    <span class="chip-meta">{when(date ?? event.startDate, event.startTime)}</span>
  {/if}
  {#if isTask && statusOption && statusVal !== 'todo'}
    <span class="chip-status" title={statusOption.name}>
      <StatusIcon id={statusOption.id} group={statusOption.group} color={statusOption.color} size={13} />
    </span>
  {/if}
  {#if isTask && priorityOpt}
    <span class="chip-priority" style:color={colorVar(priorityOpt.color)} title={priorityOpt.name}>
      <Icon name="flag" size={12} />
    </span>
  {/if}
</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.35em;
    height: auto !important;
    min-height: 0 !important;
    padding: 0.16em 0.5em;
    margin: 0 2px 0 0;
    border-radius: 6px;
    color: var(--text);
    font-family: inherit;
    font-size: inherit;
    font-weight: inherit;
    letter-spacing: inherit;
    line-height: 1.25;
    vertical-align: middle;
    white-space: nowrap;
    cursor: pointer;
    box-sizing: border-box;
    transition: background-color var(--dur-fast) var(--ease);
  }
  :global(.prose .page-mention:first-child) > .chip,
  :global(.prose :is(p, h1, h2, h3, li, blockquote, div) > .page-mention:first-child) > .chip,
  :global(.prose br + .page-mention) > .chip {
    margin-left: 0 !important;
  }
  .chip.page {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .chip.page:hover {
    background: color-mix(in srgb, var(--accent) 26%, transparent);
  }
  .chip.task {
    background: var(--bg-card, var(--fill));
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    padding: 0.15em 0.55em;
    gap: 0.4em;
    transition:
      border-color var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease),
      opacity var(--dur-fast) var(--ease);
  }
  .chip.task:hover {
    border-color: var(--border);
    background: var(--fill);
  }
  .chip.task.done {
    opacity: 0.72;
  }
  .chip-task-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 1.5px solid var(--text-4);
    background: transparent;
    padding: 0;
    color: var(--bg);
    cursor: pointer;
    line-height: 1;
    transition:
      border-color var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease);
  }
  .chip-task-check:hover {
    border-color: var(--accent);
  }
  .chip-task-check.checked {
    background: var(--accent);
    border-color: var(--accent);
  }
  .chip-status,
  .chip-priority {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    line-height: 1;
  }
  .status-dot,
  .priority-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--dot-color);
    box-shadow: 0 0 0 1px var(--dot-color);
    flex: none;
  }
  .chip.file {
    background: var(--fill-2);
  }
  .chip.file:hover {
    background: var(--fill-3);
  }
  .assignment,
  .event {
    background: var(--fill);
  }
  .assignment:hover,
  .event:hover {
    background: var(--fill-2);
  }
  .chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1em;
    height: 1em;
    flex: none;
    line-height: 1;
    color: var(--text-2);
  }
  .chip-icon :global(svg.icon),
  .chip-icon :global(svg.page-glyph) {
    width: 0.95em;
    height: 0.95em;
  }
  .chip-icon :global(.tile) {
    width: 1.1em !important;
    height: 1.1em !important;
    border-radius: 4px !important;
  }
  .chip-icon :global(.tile svg.icon) {
    width: 0.7em !important;
    height: 0.7em !important;
  }
  .chip-icon.check {
    margin-right: 0.08em;
  }
  .emoji {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1em;
    height: 1em;
    font-size: 1em;
    line-height: 1;
  }
  .chip-title {
    display: inline-block;
    font-family: inherit;
    font-size: inherit;
    font-weight: inherit;
    letter-spacing: inherit;
    line-height: 1.25;
    white-space: normal;
    text-decoration: none;
    text-decoration-thickness: 1px;
    text-decoration-color: var(--text-2);
    text-underline-offset: 0.18em;
    transition: text-decoration-color var(--dur-fast) var(--ease);
  }
  .chip:hover .chip-title {
    text-decoration: underline;
    text-decoration-color: var(--text-2);
  }
  /* Planner items read as tags rather than links. */
  .assignment .chip-title,
  .event .chip-title {
    text-decoration: none !important;
  }
  .assignment:hover .chip-title,
  .event:hover .chip-title {
    text-decoration: none !important;
  }
  .chip-title.done {
    color: var(--text-3) !important;
    text-decoration: line-through !important;
  }
  .chip:hover .chip-title.done {
    text-decoration: line-through !important;
    text-decoration-color: var(--text-3) !important;
  }
  .chip-meta {
    font-family: var(--font-ui);
    font-size: 0.8em;
    font-weight: var(--fw-500);
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .chip-meta.overdue {
    color: var(--danger);
  }
  .chip-meta.today {
    color: var(--c-orange);
  }

  /* Block form: a full-width row, like a sub-page in a list. */
  .chip.block {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: var(--h-md);
    padding: 4px 8px;
    margin: 0 -8px;
    border-radius: var(--r-sm);
    background: none !important;
    vertical-align: baseline;
  }
  .chip.block:hover {
    background: var(--fill) !important;
  }
  .chip.block .chip-icon {
    width: 24px;
    height: 24px;
    justify-content: center;
  }
  .chip.block .chip-icon :global(svg.icon),
  .chip.block .chip-icon :global(svg.page-glyph) {
    width: 18px;
    height: 18px;
  }
  .chip.block .emoji {
    font-size: 18px;
  }
  .chip.block .chip-title {
    font-weight: var(--fw-500);
  }

  .missing {
    color: var(--text-3);
    background: none !important;
  }
  .missing .chip-icon {
    color: var(--text-4);
  }
  .missing .chip-title {
    font-weight: var(--fw-400);
    text-decoration-line: line-through !important;
  }
  .missing:hover {
    background: none !important;
  }
</style>
