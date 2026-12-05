<script lang="ts">
  /** A database inside a page (the editor block's contents). */
  import Icon from '../components/Icon.svelte';
  import DatabaseView from './DatabaseView.svelte';
  import { databases, VIEW_NAMES, createDefaultView, ALL_PAGES_DB_ID, TASKS_DB_ID, FILES_DB_ID } from '../databases.svelte';
  import { store } from '../store.svelte';
  import { t } from '../i18n';
  import { shortId } from './schema';
  import type { DbView } from '../types';

  let {
    id,
    title = null,
    view,
    views,
    ontitle,
    onview,
    onviews,
  }: {
    id: string;
    title?: string | null;
    view: string | null;
    views: DbView[] | null;
    ontitle?: (title: string) => void;
    onview: (view: string) => void;
    onviews: (views: DbView[]) => void;
  } = $props();

  const meta = $derived(
    id === ALL_PAGES_DB_ID
      ? store.allPagesMeta
      : id === TASKS_DB_ID
        ? store.tasksMeta
        : id === FILES_DB_ID
          ? (store.byId.get(FILES_DB_ID) ?? {
              id: FILES_DB_ID,
              parentId: null,
              title: t('common.views.files'),
              icon: 'files',
              position: 0,
              favorite: 0,
              fullWidth: true,
              showBacklinks: false,
              createdAt: 0,
              updatedAt: 0,
              deletedAt: null,
              tags: [],
              kind: 'database' as const,
              sharedRoom: null,
            })
          : store.byId.get(id),
  );

  // Initialize independent views if the block does not have its own views yet:
  $effect(() => {
    if (databases.loaded && databases.isDatabase(id) && (!views || !views.length)) {
      const initialView = createDefaultView(id);
      onviews?.([initialView]);
      if (!view || view !== initialView.id) {
        onview?.(initialView.id);
      }
    }
  });
</script>

{#if !databases.loaded}
  <div class="gone">{t('common.loading')}</div>
{:else if (!meta && id !== ALL_PAGES_DB_ID && id !== TASKS_DB_ID && id !== FILES_DB_ID) || !databases.isDatabase(id)}
  <div class="gone"><Icon name="database" size={15} /> {t('dbTable.block.deleted')}</div>
{:else if meta?.deletedAt}
  <div class="gone">
    <Icon name="trash" size={15} /> {t('dbTable.block.inTrash', { title: meta.title || t('common.untitledDatabase') })}
    <button class="btn small raised" onclick={() => void store.restore(id)}>{t('common.actions.restore')}</button>
  </div>
{:else}
  <DatabaseView {id} embedded blockTitle={title} onblocktitle={ontitle} customViews={views} viewId={view} {onview} onchangeviews={onviews} />
{/if}

<style>
  .gone {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--r-md);
    background: var(--bg-grouped);
    font-size: var(--fs-ui);
    color: var(--text-3);
  }
  .gone .btn {
    margin-left: auto;
  }
</style>
