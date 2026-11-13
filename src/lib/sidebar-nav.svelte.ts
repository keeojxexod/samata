/**
 * Navigation state and controls for cycling sequentially through sidebar items.
 * Handles duplicate pages in different sections (favorites, recent, databases)
 * by uniquely identifying each item's DOM presence and section context.
 */

import { prefs } from './prefs.svelte';
import { store } from './store.svelte';
import type { AppView } from './types';

let currentNavEl: HTMLElement | null = null;
let currentNavKey: string | null = null;
let lastNavIndex = -1;

export function getSidebarNavItems(): HTMLElement[] {
  return Array.from(
    document.querySelectorAll<HTMLElement>(
      '.sidebar .views .nav-main, .sidebar .scroll [role="treeitem"], .sidebar .scroll .tag-list .nav-main'
    )
  ).filter((el) => el.offsetWidth > 0 || el.offsetHeight > 0);
}

export function getItemNavKey(el: HTMLElement): string {
  if (el.dataset.navKey) return el.dataset.navKey;
  if (el.dataset.view) return `view:${el.dataset.view}`;
  if (el.dataset.dbId) return `db:${el.dataset.dbId}`;
  if (el.dataset.tag) return `tag:${el.dataset.tag}`;
  if (el.dataset.pageId) return `${el.dataset.section || 'tree'}:${el.dataset.pageId}`;
  return '';
}

export function isItemActive(el: HTMLElement): boolean {
  if (el.classList.contains('active')) return true;
  if (el.getAttribute('aria-current') === 'page') return true;
  if (el.getAttribute('aria-selected') === 'true') return true;
  if (el.closest('.nav-row.active, .row.active')) return true;
  return false;
}

export function setLastSidebarNav(el: HTMLElement | null) {
  currentNavEl = el;
  if (el) {
    const key = getItemNavKey(el);
    currentNavKey = key || null;
    const items = getSidebarNavItems();
    const idx = items.indexOf(el);
    if (idx !== -1) {
      lastNavIndex = idx;
    }
    items.forEach((item) => item.removeAttribute('data-sidebar-nav-active'));
    el.setAttribute('data-sidebar-nav-active', 'true');
  } else {
    currentNavKey = null;
    lastNavIndex = -1;
  }
}

export function resetSidebarNavToView(view: AppView) {
  if (!prefs.sidebarOpen) {
    prefs.sidebarOpen = true;
  }
  const items = getSidebarNavItems();
  const el = items.find((item) => item.dataset.view === view);
  if (el) {
    setLastSidebarNav(el);
  } else if (items.length > 0) {
    // If specific view is not found in items, fall back to index if valid
    const viewMap: Record<AppView, number> = {
      home: 0,
      calendar: 1,
      files: 2,
      entries: 3,
      recent: 0,
      pinned: 0,
      trash: 0,
      database: 0,
      tag: 0,
    };
    const fallbackIdx = viewMap[view] ?? 0;
    if (items[fallbackIdx]) {
      setLastSidebarNav(items[fallbackIdx]);
    }
  }
}

export function stepSidebar(delta: 1 | -1) {
  if (!prefs.sidebarOpen) {
    prefs.sidebarOpen = true;
  }

  const items = getSidebarNavItems();
  if (items.length === 0) {
    const navViews: AppView[] = ['home', 'calendar', 'files', 'entries'];
    const curViewIdx = navViews.indexOf(store.view as AppView);
    const nextIdx = Math.max(0, Math.min(navViews.length - 1, (curViewIdx === -1 ? 0 : curViewIdx) + delta));
    store.go(navViews[nextIdx]);
    return;
  }

  let curIdx = -1;
  const hasActiveItems = items.some(isItemActive);

  // 1. Direct DOM element match (same node still in sidebar)
  if (currentNavEl && items.includes(currentNavEl) && (!hasActiveItems || isItemActive(currentNavEl))) {
    curIdx = items.indexOf(currentNavEl);
  }

  // 2. NavKey match (e.g. Svelte re-rendered row for same section + page/view/db)
  if (curIdx === -1 && currentNavKey) {
    const keyIdx = items.findIndex((el) => getItemNavKey(el) === currentNavKey);
    if (keyIdx !== -1 && (!hasActiveItems || isItemActive(items[keyIdx]))) {
      curIdx = keyIdx;
    }
  }

  // 3. Attribute match
  if (curIdx === -1) {
    const markedIdx = items.findIndex(
      (el) => el.getAttribute('data-sidebar-nav-active') === 'true' && (!hasActiveItems || isItemActive(el))
    );
    if (markedIdx !== -1) {
      curIdx = markedIdx;
    }
  }

  // 4. Resolve from active items in sidebar (closest to lastNavIndex)
  if (curIdx === -1) {
    const matchingIndices: number[] = [];
    for (let i = 0; i < items.length; i++) {
      if (isItemActive(items[i])) {
        matchingIndices.push(i);
      }
    }

    if (matchingIndices.length > 0) {
      if (lastNavIndex >= 0) {
        let closest = matchingIndices[0];
        let minDiff = Math.abs(closest - lastNavIndex);
        for (let i = 1; i < matchingIndices.length; i++) {
          const diff = Math.abs(matchingIndices[i] - lastNavIndex);
          if (diff < minDiff) {
            minDiff = diff;
            closest = matchingIndices[i];
          }
        }
        curIdx = closest;
      } else {
        curIdx = delta > 0 ? matchingIndices[0] : matchingIndices[matchingIndices.length - 1];
      }
    } else if (lastNavIndex >= 0) {
      curIdx = Math.max(0, Math.min(items.length - 1, lastNavIndex));
    }
  }

  // 5. Determine target index
  let targetIdx: number;
  if (curIdx === -1) {
    targetIdx = delta > 0 ? 0 : items.length - 1;
  } else {
    targetIdx = Math.max(0, Math.min(items.length - 1, curIdx + delta));
  }

  const target = items[targetIdx];
  if (target) {
    setLastSidebarNav(target);
    target.click();
    target.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }
}

