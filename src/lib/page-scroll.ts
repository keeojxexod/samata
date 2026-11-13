/**
 * Saves and restores scroll positions for pages, surviving app restarts and window resizing.
 */

const STORAGE_KEY = 'samata:page_scrolls';
let memoryScrolls: Record<string, number> = {};

try {
  const raw = localStorage.getItem(STORAGE_KEY);
  if (raw) memoryScrolls = JSON.parse(raw);
} catch {}

let saveTimer: ReturnType<typeof setTimeout> | undefined;

function persist() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(memoryScrolls));
  } catch {}
}

export function savePageScroll(pageId: string | null | undefined, scrollTop: number) {
  if (!pageId) return;
  const rounded = Math.round(scrollTop);
  if (rounded > 10) {
    memoryScrolls[pageId] = rounded;
  } else {
    delete memoryScrolls[pageId];
  }
  clearTimeout(saveTimer);
  saveTimer = setTimeout(persist, 250);
}

export function getPageScroll(pageId: string | null | undefined): number {
  if (!pageId) return 0;
  return memoryScrolls[pageId] ?? 0;
}

export function restorePageScroll(scroller: HTMLElement | null | undefined, pageId: string | null | undefined): boolean {
  if (!scroller || !pageId) return false;
  const saved = getPageScroll(pageId);
  const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight);

  // If the content completely fits on screen, display from top
  if (maxScroll <= 0 || saved <= 0) {
    scroller.scrollTop = 0;
    return true;
  }

  // Restore clamped to max scrollable height (handles window resizing)
  const target = Math.min(saved, maxScroll);
  scroller.scrollTop = target;
  return true;
}

