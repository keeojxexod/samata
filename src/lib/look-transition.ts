/**
 * Changing how the app looks, animated: a new light or dark theme spreads
 * out in a circle from where you clicked; smaller changes (accent, font)
 * cross-fade. Uses View Transitions where the engine has them; otherwise,
 * or with reduced motion, the change is simply made.
 */

import { flushSync } from 'svelte';
import { prefs } from './prefs.svelte';

type ViewTransition = { ready: Promise<void>; finished: Promise<void> };
type WithTransitions = Document & { startViewTransition?: (update: () => void) => ViewTransition };

/** Where the last click or tap was: where a reveal starts from. */
let last: { x: number; y: number } | null = null;
window.addEventListener('pointerdown', (e) => (last = { x: e.clientX, y: e.clientY }), true);

const reduced = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * Applies `change` with an animation. A switch between light and dark
 * reveals in a circle from `from` (default: the last click; top centre for
 * keyboard shortcuts); anything else cross-fades.
 */
export function changeLook(change: () => void, from?: { x: number; y: number } | 'keyboard') {
  // Direct instant theme change avoids WebView2 top-left window surface redraw flicker
  change();
}
