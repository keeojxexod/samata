/**
 * Friends disabled - local only mode.
 */

import type { Friend } from './cloud';

export const nameOf = (f: Friend) => f?.profile?.displayName || `@${f?.profile?.username ?? '?'}`;
export function announce(_title: string, _body = '', _action?: { label: string; run: () => void }) {}

class Friends {
  list = $state<Friend[]>([]);
  loaded = $state(true);

  async init() {
    this.loaded = true;
  }

  async sendRequest(_username: string) {}
  async acceptRequest(_id: string) {}
  async rejectRequest(_id: string) {}
  async cancelRequest(_id: string) {}
  async removeFriend(_id: string) {}
}

export const friends = new Friends();
