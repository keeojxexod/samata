<script lang="ts">
  /** A view's groupings: arbitrary number of grouping levels. */
  import Icon from '../components/Icon.svelte';
  import { databases } from '../databases.svelte';
  import { canGroup } from './query';
  import { typeInfo } from './schema';
  import { t } from '../i18n';
  import type { DbView } from '../types';

  let { dbId, view }: { dbId: string; view: DbView } = $props();

  const allProps = $derived(databases.props(dbId).filter(canGroup));
  const levels = $derived.by(() => {
    const arr = view.config.groups?.filter(Boolean) ?? [];
    if (arr.length) return arr;
    const legacy: string[] = [];
    if (view.config.group) legacy.push(view.config.group);
    if (view.config.subGroup && view.config.subGroup !== view.config.group) legacy.push(view.config.subGroup);
    return legacy;
  });
  const unused = $derived(allProps.filter((p) => !levels.includes(p.id)));

  function save(next: string[]) {
    databases.updateView(dbId, view.id, {
      groups: next,
      group: next[0] || undefined,
      subGroup: next[1] || undefined,
    });
  }
</script>

<div class="groups">
  {#if !allProps.length}
    <p class="empty">{t('dbTable.view.noGroup')}</p>
  {:else}
    {#each levels as propId, i (propId)}
      <div class="rule">
        <span class="lead">{i === 0 ? t('dbTable.view.groupBy') : t('dbEdit.sort.then')}</span>
        <select
          class="pop-input"
          value={propId}
          onchange={(e) => {
            const val = (e.currentTarget as HTMLSelectElement).value;
            save(levels.map((id, j) => (j === i ? val : id)));
          }}
        >
          {#each allProps.filter((p) => p.id === propId || !levels.includes(p.id)) as p (p.id)}
            <option value={p.id}>{p.name || typeInfo(p.type).label}</option>
          {/each}
        </select>
        <button class="icon-btn small" onclick={() => save(levels.filter((_, j) => j !== i))} aria-label={t('common.actions.remove')}>
          <Icon name="x" size={13} />
        </button>
      </div>
    {:else}
      <p class="empty">{t('dbTable.view.noGroup')}</p>
    {/each}
    {#if unused.length}
      <button class="pop-item add" onclick={() => save([...levels, unused[0].id])}>
        <Icon name="plus" size={14} />
        <span class="grow">{t('dbTable.view.groupBy')}</span>
      </button>
    {/if}
  {/if}
</div>

<style>
  .groups {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 4px;
  }
  .rule {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lead {
    flex: none;
    width: 96px;
    white-space: nowrap;
    font-size: var(--fs-footnote);
    color: var(--text-3);
    text-align: right;
  }
  .rule select {
    flex: 1;
    min-width: 150px;
  }
  .empty {
    margin: 0;
    padding: 8px 10px;
    font-size: var(--fs-footnote);
    color: var(--text-3);
  }
</style>
