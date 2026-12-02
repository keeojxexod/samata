<script lang="ts" module>
  import { tabs } from '../tabs.svelte';
  import { renderIcon } from '../page-icon';
  import { t } from '../i18n';
  /**
   * The page being dragged (shared by every row): from the sidebar, or from
   * the title bar or the side pane's header (`from`), which only split view
   * takes; the tree ignores those.
   */
  export const drag = $state<{ id: string | null; from?: 'main' | 'side' }>({ id: null });

  let pending = 0;
  /**
   * Starts a drag from something the drop targets cover (title bar, side
   * pane header) a tick later: showing them in the same moment the drag
   * starts makes Chromium cancel it. A drag that's already over is left alone.
   */
  export function dragLater(id: string, from: 'main' | 'side') {
    const mine = ++pending;
    setTimeout(() => {
      if (mine === pending) Object.assign(drag, { id, from });
    });
  }

  const PAGE_GLYPH = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5Z"/><path d="M14 2v6h6"/></svg>';

  /**
   * What follows the pointer while a page is dragged: a small pill with its
   * icon and name, instead of a snapshot of whatever row it came from.
   */
  export function pageDragImage(e: DragEvent, title: string, icon?: string | null) {
    if (!e.dataTransfer) return;
    const chip = document.createElement('div');
    chip.className = 'drag-chip';
    const ico = document.createElement('span');
    ico.className = 'drag-chip-icon';
    if (icon) renderIcon(ico, icon);
    else ico.innerHTML = PAGE_GLYPH;
    const name = document.createElement('span');
    name.textContent = title || t('common.untitled');
    chip.append(ico, name);
    document.body.appendChild(chip);
    e.dataTransfer.setDragImage(chip, 16, 16);
    // The browser has its picture once this event is over.
    setTimeout(() => chip.remove());
  }

  /** Ends any drag (also cancels one still waiting to start). */
  export function endDrag() {
    pending++;
    drag.id = null;
    drag.from = undefined;
  }
</script>

<script lang="ts">
  import { databases } from '../databases.svelte';
  import { split } from '../split.svelte';
  import PageIcon from './PageIcon.svelte';
  import Icon from './Icon.svelte';
  import { clock } from '../clock.svelte';
  import { pageDisplayTitle } from '../dates';
  import { prefs } from '../prefs.svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import { pageMenuItems } from '../page-actions';
  import type { PageMeta } from '../types';

  let { page, favorite = false, recent = false }: { page: PageMeta; favorite?: boolean; recent?: boolean } = $props();

  const active = $derived(store.currentId === page.id);

  let zone = $state<'before' | 'after' | null>(null);

  // The row stays highlighted while its menu is open.
  let menuOpen = $state(false);
  function menu(e: MouseEvent, anchor?: Element) {
    e.preventDefault();
    e.stopPropagation();
    const items = pageMenuItems(page.id, { sidebar: true });
    const onClose = () => (menuOpen = false);
    menuOpen = true;
    if (anchor) ui.openMenuAt(anchor, items, { onClose });
    else ui.openMenu({ x: e.clientX, y: e.clientY, items, onClose });
  }

  function onRowClick(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('.act, .chev')) return;
    if (e.altKey) split.show(page.id);
    else if (e.ctrlKey || e.metaKey) tabs.openPage(page.id, { focus: false });
    else store.open(page.id);
  }

  // ------------------------------------------------------------ drag & drop

  function onDragStart(e: DragEvent) {
    if (favorite || !e.dataTransfer) return;
    drag.id = page.id;
    drag.from = undefined;
    e.dataTransfer.effectAllowed = 'move';
    const display = pageDisplayTitle(page, clock.today);
    e.dataTransfer.setData('text/plain', display || t('common.untitled'));
    pageDragImage(e, display, page.icon);
  }

  function onDragEnd() {
    drag.id = null;
    zone = null;
  }

  function onDragOver(e: DragEvent) {
    const id = drag.id;
    if (favorite || recent || !id || drag.from || id === page.id) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = (e.clientY - r.top) / r.height;
    const next = y < 0.5 ? 'before' : 'after';
    if (next !== zone) {
      zone = next;
    }
  }

  function onDragLeave() {
    zone = null;
  }

  function onDrop(e: DragEvent) {
    const id = drag.id;
    const where = zone;
    zone = null;
    if (recent || !id || !where || id === page.id) return;
    e.preventDefault();
    const siblings = store.roots.filter((p) => p.id !== id);
    const at = siblings.findIndex((p) => p.id === page.id);
    void store.move(id, null, where === 'before' ? at : at + 1);
  }
