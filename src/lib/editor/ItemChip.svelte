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
  import { dueState, formatDate, formatDue, pageDisplayTitle } from '../dates';
  import { t, type MessageKey } from '../i18n';
  import { fmt } from '../i18n/format';
  import { fileKind, library } from '../library.svelte';
  import FileKindIcon from '../ui/FileKindIcon.svelte';
  import { planner } from '../planner.svelte';
  import { store } from '../store.svelte';
  import { tabs } from '../tabs.svelte';
  import { colorVar } from '../colors';
  import { ALL_PAGES_DB_ID, TASKS_DB_ID } from '../types';
  import { editorFileMenuItems, fileMenuItems, type FileViewMode } from '../file-actions';
  import { ui } from '../ui.svelte';
  import FileTile from '../ui/FileTile.svelte';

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
    onSwitchView,
    onRemove,
  }: { id: string; kind?: ChipKind; block?: boolean; /** One session of an event. */ date?: string; onSwitchView?: (mode: FileViewMode) => void; onRemove?: () => void } = $props();

  const page = $derived(kind === 'page' ? store.byId.get(id) : undefined);
  const assignment = $derived(kind === 'assignment' ? planner.assignmentById.get(id) : undefined);
  const event = $derived(kind === 'event' ? planner.eventById.get(id) : undefined);
  const file = $derived(kind === 'file' ? library.byId.get(id) : undefined);
  const pending = $derived(kind === 'file' && !file ? library.pending.get(id) : undefined);
  const item = $derived(page ?? assignment ?? event ?? file);
  const missing = $derived(!pending && (!item || !!item.deletedAt));

  // In the trash, it's deleted. Not here at all: someone else's (a page
  // written together links to the other person's pages) or gone for good.
  const title = $derived(
    pending
      ? pending.name || t('common.untitled')
      : !item
        ? t(NOT_HERE[kind] ?? NOT_HERE.page) // a kind from a newer version reads as a page
        : item.deletedAt
          ? t(DELETED[kind])
          : (page ? pageDisplayTitle(page, clock.today) : (assignment?.title ?? event?.title ?? file?.name)) || t('common.untitled'),
  );
  const urgency = $derived(assignment ? dueState(assignment, clock.today, clock.time) : 'none');

  function open(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (missing || pending) return;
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
    else void library.open(id);
  }

  function onContextMenu(e: MouseEvent) {
    if (kind !== 'file' || missing || pending) return;
    e.preventDefault();
    e.stopPropagation();
    const items = onSwitchView ? editorFileMenuItems(id, 'chip', onSwitchView, onRemove) : fileMenuItems(id);
    ui.openMenu({ x: e.clientX, y: e.clientY, items });
  }
</script>

