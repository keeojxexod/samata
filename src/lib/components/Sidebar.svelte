<script lang="ts">
  import Logo from './Logo.svelte';
  import PageIcon from './PageIcon.svelte';
  import SidebarCalendar from './SidebarCalendar.svelte';
  import Icon from './Icon.svelte';
  import TreeItem, { drag, pageDragImage } from './TreeItem.svelte';
  import { prefs, syncSystemTheme, type Theme } from '../prefs.svelte';
  import { shownInSidebar, sidebarItemMenu } from '../sidebar-items';
  import { tabs } from '../tabs.svelte';
  import { store, type AppView } from '../store.svelte';
  import { tags } from '../tags.svelte';
  import { planner } from '../planner.svelte';
  import { library } from '../library.svelte';
  import { databases } from '../databases.svelte';
  import { pageMenuItems } from '../page-actions';
  import { setLastSidebarNav } from '../sidebar-nav.svelte';
  import { itemsByDay } from '../calendar.svelte';
  import { clock } from '../clock.svelte';
  import { formatDailyTitle } from '../dates';
  import { remindersState } from '../reminders.svelte';
  import { comboKeys, shortcuts, type ShortcutId } from '../shortcuts.svelte';
  import { changeLook } from '../look-transition';
  import { ui } from '../ui.svelte';
  import { ALL_PAGES_DB_ID, TASKS_DB_ID } from '../types';
  import { t, type MessageKey } from '../i18n';
  import { fmt } from '../i18n/format';

  const MIN = 208;
  const MAX = 420;
  const DEFAULT = 252;

  let resizing = $state(false);
  let isScrolled = $state(false);

  // 20-30 recently edited pages (excluding database rows/tasks), newest first
  const recentPages = $derived.by(() => {
    return store.all
      .filter((p) => !p.deletedAt && p.kind !== 'database' && p.id !== ALL_PAGES_DB_ID && p.id !== TASKS_DB_ID && !store.isRow(p) && p.parentId !== TASKS_DB_ID)
      .sort((a, b) => (b.updatedAt || b.createdAt || 0) - (a.updatedAt || a.createdAt || 0))
      .slice(0, 30);
  });

  function startResize(e: PointerEvent) {
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    resizing = true;
    const startX = e.clientX;
    const startW = prefs.sidebarWidth;
    const move = (ev: PointerEvent) => {
      prefs.sidebarWidth = Math.round(Math.min(MAX, Math.max(MIN, startW + ev.clientX - startX)));
    };
    const up = () => {
      resizing = false;
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  }

  function toggleSection(name: string) {
    prefs.sections[name] = !prefs.sections[name];
  }

  const todayEvents = $derived.by(() => {
    const d = itemsByDay(clock.today, clock.today).get(clock.today);
    return d ? d.allDay.length + d.timed.length : 0;
  });

  const nav: { view: AppView; label: string; icon: string; key: ShortcutId }[] = [
    { view: 'home', label: t('common.views.home'), icon: 'home', key: 'goHome' },
    { view: 'calendar', label: t('common.views.calendar'), icon: 'calendar', key: 'goCalendar' },
    { view: 'tasks', label: t('common.views.tasks'), icon: 'check-square', key: 'goTasks' },
    { view: 'files', label: t('common.views.files'), icon: 'files', key: 'goFiles' },
    { view: 'entries', label: t('common.views.entries'), icon: 'table', key: 'goEntries' },
  ];
  const shownNav = $derived(nav.filter((n) => shownInSidebar(n.view)));
  const searchKeys = $derived(shortcuts.combos('search')[0] ? comboKeys(shortcuts.combos('search')[0]).join(' ') : '');
  const counts = $derived<Record<string, number>>({
    calendar: todayEvents,
    tasks: databases.openTasksCount,
    files: library.live.length,
    entries: databases.rowCount(ALL_PAGES_DB_ID),
  });
  const countTips = $derived<Record<string, string>>({
    calendar: t('shell.sidebar.eventsToday', { count: todayEvents }),
    tasks: t('shell.sidebar.tasksCount', { count: databases.openTasksCount }),
    files: t('shell.sidebar.fileCount', { count: library.live.length }),
    entries: t('shell.sidebar.entriesCount', { count: databases.rowCount(ALL_PAGES_DB_ID) }),
  });
  /** A count at the end of a row: the locale's digits, no thousands separator (there's little room). */
  const badge = (n: number) => fmt.number(n, { useGrouping: false });

  const isTodayActive = $derived(
    (store.view === 'daily' && store.dailyDate === clock.today) ||
      (store.view === 'page' && !!store.current && store.current.kind === 'daily' && store.current.title === clock.today),
  );

  /** The database open, or the one whose row is open. */
  const openDb = $derived(store.current?.kind === 'database' ? store.current.id : databases.dbOf(store.currentId));
  let dbMenuFor = $state<string | null>(null);

  function dbMenu(e: MouseEvent, id: string, anchor?: Element) {
    e.preventDefault();
    e.stopPropagation();
    dbMenuFor = id;
    const items = pageMenuItems(id, { sidebar: true });
    const onClose = () => (dbMenuFor = null);
    if (anchor) ui.openMenuAt(anchor, items, { onClose });
    else ui.openMenu({ x: e.clientX, y: e.clientY, items, onClose });
  }

  // App-wide buttons: appearance, Trash and Settings moved to bottom sidebar.
  const themeIcon = $derived(prefs.theme === 'system' ? 'monitor' : prefs.theme === 'dark' ? 'moon' : 'sun');
  const THEME_TIPS = { system: 'shell.titleBar.appearance.system', dark: 'shell.titleBar.appearance.dark', light: 'shell.titleBar.appearance.light' } as const satisfies Record<Theme, MessageKey>;
  const themeTip = $derived(t(THEME_TIPS[prefs.theme] ?? THEME_TIPS.light));
  function cycleTheme() {
    void syncSystemTheme();
    changeLook(() => (prefs.theme = prefs.theme === 'system' ? 'light' : prefs.theme === 'light' ? 'dark' : 'system'));
  }
  const trashCount = $derived(
    store.trash.length +
      planner.events.filter((e) => e.deletedAt).length +
      library.files.filter((f) => f.deletedAt).length,
  );

  let trashHover = $state(false);
  function onTrashDragOver(e: DragEvent) {
    if (!drag.id) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    trashHover = true;
  }
  function onTrashDrop(e: DragEvent) {
    const id = drag.id;
    trashHover = false;
    if (!id) return;
    e.preventDefault();
    drag.id = null;
    void store.trashPage(id);
  }

  function onSidebarClick(e: MouseEvent) {
    const el = (e.target as HTMLElement | null)?.closest<HTMLElement>(
      '.sidebar .top-today .nav-main, .sidebar .views .nav-main, .sidebar .scroll [role="treeitem"], .sidebar .scroll .tag-list .nav-main'
    );
    if (el && !(e.target as HTMLElement | null)?.closest('.act, .row-more, .section-add, .section-title, .collapse')) {
      setLastSidebarNav(el);
    }
  }
</script>

<aside class="sidebar" class:resizing style:width="{prefs.sidebarWidth}px" onclickcapture={onSidebarClick}>
  <div class="head" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <Logo size={20} />
      <span data-tauri-drag-region>Samata</span>
    </div>
    <div class="head-actions">
      <button class="icon-btn collapse" onclick={() => (prefs.sidebarOpen = false)} data-tip={t('shell.sidebar.hide')} data-tip-key={shortcuts.label('sidebar')}>
        <Icon name="sidebar-left" />
      </button>
      <button class="icon-btn" onclick={() => void store.create(null)} data-tip={t('shell.newPage')} data-tip-key={shortcuts.label('newPage')}>
        <Icon name="compose" />
      </button>
    </div>
  </div>

  <button class="search" class:with-cal={shownInSidebar('dailyCalendar')} onclick={() => (ui.searchOpen = true)}>
    <span class="lead search-icon"><Icon name="search" size={15} stroke={2} /></span>
    <span>{t('common.views.search')}</span>
    {#if searchKeys}<kbd>{searchKeys}</kbd>{/if}
  </button>

  <div class="top-today" class:no-cal={!shownInSidebar('dailyCalendar')}>
    <div class="nav-row" class:active={isTodayActive}>
      <button
        class="nav-main"
        data-view="today"
        onclick={(e) => {
          if (e.ctrlKey || e.metaKey) tabs.openDaily(clock.today, { focus: false });
          else store.openDaily(clock.today);
        }}
        onmousedown={(e) => e.button === 1 && e.preventDefault()}
        onauxclick={(e) => e.button === 1 && (e.preventDefault(), tabs.openDaily(clock.today, { focus: false }))}
        aria-current={isTodayActive ? 'page' : undefined}
        data-tip={formatDailyTitle(clock.today, clock.today)}
        data-tip-key={shortcuts.label('capture')}
      >
        <span class="lead tinted"><PageIcon icon={`daily:${clock.today.slice(8, 10)}`} /></span>
        <span class="label">{formatDailyTitle(clock.today, clock.today)}</span>
      </button>
      {#if remindersState.todayUpcomingCount}
        <span class="count" data-tip={t('shell.sidebar.remindersToday', { count: remindersState.todayUpcomingCount })}>
          {badge(remindersState.todayUpcomingCount)}
        </span>
      {/if}
    </div>
  </div>

  {#if shownInSidebar('dailyCalendar')}
    <SidebarCalendar />
  {/if}

  {#if shownNav.length}
  <nav class="views" class:scrolled={isScrolled} aria-label={t('shell.sidebar.views')}>
    {#each shownNav as n (n.view)}
      <div class="nav-row" class:active={store.view === n.view}>
        <button class="nav-main" data-view={n.view} onclick={(e) => { if (n.view === 'tasks') { window.dispatchEvent(new Event('td:flush')); void store.flush().then(() => databases.refreshInlineTasks()); } (e.ctrlKey || e.metaKey ? tabs.open({ view: n.view, id: null }, { focus: false }) : store.go(n.view)); }} onmousedown={(e) => e.button === 1 && e.preventDefault()} onauxclick={(e) => e.button === 1 && (e.preventDefault(), tabs.open({ view: n.view, id: null }, { focus: false }))} oncontextmenu={(e) => sidebarItemMenu(e, n.view)} aria-current={store.view === n.view ? 'page' : undefined} data-tip={n.label} data-tip-key={shortcuts.label(n.key)}>
          <span class="lead tinted"><Icon name={n.icon} /></span>
          <span class="label">{n.label}</span>
        </button>
        {#if counts[n.view]}
          <span class="count" data-tip={countTips[n.view]}>{badge(counts[n.view])}</span>
        {/if}
      </div>
    {/each}
  </nav>
  {/if}

  <div class="scroll" onscroll={(e) => (isScrolled = (e.currentTarget as HTMLElement).scrollTop > 2)}>
    {#if store.favorites.length && shownInSidebar('favorites')}
      <section>
        <div class="section-head">
          <button class="section-title" onclick={() => toggleSection('favorites')} oncontextmenu={(e) => sidebarItemMenu(e, 'favorites')} aria-expanded={!prefs.sections.favorites}>
            {t('shell.sidebar.sections.favorites')}
            <span class="caret" class:closed={prefs.sections.favorites}><Icon name="chevron-down" size={11} stroke={2.4} /></span>
          </button>
        </div>
        {#if !prefs.sections.favorites}
          <div role="tree" aria-label={t('shell.sidebar.sections.favorites')}>
            {#each store.favorites as p (p.id)}
              <TreeItem page={p} favorite />
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    {#if databases.loaded && shownInSidebar('databases')}
      <section>
        <div class="section-head">
          <button class="section-title" onclick={() => toggleSection('databases')} oncontextmenu={(e) => sidebarItemMenu(e, 'databases')} aria-expanded={!prefs.sections.databases}>
            {t('shell.sidebar.sections.databases')}
            <span class="caret" class:closed={prefs.sections.databases}><Icon name="chevron-down" size={11} stroke={2.4} /></span>
          </button>
          <button class="section-add" onclick={() => (ui.newDatabase = { parentId: null })} data-tip={t('shell.sidebar.newDatabase')}><Icon name="plus" size={14} stroke={2} /></button>
        </div>
        {#if !prefs.sections.databases}
          <div class="tag-list">
            {#each databases.list.filter(d => d.id !== ALL_PAGES_DB_ID && d.id !== TASKS_DB_ID) as d (d.id)}
              {@const n = databases.rowCount(d.id)}
              <div class="nav-row db-row" class:active={openDb === d.id} class:menu-open={dbMenuFor === d.id}>
                <button
                  class="nav-main"
                  data-db-id={d.id}
                  draggable="true"
                  onclick={() => store.open(d.id)}
                  onpointerenter={() => void databases.ensure([d.id])}
                  oncontextmenu={(e) => dbMenu(e, d.id)}
                  ondragstart={(e) => {
                    drag.id = d.id;
                    drag.from = undefined;
                    e.dataTransfer?.setData('text/plain', d.title || t('common.untitledDatabase'));
                    pageDragImage(e, d.title || t('common.untitledDatabase'), d.icon);
                  }}
                  ondragend={() => (drag.id = null)}
                >
                  <span class="lead">{#if d.icon}<span class="emoji"><PageIcon icon={d.icon} /></span>{:else}<Icon name="database" />{/if}</span>
                  <span class="label">{d.title || t('common.untitledDatabase')}</span>
                </button>
                <button
                  class="row-more"
                  onclick={(e) => {
                    e.stopPropagation();
                    dbMenu(e, d.id, e.currentTarget as Element);
                  }}
                  aria-label={t('common.actions.more')}
                  data-tip={t('common.actions.more')}><Icon name="more" size={15} /></button
                >
                {#if n}<span class="count" data-tip={t('shell.rowCount', { count: n })}>{badge(n)}</span>{/if}
              </div>
            {:else}
              <button class="row-btn muted" onclick={() => (ui.newDatabase = { parentId: null })}>
                <span class="lead"><Icon name="plus" /></span>
                <span class="label">{t('shell.sidebar.addDatabase')}</span>
              </button>
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    {#if tags.used.length && shownInSidebar('tags')}
      <section>
        <div class="section-head">
          <button class="section-title" onclick={() => toggleSection('tags')} oncontextmenu={(e) => sidebarItemMenu(e, 'tags')} aria-expanded={!prefs.sections.tags}>
            {t('common.tags')}
            <span class="caret" class:closed={prefs.sections.tags}><Icon name="chevron-down" size={11} stroke={2.4} /></span>
          </button>
        </div>
        {#if !prefs.sections.tags}
          <div class="tag-list">
            {#each tags.used as name (name)}
              <div class="nav-row" class:active={store.view === 'tag' && store.tag === name}>
                <button class="nav-main" data-tag={name} onclick={() => store.openTag(name)}>
                  <span class="lead"><span class="dot" style:--dot={tags.color(name)}></span></span>
                  <span class="label">#{name}</span>
                </button>
                <span class="count">{badge(tags.counts.get(name) ?? 0)}</span>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    <section>
      <div class="section-head">
        <button class="section-title" onclick={() => toggleSection('pages')} aria-expanded={!prefs.sections.pages}>
          {t('shell.sidebar.sections.recentPages')}
          <span class="caret" class:closed={prefs.sections.pages}><Icon name="chevron-down" size={11} stroke={2.4} /></span>
        </button>
        <button class="section-add" onclick={() => void store.create(null)} data-tip={t('shell.newPage')}><Icon name="plus" size={14} stroke={2} /></button>
      </div>
      {#if !prefs.sections.pages}
        <div role="tree" aria-label={t('shell.sidebar.sections.recentPages')}>
          {#if !store.loaded}
            <div class="side-sk" aria-hidden="true">
              <span class="side-sk-bar w75"></span>
              <span class="side-sk-bar w55"></span>
              <span class="side-sk-bar w85"></span>
              <span class="side-sk-bar w62"></span>
            </div>
          {:else}
            {#each recentPages as p (p.id)}
              <div>
                <TreeItem page={p} recent />
              </div>
            {/each}
          {/if}
        </div>
        {#if store.loaded && recentPages.length === 0}
          <button class="row-btn muted" onclick={() => void store.create(null)}>
            <span class="lead"><Icon name="plus" /></span>
            <span class="label">{t('shell.sidebar.addPage')}</span>
          </button>
        {/if}
      {/if}
    </section>
  </div>

  <footer class="foot">
    <div class="foot-left">
      <button class="foot-btn" onclick={cycleTheme} data-tip={themeTip} data-tip-key={shortcuts.label('theme')} aria-label={themeTip}>
        <Icon name={themeIcon} size={16} />
      </button>
      <button class="foot-btn" class:open={ui.settingsOpen} onclick={() => (ui.settingsOpen = true)} data-tip={t('common.views.settings')} aria-label={t('common.views.settings')}>
        <Icon name="settings" size={16} />
      </button>
    </div>
    <div class="foot-right">
      <button
        class="foot-btn trash"
        class:open={ui.trashOpen}
        class:armed={!!drag.id}
        class:target={trashHover}
        onclick={() => (ui.trashOpen = true)}
        ondragover={onTrashDragOver}
        ondragleave={() => (trashHover = false)}
        ondrop={onTrashDrop}
        data-tip={t('shell.titleBar.trashTip', { count: trashCount })}
        aria-label={t('common.views.trash')}
      >
        <Icon name="trash" size={16} />
        {#if trashCount}<span class="badge">{trashCount > 99 ? t('shell.titleBar.badgeOverflow', { max: 99 }) : fmt.number(trashCount)}</span>{/if}
      </button>
    </div>
  </footer>

  <div
    class="resizer"
    role="separator"
    aria-orientation="vertical"
    onpointerdown={startResize}
    ondblclick={() => (prefs.sidebarWidth = DEFAULT)}
   
  ></div>
</aside>

<style>
  .sidebar {
    position: relative;
    /* Above the page, so the resize handle's outer half can be grabbed. */
    z-index: 1;
    flex: none;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-sidebar);
    box-shadow: inset -1px 0 0 var(--separator);
    user-select: none;
  }
  .sidebar.resizing {
    cursor: col-resize;
  }
  .side-sk {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 12px 10px;
  }
  .side-sk-bar {
    height: 14px;
    border-radius: 5px;
    background: var(--fill, rgba(128, 128, 128, 0.1));
    opacity: 0.7;
  }
  .side-sk-bar.w75 { width: 75%; }
  .side-sk-bar.w55 { width: 55%; }
  .side-sk-bar.w85 { width: 85%; }
  .side-sk-bar.w62 { width: 62%; }

  /* Header: aligned to the title bar's height. */
  .head {
    height: var(--titlebar-h);
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    /* The logo sits in the rows' 20px icon column (16px in), the name on
       the label column, and the buttons line up with the rows' actions. */
    padding: 0 10px 0 calc(16px + var(--traffic-lights));
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: var(--fs-body-ui);
    font-weight: var(--fw-650);
    letter-spacing: -0.012em;
    color: var(--text);
  }
  .brand span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .brand :global(.logo) {
    flex: none;
    pointer-events: none;
    user-select: none;
    -webkit-user-drag: none;
    --logo-hands: var(--bg-sidebar);
  }
  .head-actions {
    display: flex;
    gap: 2px;
  }
  .collapse {
    opacity: 0;
    transition:
      opacity var(--dur) var(--ease),
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .sidebar:hover .collapse,
  .collapse:focus-visible {
    opacity: 1;
  }

  /* Search field */
  .search {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--h-md);
    margin: 0 8px 6px;
    padding: 0 6px 0 8px;
    border-radius: var(--r-sm);
    background: var(--fill);
    color: var(--text-3);
    font-size: var(--fs-body-ui);
    text-align: left;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .search.with-cal {
    margin-bottom: 6px;
  }
  .top-today {
    flex: none;
    margin-bottom: 4px;
  }
  .top-today.no-cal {
    margin-bottom: 6px;
  }
  .search:hover {
    background: var(--fill-2);
  }
  .search > span:not(.lead) {
    flex: 1;
  }
  .search .search-icon {
    color: var(--text-3);
  }
  .search kbd {
    background: var(--bg-elevated);
    box-shadow:
      0 0 0 0.5px var(--hairline),
      0 0.5px 1px rgba(0, 0, 0, 0.06);
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
    overflow-y: overlay;
    overflow-x: hidden;
    padding-top: 4px;
    padding-bottom: 8px;
  }
  .scroll::-webkit-scrollbar {
    width: 6px;
    height: 6px;
  }
  .scroll::-webkit-scrollbar-button,
  .scroll::-webkit-scrollbar-button:single-button,
  .scroll::-webkit-scrollbar-button:vertical:decrement,
  .scroll::-webkit-scrollbar-button:vertical:increment {
    display: none !important;
    width: 0 !important;
    height: 0 !important;
    background: transparent !important;
  }
  .scroll::-webkit-scrollbar-track,
  .scroll::-webkit-scrollbar-corner {
    background: transparent !important;
  }
  .scroll::-webkit-scrollbar-thumb {
    background-color: transparent;
    border-radius: 6px;
    transition: background-color 0.15s ease;
  }
  .sidebar:hover .scroll::-webkit-scrollbar-thumb {
    background-color: var(--fill-3);
  }
  .sidebar:hover .scroll::-webkit-scrollbar-thumb:hover {
    background-color: var(--text-4);
  }
  section + section {
    margin-top: 16px;
  }

  /* Section headers */
  .section-head {
    display: flex;
    align-items: center;
    height: var(--h-sm);
    padding: 0 12px 0 8px;
  }
  .section-title {
    display: flex;
    align-items: center;
    gap: 4px;
    height: var(--h-xs);
    padding: 0 8px;
    border-radius: var(--r-xs);
    font-size: var(--fs-caption);
    font-weight: var(--fw-600);
    letter-spacing: 0.01em;
    color: var(--text-3);
    transition: color var(--dur-fast) var(--ease);
  }
  .section-title:hover {
    color: var(--text-2);
  }
  .caret {
    display: grid;
    opacity: 0;
    transition:
      opacity var(--dur-fast) var(--ease),
      transform var(--dur) var(--ease-out);
  }
  .section-head:hover .caret,
  .caret.closed {
    opacity: 1;
  }
  .caret.closed {
    transform: rotate(-90deg);
  }
  .section-add {
    margin-left: auto;
    display: grid;
    place-items: center;
    width: var(--h-xs);
    height: var(--h-xs);
    border-radius: var(--r-xs);
    color: var(--text-3);
    opacity: 0;
    transition:
      opacity var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .section-head:hover .section-add {
    opacity: 1;
  }
  .section-add:hover {
    background: var(--fill-2);
    color: var(--text);
  }

  /* Navigation rows share the tree rows' metrics: a 30px row
     inset 10px from the edges, a 20px icon slot, and trailing accessories
     that sit 4px from the right edge, like a tree row's actions. */
  .nav-row {
    display: flex;
    align-items: center;
    height: var(--h-row);
    margin: 0 8px;
    border-radius: var(--r-sm);
    color: var(--text-sidebar);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .nav-row:hover {
    background: var(--fill);
  }
  .nav-row:has(.nav-main:active) {
    background: var(--fill-2);
  }
  .nav-row.active {
    background: var(--fill-2);
    color: var(--text);
    font-weight: var(--fw-550);
  }
  .nav-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 100%;
    padding: 0 8px;
    border-radius: var(--r-sm);
    font-size: var(--fs-body-ui);
    text-align: left;
  }
  .nav-main:focus-visible {
    outline: none;
    box-shadow: inset 0 0 0 1.5px var(--focus);
  }
  .nav-row .count {
    margin-right: 12px;
  }
  .emoji {
    font-size: 15px;
    line-height: 1;
  }
  .row-more {
    display: none;
    place-items: center;
    width: var(--h-xs);
    height: var(--h-xs);
    margin-right: 4px;
    border-radius: var(--r-xs);
    color: var(--text-3);
  }
  .db-row:hover .row-more,
  .db-row.menu-open .row-more {
    display: grid;
  }
  .db-row:hover .count,
  .db-row.menu-open .count {
    display: none;
  }
  .row-more:hover {
    background: var(--fill-2);
    color: var(--text);
  }
  .db-row.menu-open {
    background: var(--fill);
  }
  .count.alert {
    color: var(--danger);
    font-weight: var(--fw-600);
  }
  .count.news {
    color: var(--accent);
    font-weight: var(--fw-600);
  }
  .views {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-bottom: 12px;
    margin-bottom: 0;
    position: relative;
    z-index: 2;
    background: var(--bg-sidebar);
    transition: box-shadow var(--dur-fast) var(--ease);
  }
  .views.scrolled {
    box-shadow: 0 3px 3px -2px rgba(0, 0, 0, 0.08);
  }
  :global([data-theme='dark']) .views.scrolled {
    box-shadow: 0 3px 3px -2px rgba(0, 0, 0, 0.35);
  }
  .tinted {
    color: var(--tint);
  }
  .tag-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    /* Full width like every other row (it isn't always in a flex row). */
    width: calc(100% - 16px);
    min-width: 0;
    height: var(--h-row);
    margin: 0 8px;
    padding: 0 8px;
    border-radius: var(--r-sm);
    font-size: var(--fs-body-ui);
    color: var(--text-sidebar);
    text-align: left;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .row-btn:hover {
    background: var(--fill);
  }
  .row-btn:active {
    background: var(--fill-2);
  }
  .row-btn.muted {
    color: var(--text-3);
  }
  .lead {
    flex: none;
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    color: var(--text-2);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: var(--fs-footnote);
    color: var(--text-3);
    font-variant-numeric: tabular-nums;
  }
  .root-drop {
    height: 24px;
    margin: 0 8px;
    border-radius: var(--r-sm);
  }
  .root-drop.over {
    box-shadow: inset 0 2px 0 var(--text);
  }

  /* Resize grip: invisible until hovered, then a 2px rule. */
  .foot {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    border-top: 1px solid var(--separator);
  }
  .foot-left,
  .foot-right {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .foot-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--r-sm);
    color: var(--text-3);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease),
      transform var(--dur-fast) var(--ease);
  }
  .foot-btn:hover {
    background: var(--fill);
    color: var(--text);
  }
  .foot-btn.open {
    background: var(--fill-2);
    color: var(--text);
  }
  .foot-btn.trash.armed {
    background: var(--fill);
    color: var(--text);
  }
  .foot-btn.trash.target {
    background: color-mix(in srgb, var(--danger) 16%, transparent);
    color: var(--danger);
    transform: scale(1.12);
  }
  .badge {
    position: absolute;
    top: -1px;
    right: -3px;
    min-width: 14px;
    height: 14px;
    padding: 0 4px;
    border-radius: 7px;
    background: var(--text-3);
    color: var(--bg);
    font-size: 9.5px;
    font-weight: var(--fw-600);
    line-height: 14px;
    text-align: center;
    font-variant-numeric: tabular-nums;
    box-shadow: 0 0 0 1.5px var(--bg);
    pointer-events: none;
  }
  .resizer {
    position: absolute;
    top: 0;
    right: -4px;
    width: 8px;
    height: 100%;
    cursor: col-resize;
    z-index: 5;
  }
  .resizer::after {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 3px;
    width: 2px;
    background: var(--separator-strong);
    opacity: 0;
    transition: opacity var(--dur) var(--ease);
  }
  .resizer:hover::after,
  .resizing .resizer::after {
    opacity: 1;
    transition-delay: 80ms;
  }
</style>
