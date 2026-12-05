<script lang="ts">
  import { split } from '../split.svelte';
  import PageIcon from './PageIcon.svelte';
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import WindowControls from './WindowControls.svelte';
  import { isMac } from '../platform';
  import { drag, dragLater, endDrag, pageDragImage } from './TreeItem.svelte';
  import { clock } from '../clock.svelte';
  import { formatDailyTitle, pageDisplayTitle } from '../dates';
  import { prefs } from '../prefs.svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import { relativeWhen } from '../time';
  import { pageMenuItems } from '../page-actions';
  import { shortcuts } from '../shortcuts.svelte';
  import { databases } from '../databases.svelte';
  import { tabs } from '../tabs.svelte';
  import TabStrip from './TabStrip.svelte';
  import { ALL_PAGES_DB_ID, FILES_DB_ID } from '../types';
  import { t } from '../i18n';

  let { words = 0, scrolled = false }: { words?: number; scrolled?: boolean } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  const page = $derived(store.view === 'page' ? store.current : null);
  const VIEW_CRUMBS: Record<string, { label: string; icon: string }> = {
    home: { label: t('common.views.home'), icon: 'home' },
    calendar: { label: t('common.views.calendar'), icon: 'calendar' },
    tasks: { label: t('common.views.tasks'), icon: 'check-square' },
    files: { label: t('common.views.files'), icon: 'files' },
    entries: { label: t('common.views.entries'), icon: 'table' },
  };
  const viewCrumb = $derived(
    store.view === 'tag'
      ? { label: `#${store.tag ?? ''}`, icon: 'tag', pageIcon: '' }
      : store.view === 'daily' && store.dailyDate
        ? { label: formatDailyTitle(store.dailyDate, clock.today), icon: 'calendar', pageIcon: `daily:${store.dailyDate.slice(8, 10)}` }
        : VIEW_CRUMBS[store.view]
          ? { ...VIEW_CRUMBS[store.view], pageIcon: '' }
          : null,
  );
  const crumbs = $derived.by(() => {
    if (!page) return [];
    const all = [...store.ancestors(page.id), page];
    // Long paths collapse to: first › … › parent › page.
    if (all.length > 4) return [all[0], null, ...all.slice(-2)];
    return all;
  });

  // A page nobody has typed in yet reads "Created", not "Edited".
  const status = $derived.by(() => {
    if (store.view === 'entries') return t('shell.rowCount', { count: databases.rowCount(ALL_PAGES_DB_ID) });
    if (store.view === 'files') return t('shell.rowCount', { count: databases.rowCount(FILES_DB_ID) });
    if (store.view === 'tasks' && databases.tasksDbId) return t('shell.rowCount', { count: databases.rowCount(databases.tasksDbId) });
    if (!page) return '';
    if (page.kind === 'database') return t('shell.rowCount', { count: databases.rowCount(page.id) });
    const untouched = page.updatedAt - page.createdAt < 1500;
    const when = relativeWhen(untouched ? page.createdAt : page.updatedAt, now);
    if (when.kind === 'now') return t(untouched ? 'shell.titleBar.created.now' : 'shell.titleBar.edited.now');
    if (when.kind === 'relative') return t(untouched ? 'shell.titleBar.created.relative' : 'shell.titleBar.edited.relative', { when: when.text });
    return t(untouched ? 'shell.titleBar.created.date' : 'shell.titleBar.edited.date', { date: when.text });
  });

  let moreOpen = $state(false);
  function openMore(e: MouseEvent) {
    if (!page) return;
    moreOpen = true;
    ui.openMenuAt(e.currentTarget as Element, pageMenuItems(page.id, { words }), {
      alignRight: true,
      onClose: () => (moreOpen = false),
    });
  }
</script>

