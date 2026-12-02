/**
 * Page icons: an emoji, or one of the app's line icons with an optional
 * colour ("icon:book-open" or "icon:book-open:blue").
 */

import { PALETTE, type ColorKey } from './colors';
import { PAGE_ICONS, PAGE_ICON_GROUPS, PAGE_ICON_GROUP_LABELS, type PageIconDef } from './page-icons-data';

export { PAGE_ICONS, PAGE_ICON_GROUPS, PAGE_ICON_GROUP_LABELS };

const BY_NAME = new Map<string, PageIconDef>(PAGE_ICONS.map((i) => [i.name, i]));

export type ParsedIcon =
  | { kind: 'emoji'; text: string }
  | { kind: 'daily'; day: string }
  | { kind: 'icon'; def: PageIconDef; color: string | null };

/** What a stored icon is, or null for none (or a line icon this version doesn't know). */
export function parseIcon(value: string | null | undefined): ParsedIcon | null {
  if (!value) return null;
  if (value === 'table' || value === 'database') {
    const def = BY_NAME.get(value);
    if (def) return { kind: 'icon', def, color: null };
  }
  if (value.startsWith('daily:')) {
    const raw = value.slice(6).trim();
    const day = raw.replace(/^0(?=\d)/, '') || '1';
    return { kind: 'daily', day };
  }
  if (!value.startsWith('icon:')) return { kind: 'emoji', text: value };
  const [, name, color] = value.split(':');
  const def = BY_NAME.get(name);
  return def ? { kind: 'icon', def, color: color || null } : null;
}

export const lineIcon = (name: string, color?: string | null) => (color ? `icon:${name}:${color}` : `icon:${name}`);

/** SVG inner markup for a daily-note day tile (`daily:DD`): rounded accent badge with bold day number. */
export function dailyIconInnerSvg(day: string): string {
  const safe = day.replace(/[^0-9]/g, '').slice(0, 2) || '1';
  const fs = safe.length > 1 ? '11.8' : '12.8';
  return (
    `<rect x="2.5" y="2.5" width="19" height="19" rx="5.2" fill="color-mix(in srgb, var(--accent) 13%, transparent)" stroke="color-mix(in srgb, var(--accent) 48%, transparent)" stroke-width="1.5"/>` +
    `<text x="12" y="16.3" text-anchor="middle" font-size="${fs}" font-weight="700" letter-spacing="-0.03em" font-family="var(--font-sans, system-ui, sans-serif)" fill="var(--accent)" stroke="none">${safe}</text>`
  );
}

/** The icon as text, where only text fits (calendar chips, window titles): an emoji, or nothing. */
export const iconText = (value: string | null | undefined) =>
  value && !value.startsWith('icon:') && !value.startsWith('daily:') && value !== 'table' && value !== 'database' ? value : '';

/** Colours a line icon can take (none means it follows the text). */
export type IconColor = Exclude<ColorKey, 'gray'>;
export const ICON_COLORS = PALETTE.map((c) => c.key).filter((k): k is IconColor => k !== 'gray');

/** A random line icon in a random colour, for "Add icon". */
export function randomIcon(): string {
  const pool = PAGE_ICONS.filter((i) => i.group !== 'life');
  const def = pool[Math.floor(Math.random() * pool.length)];
  return lineIcon(def.name, ICON_COLORS[Math.floor(Math.random() * ICON_COLORS.length)]);
}

/** Draws an icon into a plain element (for editor node views, outside Svelte). */
export function renderIcon(el: HTMLElement, value: string | null | undefined) {
  const parsed = parseIcon(value);
  if (parsed?.kind === 'daily') {
    el.innerHTML = `<svg class="page-glyph page-glyph-daily" viewBox="0 0 24 24" aria-hidden="true">${dailyIconInnerSvg(parsed.day)}</svg>`;
    return;
  }
  if (parsed?.kind !== 'icon') {
    el.textContent = parsed?.text ?? '';
    return;
  }
  const color = parsed.color ? `style="color:var(--c-${parsed.color})"` : '';
  el.innerHTML = `<svg class="page-glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" ${color} aria-hidden="true">${parsed.def.svg}</svg>`;
}
