/**
 * Updates from GitHub releases (`keeojxexod/samata`).
 * Checks a few seconds after launch and periodically while open; when
 * auto-update is enabled, new installers are downloaded in the background
 * and applied on confirmation (or manually from Settings).
 */

import { listen } from '@tauri-apps/api/event';
import { api } from './api';
import { databases } from './databases.svelte';
import { t } from './i18n';
import { planner } from './planner.svelte';
import { prefs } from './prefs.svelte';
import { store } from './store.svelte';
import type { UpdateInfo } from './types';
import { ui } from './ui.svelte';

const IS_NATIVE = () => '__TAURI_INTERNALS__' in window && !(window as any).__TD_MOCK__;

const FIRST_CHECK = 6_000;
const EVERY = 4 * 60 * 60_000;

class Updates {
  /** A newer release on GitHub (`keeojxexod/samata`), once found. */
  available = $state<UpdateInfo | null>(null);
  /** Local installer path once downloaded. */
  readyPath = $state<string | null>(null);
  checking = $state(false);
  /** 0–1 while downloading, or null. */
  progress = $state<number | null>(null);
  #started = false;

  /** Looks for a newer version; `quiet` says nothing unless one is found. */
  async check(quiet = true) {
    if (!IS_NATIVE() && !(window as any).__mockUpdate) {
      if (!quiet) ui.toast(t('app.updates.browserOnly'));
      return;
    }
    if (this.checking || this.progress !== null) return;
    this.checking = true;
    try {
      const found = await api.checkUpdate();
      if (found) {
        const isNewOffer = this.available?.version !== found.version;
        this.available = found;
        if (isNewOffer) this.readyPath = null;
        if (prefs.autoUpdate && IS_NATIVE() && !this.readyPath) {
          await this.download(true);
        } else {
          ui.toast(
            t('app.updates.ready', { version: found.version }),
            { label: t('app.updates.install'), run: () => void this.install() },
            20_000,
          );
        }
      } else if (!quiet) {
        ui.toast(t('app.updates.upToDate'));
      }
    } catch (e) {
      // Offline, rate-limited, or GitHub unreachable: only surface on manual check.
      if (!quiet) ui.error(e);
    } finally {
      this.checking = false;
    }
  }

  /** Downloads the available update installer with progress tracking. */
  async download(notifyWhenReady = false): Promise<string | null> {
    const update = this.available;
    if (!update || this.progress !== null) return this.readyPath;
    if (this.readyPath) return this.readyPath;

    let unlisten: (() => void) | undefined;
    try {
      this.progress = 0;
      unlisten = await listen<{ done: number; total: number | null }>('td-update-progress', (ev) => {
        const { done, total } = ev.payload;
        this.progress = total && total > 0 ? Math.min(1, done / total) : 0;
      }).catch(() => undefined);

      const path = await api.downloadUpdate(update.version, update.url, update.assetName, update.size);
      this.readyPath = path;
      this.progress = null;

      if (notifyWhenReady) {
        ui.toast(
          t('app.updates.ready', { version: update.version }),
          { label: t('app.updates.install'), run: () => void this.install() },
          25_000,
        );
      }
      return path;
    } catch (e) {
      this.progress = null;
      if (notifyWhenReady) {
        ui.toast(
          t('app.updates.ready', { version: update.version }),
          { label: t('app.updates.install'), run: () => void this.install() },
          20_000,
        );
      } else {
        ui.error(e);
      }
      return null;
    } finally {
      unlisten?.();
    }
  }

  /** Saves everything, downloads if needed, runs the installer, and restarts into the new version. */
  async install() {
    const update = this.available;
    if (!update || this.progress !== null) return;
    try {
      window.dispatchEvent(new Event('td:flush'));
      await Promise.all([store.flush(), planner.flush(), databases.flush()]);
      const path = this.readyPath ?? (await this.download(false));
      if (!path) return;
      await api.installDownloadedUpdate(path);
    } catch (e) {
      this.progress = null;
      ui.error(e);
    }
  }

  start() {
    if (this.#started) return;
    this.#started = true;
    if (IS_NATIVE() && import.meta.env.PROD) {
      setTimeout(() => void this.check(true), FIRST_CHECK);
      setInterval(() => void this.check(true), EVERY);
    }
  }
}

export const updates = new Updates();
updates.start();
