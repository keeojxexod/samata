/**
 * Flashcards disabled.
 */

import type { Deck } from './types';

export type { Deck };

class Cards {
  loaded = $state(true);
  decks = $derived<Deck[]>([]);
  dueCount = $derived(0);
  total = $derived(0);

  async load() {
    this.loaded = true;
  }

  deck(_pageId: string): Deck | undefined {
    return undefined;
  }

  async study(_pageIds: string[], _title: string, _opts?: any) {}
}

export const cards = new Cards();
