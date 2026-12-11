import { open } from '@tauri-apps/plugin-dialog';
import { listen } from '@tauri-apps/api/event';
import { api } from './api';
import { databases } from './databases.svelte';
import { store } from './store.svelte';
import { tags } from './tags.svelte';
import { ui } from './ui.svelte';
import type { SyncStatus } from './types';

class SyncManager {
  status = $state<SyncStatus | null>(null);
  syncing = $state(false);
  lastError = $state<string | null>(null);
  lastResult = $state<{ pushed: number; pulled: number } | null>(null);

  async refreshStatus() {
    try {
      this.status = await api.syncStatus();
    } catch {
      // Ignore in browser preview or early boot.
    }
  }

  async init() {
    try {
      await listen('td-sync-applied', async () => {
        await this.applyRemoteUpdates();
      });
    } catch {
      // Ignore outside Tauri or in preview/mock mode.
    }
    await this.refreshStatus();
    if (this.status?.mode && this.status.mode !== 'none') {
      await this.syncNow(true, false);
    }
  }

  async chooseFolder() {
    let dir: string | string[] | null;
    try {
      dir = await open({ directory: true, title: 'Выберите папку синхронизации' });
    } catch (e) {
      ui.error(e);
      return;
    }
    if (typeof dir !== 'string' || !dir) return;
    await this.#run(false, () => api.syncSetFolder(dir));
  }

  async disconnect() {
    this.lastResult = null;
    await this.#run(false, () => api.syncSetFolder(null));
  }

  async syncNow(quiet = false, full = !quiet) {
    if ((!this.status?.mode || this.status.mode === 'none') && !quiet) {
      await this.refreshStatus();
    }
    if (quiet && (!this.status?.mode || this.status.mode === 'none')) return;
    await this.#run(quiet, () => api.syncNow(full));
  }

  async setWebdav(url: string | null, username: string | null, password: string | null) {
    await this.#run(false, () => api.syncSetWebdav(url, username, password));
  }

  async applyRemoteUpdates() {
    await Promise.all([
      store.refresh(),
      databases.load(),
      databases.reloadRows(),
      databases.loadLinks(),
      tags.load(),
      this.refreshStatus(),
    ]);
    window.dispatchEvent(new CustomEvent('td:refresh-links'));
    window.dispatchEvent(new CustomEvent('td:sync-applied'));
  }

  async #run(quiet: boolean, fn: () => Promise<SyncStatus>) {
    if (this.syncing) return;
    this.syncing = true;
    this.lastError = null;
    try {
      if (!quiet) {
        window.dispatchEvent(new Event('td:flush'));
        await Promise.all([store.flush(), databases.flush()]);
      }
      const res = await fn();
      this.status = res;
      if (res.pushed > 0 || res.pulled > 0) {
        this.lastResult = { pushed: res.pushed, pulled: res.pulled };
      } else if (!quiet) {
        this.lastResult = { pushed: 0, pulled: 0 };
      }
      if (res.pulled > 0) {
        await this.applyRemoteUpdates();
      }
    } catch (e) {
      this.lastError = e instanceof Error ? e.message : String(e);
      if (!quiet) ui.error(e);
    } finally {
      this.syncing = false;
    }
  }
}

export const sync = new SyncManager();