</script>

<div
  class="row"
  data-page-id={page.id}
  data-section={favorite ? 'favorite' : recent ? 'recent' : 'tree'}
  class:active
  class:menu-open={menuOpen}
  class:dragging={drag.id === page.id}
  class:drop-before={zone === 'before'}
  class:drop-after={zone === 'after'}
  style:padding-left="8px"
  role="treeitem"
  aria-selected={active}
  tabindex="0"
  draggable={!favorite}
  onclick={onRowClick}
  onmousedown={(e) => e.button === 1 && e.preventDefault()}
  onauxclick={(e) => {
    if ((e.target as HTMLElement).closest('.act, .chev')) return;
    if (e.button === 1) {
      e.preventDefault();
      tabs.openPage(page.id, { focus: false });
    }
  }}
  onkeydown={(e) => e.key === 'Enter' && (e.altKey ? split.show(page.id) : store.open(page.id))}
  oncontextmenu={menu}
  ondragstart={onDragStart}
  ondragend={onDragEnd}
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={onDrop}
>
  <span class="lead">
    <span class="glyph">
      {#if page.icon}<span class="emoji"><PageIcon icon={page.icon} /></span>{:else}<Icon name={page.kind === 'database' ? 'database' : 'page'} />{/if}
    </span>
  </span>
  <span class="title">{pageDisplayTitle(page, clock.today) || t('common.untitled')}</span>
  <span class="actions">
    <button
      class="act"
      tabindex="-1"
      onclick={(e) => {
        e.stopPropagation();
        menu(e, e.currentTarget as Element);
      }}
      data-tip={t('common.actions.more')}><Icon name="more" size={15} /></button
    >
  </span>
</div>

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--h-row);
    margin: 0 8px 2px;
    padding-right: 4px;
    border-radius: var(--r-sm);
    color: var(--text-sidebar);
    font-size: var(--fs-body-ui);
    outline: none;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .row:hover,
  .row.menu-open {
    background: var(--fill);
  }
  .row:focus-visible {
    box-shadow: inset 0 0 0 1.5px var(--focus);
  }
  .row.active {
    background: var(--fill-2);
    color: var(--text);
    font-weight: var(--fw-550);
  }
  .row.dragging {
    opacity: 0.4;
  }
  .row.drop-inside {
    background: var(--fill-2);
    box-shadow: inset 0 0 0 1.5px var(--text);
  }
  .row.drop-before::before,
  .row.drop-after::after {
    content: '';
    position: absolute;
    left: 8px;
    right: 8px;
    height: 2px;
    border-radius: 2px;
    background: var(--text);
    pointer-events: none;
  }
  .row.drop-before::before {
    top: -1px;
  }
  .row.drop-after::after {
    bottom: -1px;
  }

  /* Icon slot; on rows with children the chevron takes its place on hover. */
  .lead {
    position: relative;
    flex: none;
    width: 20px;
    height: 20px;
  }
  .glyph {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-3);
    transition: opacity var(--dur-fast) var(--ease);
  }
  .active .glyph {
    color: var(--text-2);
  }
  .emoji {
    font-size: 15px;
    line-height: 1;
  }
  .chev {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border-radius: var(--r-xs);
    color: var(--text-2);
    opacity: 0;
    transition:
      opacity var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease);
  }
  .chev :global(svg) {
    transition: transform var(--dur) var(--ease-out);
  }
  .chev.open :global(svg) {
    transform: rotate(90deg);
  }
  .chev:hover {
    background: var(--fill-2);
  }
  .row:hover .chev {
    opacity: 1;
  }
  .row:hover .glyph.has-kids {
    opacity: 0;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    gap: 1px;
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease);
  }
  .row:hover .actions,
  .row.menu-open .actions {
    opacity: 1;
  }
  .act {
    display: grid;
    place-items: center;
    width: var(--h-xs);
    height: var(--h-xs);
    border-radius: var(--r-xs);
    color: var(--text-3);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .act:hover {
    background: var(--fill-2);
    color: var(--text);
  }
</style>