<span
  class="chip {kind}"
  class:block
  class:missing
  class:pending={!!pending}
  role="link"
  tabindex="-1"
  onclick={open}
  oncontextmenu={onContextMenu}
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
  {:else if file && !missing && block}
    <span class="chip-icon"><FileTile {file} size={22} thumb={false} /></span>
  {:else}
    {@const sysIcon = page?.id === TASKS_DB_ID ? 'check-square' : page?.id === ALL_PAGES_DB_ID ? 'table' : null}
    <span class="chip-icon" style:color={event && !missing ? planner.eventColor(event) : undefined}>
      {#if sysIcon && !missing}<Icon name={sysIcon} size={block ? 18 : 15} />
      {:else if file && !missing}<FileKindIcon kind={fileKind(file)} size={block ? 18 : 15} />
      {:else if page?.icon && !missing}<span class="emoji"><PageIcon icon={page.icon} /></span>
      {:else}<Icon name={kind === 'page' ? (page?.kind === 'database' ? 'database' : 'page') : kind === 'event' ? 'calendar' : kind === 'assignment' ? 'assignment' : 'file'} size={block ? 18 : 15} />{/if}
    </span>{/if}<span class="chip-title" class:done={assignment?.status === 'done'}>{title}</span>
  {#if assignment && !missing && assignment.dueDate}
    <span class="chip-meta {urgency}">{formatDue(assignment.dueDate, assignment.dueTime, clock.today)}</span>
  {:else if event && !missing}
    <span class="chip-meta">{when(date ?? event.startDate, event.startTime)}</span>
  {/if}
</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.34em;
    height: auto !important;
    min-height: 0 !important;
    padding: 0.1em calc(0.48em - 2px);
    margin: 0 2px 0 0;
    border-radius: 6px;
    color: var(--text);
    font-family: var(--font-ui);
    font-size: 0.91em;
    font-weight: var(--fw-500);
    letter-spacing: -0.005em;
    line-height: 1.35;
    vertical-align: 0.03em;
    white-space: nowrap;
    cursor: pointer;
    box-sizing: border-box;
    transition:
      background-color var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  :global(.prose .page-mention:first-child) > .chip,
  :global(.prose :is(p, h1, h2, h3, li, blockquote, div) > .page-mention:first-child) > .chip,
  :global(.prose br + .page-mention) > .chip {
    margin-left: 0 !important;
  }
  .chip.page:not(.block) {
    display: inline;
    padding: 0;
    margin: 0 1px;
    border-radius: 0;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font-family: inherit;
    font-size: inherit;
    font-weight: inherit;
    letter-spacing: inherit;
    line-height: inherit;
    vertical-align: baseline;
  }
  .chip.page:not(.block) .chip-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1em;
    height: 1em;
    margin-right: 0.2em;
    color: var(--accent);
    vertical-align: -0.14em;
  }
  .chip.page:not(.block) .chip-title {
    display: inline;
    line-height: inherit;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 0.2em;
    text-decoration-thickness: 1px;
    text-decoration-color: color-mix(in srgb, var(--accent) 26%, transparent);
    transition: text-decoration-color var(--dur-fast) var(--ease);
  }
  .chip.page:not(.block):hover .chip-title {
    text-decoration-color: var(--accent);
  }
  .chip.page.missing:not(.block) {
    color: var(--text-3);
  }
  .chip.page.missing:not(.block) .chip-icon {
    color: var(--text-4);
  }
  .chip.task {
    background: var(--fill);
    box-shadow: inset 0 0 0 1px var(--hairline);
    border-radius: 6px;
    padding: 0.04em calc(0.45em - 2px);
    gap: 0.36em;
    transition:
      box-shadow var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease),
      opacity var(--dur-fast) var(--ease);
  }
  .chip.task:hover {
    box-shadow: inset 0 0 0 1px var(--separator-strong);
    background: var(--fill-2);
  }
  .chip.task.done {
    opacity: 0.68;
  }
  .chip-task-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    align-self: center;
    flex: none;
    width: 0.88em;
    height: 0.88em;
    border-radius: 50%;
    border: none;
    box-shadow: inset 0 0 0 max(1.3px, 0.085em) var(--text-4);
    background: transparent;
    padding: 0;
    color: var(--on-accent);
    cursor: pointer;
    line-height: 1;
    transition:
      box-shadow var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease);
  }
  .chip-task-check :global(svg) {
    width: 0.56em;
    height: 0.56em;
  }
  .chip-task-check:hover {
    box-shadow: inset 0 0 0 max(1.3px, 0.085em) var(--accent);
  }
  .chip-task-check.checked {
    background: var(--accent);
    box-shadow: none;
  }
  .chip-status,
  .chip-priority {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    align-self: center;
    flex: none;
    line-height: 1;
  }
  .chip-status :global(svg),
  .chip-priority :global(svg),
  .chip-status :global(.status-glyph) {
    width: 0.85em !important;
    height: 0.85em !important;
  }
  .status-dot,
  .priority-dot {
    width: 0.44em;
    height: 0.44em;
    border-radius: 50%;
    corner-shape: round !important;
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
    align-self: center;
    width: 1em;
    height: 1em;
    flex: none;
    line-height: 1;
    color: var(--text-3);
  }
  .chip-icon :global(svg.icon),
  .chip-icon :global(svg.page-glyph) {
    width: 0.94em;
    height: 0.94em;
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
    line-height: 1.35;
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
    box-shadow: none !important;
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

  .chip.pending {
    cursor: progress;
    background: linear-gradient(
      115deg,
      var(--fill-2) 0%,
      var(--fill-2) 34%,
      color-mix(in srgb, var(--accent) 18%, var(--fill-2)) 50%,
      var(--fill-2) 66%,
      var(--fill-2) 100%
    );
    background-size: 240% 100%;
    animation: chip-shimmer 1.6s linear infinite;
  }
  .chip.pending:hover {
    background: linear-gradient(
      115deg,
      var(--fill-2) 0%,
      var(--fill-2) 34%,
      color-mix(in srgb, var(--accent) 18%, var(--fill-2)) 50%,
      var(--fill-2) 66%,
      var(--fill-2) 100%
    );
    background-size: 240% 100%;
  }
  .chip.pending .chip-title {
    background: linear-gradient(
      115deg,
      var(--text-2) 0%,
      var(--text-2) 34%,
      var(--accent) 50%,
      var(--text-2) 66%,
      var(--text-2) 100%
    );
    background-size: 240% 100%;
    background-clip: text;
    -webkit-background-clip: text;
    color: transparent;
    -webkit-text-fill-color: transparent;
    text-decoration: none !important;
    animation: chip-shimmer 1.6s linear infinite;
  }
  .chip.pending .chip-icon {
    color: var(--accent);
    opacity: 0.78;
  }
  @keyframes chip-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: 0% 0;
    }
  }
</style>
