/**
 * Account disabled - local only mode.
 */

import { t } from './i18n';

class Account {
  user = $state<null>(null);
  profile = $state<null>(null);
  ready = $state(true);
  waiting = $state<null>(null);
  beforeSignOut: (() => Promise<void>)[] = [];

  get signedIn(): boolean {
    return false;
  }

  get needsUsername(): boolean {
    return false;
  }

  get name(): string {
    return t('social.account.you');
  }

  async init() {
    this.ready = true;
  }

  async setUsername(_username: string) {}

  async setDisplayName(_displayName: string) {}

  async signIn(_provider: any) {}

  async signOut() {}
}

export const account = new Account();
