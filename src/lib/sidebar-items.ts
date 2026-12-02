/** The sidebar items that can be turned off (Pages always shows), and hiding them. */

import { t, type MessageKey } from './i18n';
import { prefs } from './prefs.svelte';
import { ui } from './ui.svelte';

/** An item's id, as prefs.sidebarHidden keeps it. */
export type SidebarItem = 'dailyCalendar' | 'home' | 'calendar' | 'tasks' | 'files' | 'entries' | 'favorites' | 'databases' | 'tags';

export const SIDEBAR_ITEMS: { key: SidebarItem; label: string }[] = [
  { key: 'dailyCalendar', label: t('shell.sidebar.dailyCalendar.title') },
  { key: 'home', label: t('common.views.home') },
  { key: 'calendar', label: t('common.views.calendar') },
  { key: 'tasks', label: t('common.views.tasks') },
  { key: 'files', label: t('common.views.files') },
  { key: 'entries', label: t('common.views.entries') },
  { key: 'favorites', label: t('shell.sidebar.sections.favorites') },
  { key: 'databases', label: t('shell.sidebar.sections.databases') },
  { key: 'tags', label: t('common.tags') },
];

/** What the toast says once an item is hidden: a sentence for each, since another language may word it around the name. */
const HIDDEN = {
  dailyCalendar: 'shell.sidebar.hidden.dailyCalendar',
  home: 'shell.sidebar.hidden.home',
  calendar: 'shell.sidebar.hidden.calendar',
  tasks: 'shell.sidebar.hidden.tasks',
  files: 'shell.sidebar.hidden.files',
  entries: 'shell.sidebar.hidden.entries',
  favorites: 'shell.sidebar.hidden.favorites',
  databases: 'shell.sidebar.hidden.databases',
  tags: 'shell.sidebar.hidden.tags',
} as const satisfies Record<SidebarItem, MessageKey>;

export function shownInSidebar(key: string): boolean {
  return !prefs.sidebarHidden[key];
}

export function setShownInSidebar(key: string, shown: boolean) {
  prefs.sidebarHidden[key] = !shown;
}

/** Right-click on a sidebar item: hide it, or open the list of them all. */
export function sidebarItemMenu(e: MouseEvent, key: SidebarItem) {
  e.preventDefault();
  e.stopPropagation();
  ui.openMenu({
    x: e.clientX,
    y: e.clientY,
    items: [
      {
        label: t('shell.sidebar.hideItem'),
        icon: 'eye-off',
        action: () => {
          setShownInSidebar(key, false);
          ui.toast(t(HIDDEN[key]), { label: t('common.actions.undo'), run: () => setShownInSidebar(key, true) });
        },
      },
      { label: t('shell.sidebar.customize'), icon: 'sliders', action: () => (ui.settingsOpen = true) },
    ],
  });
}