<header class="titlebar" class:scrolled class:tabbed={tabs.list.length > 1} class:bare={!prefs.sidebarOpen} data-tauri-drag-region>
  <div class="nav">
    {#if !prefs.sidebarOpen}
      <button class="icon-btn" onclick={() => (prefs.sidebarOpen = true)} data-tip={t('shell.titleBar.showSidebar')} data-tip-key={shortcuts.label('sidebar')}>
        <Icon name="sidebar-left" />
      </button>
    {/if}
    <button class="icon-btn" disabled={!store.canGoBack} onclick={() => store.back()} data-tip={t('shell.titleBar.back')} data-tip-key={shortcuts.label('back')}>
      <Icon name="arrow-left" />
    </button>
    <button class="icon-btn" disabled={!store.canGoForward} onclick={() => store.forward()} data-tip={t('shell.titleBar.forward')} data-tip-key={shortcuts.label('forward')}>
      <Icon name="arrow-right" />
    </button>
  </div>

  {#if tabs.list.length > 1}
    <TabStrip />
  {:else}
  <nav class="crumbs" data-tauri-drag-region aria-label={t('shell.titleBar.breadcrumb')}>
    {#if viewCrumb}
      <span class="crumb current view-crumb" data-tauri-drag-region>
        <span class="view-icon">
          {#if viewCrumb.pageIcon}<PageIcon icon={viewCrumb.pageIcon} />{:else}<Icon name={viewCrumb.icon} size={15} />{/if}
        </span>
        <span class="crumb-title" data-tauri-drag-region>{viewCrumb.label}</span>
      </span>
    {/if}
    {#each crumbs as c, i (c?.id ?? `gap-${i}`)}
      {#if i > 0}<span class="sep" data-tauri-drag-region><Icon name="chevron-right" size={12} stroke={2} /></span>{/if}
      {#if c === null}
        <span class="gap" data-tauri-drag-region>…</span>
      {:else}
        <button
          class="crumb"
          class:current={i === crumbs.length - 1}
          onclick={() => store.open(c.id)}
          draggable={i === crumbs.length - 1}
          ondragstart={(e) => {
            const id = c.id;
            const title = pageDisplayTitle(c, clock.today);
            e.dataTransfer?.setData('text/plain', title || t('common.untitled'));
            pageDragImage(e, title, c.icon);
            dragLater(id, 'main');
          }}
          ondragend={endDrag}
        >
          {#if c.icon}<span class="emoji"><PageIcon icon={c.icon} /></span>{:else if c.kind === 'database'}<Icon name="database" size={13} />{/if}
          <span class="crumb-title">{pageDisplayTitle(c, clock.today) || (c.kind === 'database' ? t('common.untitledDatabase') : t('common.untitled'))}</span>
        </button>
      {/if}
    {/each}
  </nav>
    <button class="icon-btn new-tab" onclick={() => tabs.newTab()} aria-label={t('shell.newTab')} data-tip={t('shell.newTab')} data-tip-key={shortcuts.label('newTab')}>
      <Icon name="plus" size={15} />
    </button>
    <div class="spacer" data-tauri-drag-region></div>
  {/if}

  {#if page}
    <div class="actions">
      <span class="status" data-tauri-drag-region>
        {store.saving ? t('shell.titleBar.saving') : status}
      </span>
      <button
        class="icon-btn"
        class:on={!!page.favorite}
        onclick={() => store.toggleFavorite(page.id)}
        data-tip={page.favorite ? t('shell.titleBar.removeFavorite') : t('shell.titleBar.addFavorite')}
      >
        <Icon name="star" size={15} stroke={page.favorite ? 1.6 : 1.9} filled={!!page.favorite} />
      </button>
      <button class="icon-btn" class:open={moreOpen} onclick={openMore} data-tip={t('common.actions.more')}>
        <Icon name="more" />
      </button>
    </div>
    <span class="divider"></span>
  {/if}
  <div class="app-tools">
    <button class="icon-btn" class:on={split.open} onclick={() => split.toggle()} data-tip={split.open ? t('shell.closeSplitView') : t('shell.splitView')} data-tip-key={shortcuts.label('split')} aria-label={t('shell.splitView')} aria-pressed={split.open}>
      <Icon name="split" size={15} />
    </button>
  </div>
  <span class="divider"></span>
  {#if !isMac}<WindowControls />{/if}
</header>

<style>
  /* With the sidebar hidden, the title bar holds the corner macOS draws its window buttons in. */
  .titlebar.bare {
    padding-left: var(--traffic-lights);
  }
  .titlebar {
    position: relative;
    height: var(--titlebar-h);
    display: flex;
    align-items: center;
    flex: none;
    user-select: none;
    background: var(--bg);
    z-index: 2;
  }
  /* A hairline appears once content scrolls underneath, like a macOS toolbar. */
  .titlebar::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 1px;
    background: var(--separator);
    opacity: 0;
    transition: opacity var(--dur) var(--ease);
    pointer-events: none;
  }
  .titlebar.scrolled::after {
    opacity: 1;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 4px 0 8px;
    flex: none;
  }
  .crumbs {
    display: flex;
    align-items: center;
    min-width: 0;
    flex: 0 1 auto;
    gap: 1px;
    overflow: hidden;
  }
  .crumb {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    max-width: 220px;
    min-width: 0;
    padding: 0 8px;
    border-radius: var(--r-sm);
    font-size: var(--fs-body-ui);
    color: var(--text-2);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .crumb:hover {
    background: var(--fill);
    color: var(--text);
  }
  .crumb.current {
    color: var(--text);
    font-weight: var(--fw-550);
  }
  .view-crumb:hover {
    background: none;
  }
  .view-icon {
    display: grid;
    color: var(--tint);
  }
  .crumb-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .emoji {
    font-size: 14px;
    line-height: 1;
  }
  .sep {
    color: var(--text-4);
    display: grid;
    place-items: center;
    width: 12px;
  }
  .gap {
    color: var(--text-3);
    padding: 0 4px;
  }
  .spacer {
    flex: 1;
    align-self: stretch;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 8px;
  }
  .status {
    margin-right: 8px;
    font-size: var(--fs-footnote);
    color: var(--text-3);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  /* With tabs, their names matter more than "Edited just now". */
  @media (max-width: 1200px) {
    .tabbed .status {
      display: none;
    }
  }
  .live-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    margin-right: 8px;
    padding: 0 9px;
    border-radius: 12px;
    background: var(--fill);
    font-size: var(--fs-footnote);
    color: var(--text-2);
    white-space: nowrap;
  }
  .live-chip:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c-green);
  }
  .live-chip.alone .live-dot {
    background: var(--text-3);
  }
  .live-chip.offline .live-dot {
    background: var(--c-orange);
  }
  .study {
    gap: 6px;
    margin-right: 4px;
  }
  .icon-btn.on {
    color: var(--text);
  }
  .icon-btn.open {
    background: var(--fill-2);
    color: var(--text);
  }
  .app-tools {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    margin-right: 4px;
  }
  .divider {
    flex: none;
    width: 1px;
    height: 16px;
    background: var(--separator-strong);
    margin: 0 4px 0 0;
  }
  @media (max-width: 880px) {
    .status {
      display: none;
    }
  }
</style>
