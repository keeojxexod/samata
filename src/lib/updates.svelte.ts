/**
 * Updates disabled - local only mode.
 */

import { t } from './i18n';
import { ui } from './ui.svelte';

class Updates {
  available = $state<null>(null);
  checking = $state(false);
  progress = $state<number | null>(null);

  async check(quiet = true) {
    if (!quiet) {
      ui.toast(t('app.updates.upToDate'));
    }
  }

  async install() {}

  start() {}
}

export const updates = new Updates();
