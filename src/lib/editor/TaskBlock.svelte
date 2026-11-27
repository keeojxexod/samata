<script lang="ts">
  import { onMount } from 'svelte';
  import type { Editor } from '@tiptap/core';
  import type { Node as PmNode } from '@tiptap/pm/model';
  import { Fragment } from '@tiptap/pm/model';
  import Icon from '../components/Icon.svelte';
  import Popover from '../db/Popover.svelte';
  import OptionPicker from '../db/OptionPicker.svelte';
  import DatePicker from '../db/DatePicker.svelte';
  import { databases } from '../databases.svelte';
  import { store } from '../store.svelte';
  import { tabs } from '../tabs.svelte';
  import { ui } from '../ui.svelte';
  import { clock } from '../clock.svelte';
  import { colorVar } from '../colors';
  import { t } from '../i18n';
  import { formatDateValue, option, options } from '../db/schema';
  import type { DateValue } from '../types';
  import StatusIcon from '../ui/StatusIcon.svelte';
  import { extractTitleFromNode, inlineContentFromMeta } from './rich-title';

  let {
    id,
    editor,
    contentDOM,
    getPos,
    getNode,
  }: {
    id: string;
    editor: Editor;
    contentDOM: HTMLElement;
    getPos: () => number;
    getNode: () => PmNode;
  } = $props();

  const row = $derived(databases.rows[id]);
  const meta = $derived(store.byId.get(id));
  const tasksDbId = $derived(databases.tasksDbId);
  const schema = $derived(tasksDbId ? databases.schemas[tasksDbId] : null);

  const statusProp = $derived(schema?.properties.find((p) => p.type === 'status' || p.id === 'status'));
  const dueProp = $derived(schema?.properties.find((p) => p.type === 'date' || p.id === 'due'));
  const priorityProp = $derived(schema?.properties.find((p) => p.id === 'priority'));

  const currentStatus = $derived(statusProp && row ? (databases.get(row, statusProp) as string | null) : null);
  const statusOption = $derived(statusProp ? option(statusProp, currentStatus) : null);
  const isDone = $derived(statusOption ? statusOption.group === 'done' : false);

  const dueValue = $derived(dueProp && row ? (databases.get(row, dueProp) as DateValue | null) : null);
  const isOverdue = $derived(!!dueValue && !isDone && dueValue.start.slice(0, 10) < clock.today);

  const priorityValue = $derived(priorityProp && row ? (databases.get(row, priorityProp) as string | null) : null);
  const priorityOption = $derived(priorityProp ? option(priorityProp, priorityValue) : null);

  let slotEl = $state<HTMLElement | null>(null);
  let lastSavedTitle = $state('');
  let lastSavedRich = $state('');
  let hydrated = false;

  function applyExternalTitleToNode(title: string, titleRich: string) {
    if (editor.isDestroyed) return;
    const pos = getPos();
    const node = editor.state.doc.nodeAt(pos);
    if (!node || node.type.name !== 'taskBlock' || node.attrs.id !== id) return;
    const inlineJson = inlineContentFromMeta(title, titleRich);
    const schema = editor.schema;
    const nodes = inlineJson.map((item) => schema.nodeFromJSON(item));
    const fragment = Fragment.fromArray(nodes);
    if (node.content.eq(fragment)) return;
    const tr = editor.state.tr.replaceWith(pos + 1, pos + 1 + node.content.size, fragment);
    tr.setMeta('addToHistory', false);
    editor.view.dispatch(tr);
  }

  function checkFocus() {
    if (ui.focusTaskId === id) {
      ui.focusTaskId = null;
      setTimeout(() => {
        if (!editor.isDestroyed) {
          const pos = getPos();
          const node = editor.state.doc.nodeAt(pos);
          if (node) {
            editor.commands.focus(pos + 1 + node.content.size);
          }
        }
      }, 15);
    }
  }

  // Auto-focus when newly created
  $effect(() => {
    if (ui.focusTaskId === id) {
      checkFocus();
    }
  });

  // Sync external title changes (e.g. edited on task's own page or in Tasks table) into this taskBlock
  $effect(() => {
    const tVal = meta?.title;
    const rVal = meta?.titleRich ?? '';
    if (!hydrated || tVal === undefined || editor.isDestroyed) return;
    if (contentDOM.contains(document.activeElement)) return;
    if (tVal === lastSavedTitle && rVal === lastSavedRich) return;
    lastSavedTitle = tVal;
    lastSavedRich = rVal;
    applyExternalTitleToNode(tVal, rVal);
  });

  let saveTimer: ReturnType<typeof setTimeout>;
  function syncFromNode() {
    if (editor.isDestroyed) return;
    const node = getNode();
    if (!node) return;
    const { title, titleRich } = extractTitleFromNode(node);
    if (title === lastSavedTitle && titleRich === lastSavedRich) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      lastSavedTitle = title;
      lastSavedRich = titleRich;
      store.update(id, { title, titleRich }, { immediate: false });
    }, 250);
  }

  onMount(() => {
    if (slotEl && contentDOM.parentElement !== slotEl) {
      slotEl.appendChild(contentDOM);
    }
    if (tasksDbId) {
      void databases.ensure([tasksDbId]);
    }

    const node = getNode();
    if (node) {
      if (node.content.size === 0 && (meta?.title || meta?.titleRich)) {
        // Hydrate legacy atom taskBlock that only had title in store
        const tVal = meta?.title ?? '';
        const rVal = meta?.titleRich ?? '';
        lastSavedTitle = tVal;
        lastSavedRich = rVal;
        applyExternalTitleToNode(tVal, rVal);
      } else {
        const extracted = extractTitleFromNode(node);
        lastSavedTitle = extracted.title;
        lastSavedRich = extracted.titleRich;
      }
    }
    hydrated = true;

    const onUpdate = () => syncFromNode();
    editor.on('update', onUpdate);
    checkFocus();

    return () => {
      clearTimeout(saveTimer);
      editor.off('update', onUpdate);
    };
  });

  function toggleCheck(e: MouseEvent) {
    e.stopPropagation();
    if (!statusProp || !tasksDbId) return;
    const opts = options(statusProp);
    if (isDone) {
      const todoOpt = opts.find((o) => o.group === 'todo') ?? opts[0];
      if (todoOpt) databases.setCell(tasksDbId, id, statusProp.id, todoOpt.id);
    } else {
      const doneOpt = opts.find((o) => o.group === 'done') ?? opts.find((o) => o.id === 'done') ?? opts[opts.length - 1];
      if (doneOpt) databases.setCell(tasksDbId, id, statusProp.id, doneOpt.id);
    }
  }

  // Popovers state
  let statusAnchor = $state<HTMLElement | null>(null);
  let statusOpen = $state(false);

  let dueAnchor = $state<HTMLElement | null>(null);
  let dueOpen = $state(false);

  let priorityAnchor = $state<HTMLElement | null>(null);
  let priorityOpen = $state(false);

  let addAnchor = $state<HTMLElement | null>(null);
  let addOpen = $state(false);

  const hasCustomStatus = $derived(statusOption && currentStatus !== 'todo');
  const hasDue = $derived(!!dueValue);
  const hasPriority = $derived(!!priorityOption);
  const canAddProperty = $derived(!hasDue || !hasPriority || !hasCustomStatus);
  const hasOpenPopover = $derived(statusOpen || dueOpen || priorityOpen || addOpen);

  function formatDue(v: DateValue | null): string {
    if (!v) return '';
    const day = v.start.slice(0, 10);
    if (day === clock.today) return t('common.today');
    return formatDateValue(v);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
<div
  class="task-strip"
  class:done={isDone}
  class:popover-open={hasOpenPopover}
  data-task-id={id}
  draggable="false"
  onmousedown={(e) => {
    if (e.button === 1 && !(e.target as HTMLElement).closest('a, .page-mention, input, button, .popover, [role="dialog"]')) {
      e.preventDefault();
    }
  }}
  onauxclick={(e) => {
    if (e.button === 1 && !(e.target as HTMLElement).closest('a, .page-mention, input, button, .popover, [role="dialog"]')) {
      e.preventDefault();
      e.stopPropagation();
      tabs.openPage(id, { focus: false });
    }
  }}
  onclick={(e) => {
    const target = e.target as HTMLElement;
    if (!target.closest('button, input, .popover, .option-picker, [role="dialog"], .task-content-dom')) {
      const pos = getPos();
      const node = getNode();
      if (!editor.isDestroyed && node) {
        editor.commands.focus(pos + 1 + node.content.size);
      }
    }
  }}
>
  <button
    type="button"
    class="task-check"
    class:checked={isDone}
    contenteditable="false"
    onclick={toggleCheck}
    aria-label={isDone ? t('database.statusOptions.done') : t('database.statusOptions.todo')}
  >
    {#if isDone}
      <Icon name="check" size={11} stroke={2.5} />
    {/if}
  </button>

  <div bind:this={slotEl} class="task-content-slot" class:done={isDone}></div>

  <div class="task-right" contenteditable="false">
    <!-- Status Chip (shown when set to non-default, click to edit) -->
    {#if statusProp && tasksDbId && hasCustomStatus}
      <button
        bind:this={statusAnchor}
        type="button"
        class="prop-chip status-chip"
        onclick={(e) => {
          e.stopPropagation();
          statusOpen = !statusOpen;
        }}
        title={statusOption ? statusOption.name : t('database.templates.tasks.props.status')}
        aria-label={statusOption ? statusOption.name : t('database.templates.tasks.props.status')}
      >
        <StatusIcon id={statusOption.id} group={statusOption.group} color={statusOption.color} size={13} />
        <span>{statusOption.name}</span>
      </button>
    {/if}

    <!-- Due Date Chip (shown when set, click to edit) -->
    {#if dueProp && tasksDbId && hasDue}
      <button
        bind:this={dueAnchor}
        type="button"
        class="prop-chip due-chip"
        class:overdue={isOverdue}
        onclick={(e) => {
          e.stopPropagation();
          dueOpen = !dueOpen;
        }}
        title={t('database.templates.tasks.props.due')}
      >
        <Icon name="calendar" size={12} />
        <span>{formatDue(dueValue)}</span>
      </button>
    {/if}

    <!-- Priority Chip (shown when set, click to edit) -->
    {#if priorityProp && tasksDbId && hasPriority}
      <button
        bind:this={priorityAnchor}
        type="button"
        class="prop-chip priority-chip"
        style:color={colorVar(priorityOption.color)}
        onclick={(e) => {
          e.stopPropagation();
          priorityOpen = !priorityOpen;
        }}
        title={priorityOption ? priorityOption.name : t('database.templates.tasks.props.priority')}
        aria-label={priorityOption ? priorityOption.name : t('database.templates.tasks.props.priority')}
      >
        <Icon name="flag" size={13} />
      </button>
    {/if}

    <!-- Action Buttons (appear smoothly on hover, zero layout shift) -->
    <div class="task-hover-actions">
      {#if canAddProperty}
        <button
          bind:this={addAnchor}
          type="button"
          class="action-btn add-btn"
          title={t('common.actions.add')}
          aria-label={t('common.actions.add')}
          onclick={(e) => {
            e.stopPropagation();
            addOpen = !addOpen;
          }}
        >
          <Icon name="plus" size={12} stroke={2.2} />
        </button>
      {/if}

      <button
        type="button"
        class="action-btn open-btn"
        title={t('common.actions.open')}
        aria-label={t('common.actions.open')}
        onclick={(e) => {
          e.stopPropagation();
          if (e.ctrlKey || e.metaKey) tabs.openPage(id, { focus: false });
          else store.open(id);
        }}
        onmousedown={(e) => e.button === 1 && e.preventDefault()}
        onauxclick={(e) => {
          if (e.button === 1) {
            e.preventDefault();
            e.stopPropagation();
            tabs.openPage(id, { focus: false });
          }
        }}
      >
        <Icon name="relation" size={13} />
      </button>
    </div>

    <!-- Popovers -->
    {#if statusOpen && (statusAnchor || addAnchor)}
      <Popover anchor={statusAnchor ?? addAnchor!} onclose={() => (statusOpen = false)}>
        <OptionPicker
          dbId={tasksDbId!}
          prop={statusProp!}
          value={currentStatus}
          onchange={(val) => {
            if (tasksDbId && statusProp) {
              databases.setCell(tasksDbId, id, statusProp.id, val);
            }
            statusOpen = false;
          }}
          onclose={() => (statusOpen = false)}
        />
      </Popover>
    {/if}

    {#if dueOpen && (dueAnchor || addAnchor)}
      <Popover anchor={dueAnchor ?? addAnchor!} width={268} onclose={() => (dueOpen = false)}>
        <DatePicker
          value={dueValue}
          onchange={(val) => {
            if (tasksDbId && dueProp) {
              databases.setCell(tasksDbId, id, dueProp.id, val);
            }
          }}
        />
      </Popover>
    {/if}

    {#if priorityOpen && (priorityAnchor || addAnchor)}
      <Popover anchor={priorityAnchor ?? addAnchor!} onclose={() => (priorityOpen = false)}>
        <OptionPicker
          dbId={tasksDbId!}
          prop={priorityProp!}
          value={priorityValue}
          onchange={(val) => {
            if (tasksDbId && priorityProp) {
              databases.setCell(tasksDbId, id, priorityProp.id, val);
            }
            priorityOpen = false;
          }}
          onclose={() => (priorityOpen = false)}
        />
      </Popover>
    {/if}

    {#if addOpen && addAnchor}
      <Popover anchor={addAnchor} width={180} onclose={() => (addOpen = false)}>
        <div class="add-prop-menu">
          {#if !hasDue && dueProp}
            <button
              type="button"
              class="add-prop-item"
              onclick={(e) => {
                e.stopPropagation();
                addOpen = false;
                dueOpen = true;
              }}
            >
              <Icon name="calendar" size={14} />
              <span>{t('database.templates.tasks.props.due')}</span>
            </button>
          {/if}
          {#if !hasPriority && priorityProp}
            <button
              type="button"
              class="add-prop-item"
              onclick={(e) => {
                e.stopPropagation();
                addOpen = false;
                priorityOpen = true;
              }}
            >
              <Icon name="flag" size={14} />
              <span>{t('database.templates.tasks.props.priority')}</span>
            </button>
          {/if}
          {#if !hasCustomStatus && statusProp}
            <button
              type="button"
              class="add-prop-item"
              onclick={(e) => {
                e.stopPropagation();
                addOpen = false;
                statusOpen = true;
              }}
            >
              <StatusIcon id="in_progress" group="doing" color="yellow" size={14} />
              <span>{t('database.templates.tasks.props.status')}</span>
            </button>
          {/if}
        </div>
      </Popover>
    {/if}
  </div>
</div>

<style>
  .task-strip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    margin: 3px 0;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    transition:
      border-color var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease),
      opacity var(--dur-fast) var(--ease);
  }
  .task-strip:hover {
    border-color: var(--border);
    background: var(--fill);
  }
  .task-strip.done {
    opacity: 0.72;
  }
  .task-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    width: 17px;
    height: 17px;
    border-radius: 50%;
    border: 1.5px solid var(--text-4);
    background: transparent;
    padding: 0;
    color: var(--bg);
    cursor: pointer;
    transition:
      border-color var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease);
  }
  .task-check:hover {
    border-color: var(--accent);
  }
  .task-check.checked {
    background: var(--accent);
    border-color: var(--accent);
  }
  .task-content-slot {
    flex: 1;
    min-width: 60px;
    padding: 2px 4px;
    cursor: text;
  }
  .task-content-slot :global(.task-content-dom) {
    font-family: inherit;
    font-size: var(--fs-body);
    line-height: 1.4;
    color: var(--text);
    outline: none;
    overflow-wrap: anywhere;
  }
  .task-content-slot.done :global(.task-content-dom) {
    text-decoration: line-through;
    color: var(--text-3);
  }
  .task-content-slot :global(.task-content-dom.is-empty::before) {
    content: attr(data-placeholder);
    color: var(--text-4);
    pointer-events: none;
    float: left;
    height: 0;
  }
  .task-content-slot :global(a) {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .task-content-slot :global(code) {
    font-family: var(--font-mono);
    font-size: 0.88em;
    padding: 1px 4px;
    border-radius: var(--r-xs);
    background: var(--fill);
  }
  .task-right {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex: none;
  }
  .prop-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 6px;
    border-radius: 5px;
    border: none;
    background: var(--fill-2);
    font-size: var(--fs-footnote);
    color: var(--text-2);
    cursor: pointer;
    white-space: nowrap;
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .prop-chip:hover {
    background: var(--fill-3);
    color: var(--text);
  }
  .due-chip.overdue {
    color: var(--danger);
    background: color-mix(in srgb, var(--c-red) 14%, transparent);
  }
  .priority-chip {
    width: 22px;
    padding: 0;
    justify-content: center;
  }
  .task-hover-actions {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-fast) var(--ease);
  }
  .task-strip:hover .task-hover-actions,
  .task-strip:focus-within .task-hover-actions,
  .task-strip.popover-open .task-hover-actions {
    opacity: 1;
    pointer-events: auto;
  }
  .action-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--text-3);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .action-btn:hover {
    background: var(--fill-3);
    color: var(--text);
  }
  .add-prop-menu {
    display: flex;
    flex-direction: column;
    padding: 4px;
    gap: 2px;
  }
  .add-prop-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: var(--fs-footnote);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .add-prop-item:hover {
    background: var(--fill-2);
  }
</style>
