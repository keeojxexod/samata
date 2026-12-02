<script lang="ts">
  import Popover from '../db/Popover.svelte';
  import OptionPicker from '../db/OptionPicker.svelte';
  import StatusIcon from '../ui/StatusIcon.svelte';
  import { TASK_STATUS_OPTIONS } from '../db/templates';
  import { TASKS_DB_ID } from '../types';
  import { t } from '../i18n';
  import type { Property } from '../types';

  let {
    status = 'todo',
    editable = true,
    onselect,
  }: {
    status: string;
    editable: boolean;
    onselect: (status: string) => void;
  } = $props();

  const statusProp: Property = {
    id: 'status',
    name: t('database.templates.tasks.props.status'),
    type: 'status',
    sortKey: 'a1',
    config: { options: TASK_STATUS_OPTIONS.map((o) => ({ ...o })) },
  };

  const currentOpt = $derived(
    TASK_STATUS_OPTIONS.find((o) => o.id === status) ?? TASK_STATUS_OPTIONS[1],
  );
  const isDone = $derived(currentOpt.group === 'done');

  let btnEl = $state<HTMLElement | null>(null);
  let open = $state(false);

  function handleClick(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (!editable) return;
    if (e.ctrlKey || e.metaKey || e.shiftKey) {
      open = false;
      onselect(isDone ? 'todo' : 'done');
      return;
    }
    open = !open;
  }
</script>

<button
  type="button"
  class="task-item-check round"
  class:checked={isDone}
  bind:this={btnEl}
  onmousedown={(e) => {
    e.preventDefault();
    e.stopPropagation();
  }}
  onclick={handleClick}
  aria-label={currentOpt.name}
  data-tip={currentOpt.name}
>
  <StatusIcon id={currentOpt.id} group={currentOpt.group} color={currentOpt.color} size={18} />
</button>

{#if open && btnEl}
  <Popover anchor={btnEl} onclose={() => (open = false)} align="start">
    <OptionPicker
      dbId={TASKS_DB_ID}
      prop={statusProp}
      value={currentOpt.id}
      allowCreate={false}
      onchange={(val) => {
        if (typeof val === 'string') onselect(val);
        open = false;
      }}
      onclose={() => (open = false)}
    />
  </Popover>
{/if}

<style>
  .task-item-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    margin: 0;
    border-radius: 50%;
    border: none;
    background: transparent;
    cursor: pointer;
    flex: none;
    line-height: 1;
    transition:
      background-color var(--dur-fast) var(--ease),
      transform var(--dur-fast) var(--ease);
  }
  .task-item-check:hover {
    background: var(--fill);
  }
  .task-item-check:hover :global(circle[stroke]) {
    stroke: var(--text-2);
  }
  .task-item-check:active {
    transform: scale(0.9);
  }
</style>
