<script lang="ts">
  import { paneSize } from "./lib/pane-size";
  import SplitDrop from "./lib/components/SplitDrop.svelte";
  import Logo from "./lib/components/Logo.svelte";
  import LoadingSkeleton from "./lib/components/LoadingSkeleton.svelte";
  import { clock, refreshClock } from "./lib/clock.svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount, tick, untrack } from "svelte";
  import { warnIfFolderMissing } from "./lib/data-folder";
  import { t } from "./lib/i18n";
  import { tabs } from "./lib/tabs.svelte";
  import { api } from "./lib/api";
  import { cssToRgb } from "./lib/color-math";
  import { fade, sidebarSlide } from "./lib/motion";
  import {
    shortcuts,
    toAccelerator,
    type ShortcutId,
  } from "./lib/shortcuts.svelte";
  import { prefs } from "./lib/prefs.svelte";
  import { store } from "./lib/store.svelte";
  import { stepSidebar, resetSidebarNavToView } from "./lib/sidebar-nav.svelte";
  import { savePageScroll, restorePageScroll } from "./lib/page-scroll";
  import { planner } from "./lib/planner.svelte";
  import { library } from "./lib/library.svelte";
  import { tags } from "./lib/tags.svelte";
  import { sync } from "./lib/sync.svelte";
  import "./lib/reminders.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { ui } from "./lib/ui.svelte";
  import type { Page } from "./lib/types";
  import { ALL_PAGES_DB_ID, TASKS_DB_ID, FILES_DB_ID } from "./lib/types";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import PageView from "./lib/components/PageView.svelte";
  import SearchPalette from "./lib/components/SearchPalette.svelte";
  import SettingsModal from "./lib/components/SettingsModal.svelte";
  import ShortcutsHelp from "./lib/components/ShortcutsHelp.svelte";
  import Welcome from "./lib/components/Welcome.svelte";
  import SplitPane from "./lib/components/SplitPane.svelte";
  import { split } from "./lib/split.svelte";
  import { zoomIn, zoomOut, zoomReset } from "./lib/zoom.svelte";
  import { changeLook } from "./lib/look-transition";
  import TrashModal from "./lib/components/TrashModal.svelte";
  import Menu from "./lib/components/Menu.svelte";
  import IconPicker from "./lib/components/IconPicker.svelte";
  import ConfirmDialog from "./lib/components/ConfirmDialog.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import Tooltip from "./lib/components/Tooltip.svelte";
  import FilePicker from "./lib/components/FilePicker.svelte";
  import TagPicker from "./lib/components/TagPicker.svelte";
  import DatePickerPopover from "./lib/components/DatePickerPopover.svelte";
  import HomeView from "./lib/views/HomeView.svelte";
  import TagView from "./lib/views/TagView.svelte";
  import CalendarView from "./lib/views/CalendarView.svelte";
  import EventSheet from "./lib/sheets/EventSheet.svelte";
  import ImportSheet from "./lib/sheets/ImportSheet.svelte";
  import { databases } from "./lib/databases.svelte";
  import DatabaseView from "./lib/db/DatabaseView.svelte";
  import FormulaEditor from "./lib/db/FormulaEditor.svelte";
  import NewDatabaseSheet from "./lib/db/NewDatabaseSheet.svelte";

  const win = getCurrentWindow();
  const webviewWin = getCurrentWebviewWindow();

  let page = $state<Page | null>(null);
  let words = $state(0);
  let scroller = $state<HTMLDivElement>();
  let scrolled = $state(false);
  let restoringScroll = false;
  let trayWaking = $state(false);
  let trayWakeTimer: ReturnType<typeof setTimeout> | undefined;

  function onMainScroll() {
    scrolled = (scroller?.scrollTop ?? 0) > 2;
    if (
      !restoringScroll &&
      store.currentId &&
      store.view === "page" &&
      scroller
    ) {
      savePageScroll(store.currentId, scroller.scrollTop);
    }
  }

  // Match the native window (border, shadow, resize backdrop) to the theme so
  // nothing flashes white while resizing in dark mode.
  $effect(() => {
    const dark = prefs.resolvedTheme === "dark";
    void prefs.palette;
    void prefs.customTheme.hue;
    void prefs.customTheme.tint;
    void win.setTheme(dark ? "dark" : "light").catch(() => {});
    // Read the theme's background once the new attributes are applied (the
    // body's resolved colour, which works for hex and oklch() themes alike).
    requestAnimationFrame(() => {
      const rgb =
        cssToRgb(getComputedStyle(document.body).backgroundColor) ??
        (dark ? [0, 0, 0] : [1, 1, 1]);
      const [r, g, b] = rgb.map((v) => Math.round(v * 255));
      void webviewWin.setBackgroundColor([r, g, b, 255]).catch(() => {});
    });
  });

  // The system-wide Quick Capture shortcut follows its setting and its keys.
  $effect(() => {
    const combo = shortcuts.combos("capture")[0];
    const on = prefs.globalCapture && !!combo;
    api.setCaptureShortcut(on, combo ? toAccelerator(combo) : "").catch((e) => {
      if (!on) return;
      ui.error(e);
      prefs.globalCapture = false;
    });
  });

  // Sync close-to-tray behavior and localized tray menu labels to Rust.
  $effect(() => {
    void api
      .setTraySettings(prefs.closeToTray, t("app.tray.open"), t("app.tray.quit"))
      .catch(() => {});
  });

  function openTodayForWriting() {
    ui.searchOpen = false;
    ui.settingsOpen = false;
    ui.shortcutsHelp = false;
    ui.trashOpen = false;
    ui.capture = null;
    resetSidebarNavToView("home");
    store.openDaily(clock.today);
    ui.focusEditor = true;
  }

  /** What each app-wide shortcut does (the calendar's own are in its view). */
  const ACTIONS: Partial<Record<ShortcutId, () => void>> = {
    search: () => (ui.searchOpen = !ui.searchOpen),
    newPage: () => void store.create(null),
    capture: () => openTodayForWriting(),
    sidebar: () => (prefs.sidebarOpen = !prefs.sidebarOpen),
    sidebarNext: () => stepSidebar(1),
    sidebarPrev: () => stepSidebar(-1),
    theme: () => changeLook(() => prefs.toggleTheme(), "keyboard"),
    settings: () => (ui.settingsOpen = true),
    help: () => (ui.shortcutsHelp = !ui.shortcutsHelp),
    split: () => split.toggle(),
    back: () => store.back(),
    forward: () => store.forward(),
    newTab: () => tabs.newTab(),
    closeTab: () => tabs.close(tabs.activeId),
    nextTab: () => tabs.step(1),
    prevTab: () => tabs.step(-1),
    goHome: () => {
      resetSidebarNavToView("home");
      store.go("home");
      const scrollEl = document.querySelector(".sidebar .scroll");
      if (scrollEl) scrollEl.scrollTop = 0;
    },
    goCalendar: () => {
      resetSidebarNavToView("calendar");
      store.go("calendar");
    },
    goTasks: () => {
      resetSidebarNavToView("tasks");
      window.dispatchEvent(new Event("td:flush"));
      void store.flush().then(() => databases.refreshInlineTasks());
      store.go("tasks");
    },
    goFiles: () => {
      resetSidebarNavToView("files");
      store.go("files");
    },
    goEntries: () => {
      resetSidebarNavToView("entries");
      store.go("entries");
    },
    zoomIn,
    zoomOut,
    zoomReset,
  };
  const ACTION_IDS = Object.keys(ACTIONS) as ShortcutId[];

  // Each view starts at the top (except pages which restore their scroll).
  $effect(() => {
    void store.view;
    void store.courseId;
    void store.tag;
    if (store.view !== "page" && scroller) {
      scroller.scrollTop = 0;
      scrolled = false;
    }
  });

  // Split view: hidden while the window is too narrow for two pages.
  let panesWidth = $state(0);
  let resizing = $state(false);
  /** The side being worked in, marked so it's clear where typing goes. */
  let activePane = $state<"main" | "side">("main");
  const showSplit = $derived(split.open && panesWidth >= 720);
  // While a page is dragged over the page area, the layout shows what a drop
  // would do: the page slides aside to open a slot on the right.
  const previewing = $derived(!showSplit && !!split.preview);
  const makeRoom = $derived(
    !showSplit && split.preview === "side"
      ? Math.round((panesWidth - 20) * split.ratio) + 20
      : 0,
  );

  function startResize(e: PointerEvent) {
    const divider = e.currentTarget as HTMLElement;
    const box = divider.parentElement!.getBoundingClientRect();
    divider.setPointerCapture(e.pointerId);
    resizing = true;
    const move = (ev: PointerEvent) =>
      (split.ratio = (box.right - ev.clientX) / box.width);
    const up = () => {
      resizing = false;
      divider.removeEventListener("pointermove", move);
      divider.removeEventListener("pointerup", up);
    };
    divider.addEventListener("pointermove", move);
    divider.addEventListener("pointerup", up);
  }

  /** The side pane smoothly slides/expands from the right edge. */
  function splitSlide(node: HTMLElement) {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return { duration: 0 };
    }
    const w = node.getBoundingClientRect().width;
    return {
      duration: 250,
      easing: (t: number) => 1 - (1 - t) ** 3,
      css: (t: number) =>
        `width: ${(t * w).toFixed(2)}px; min-width: 0; max-width: ${(t * w).toFixed(2)}px; overflow: hidden; opacity: ${Math.min(1, t * 2)};`,
    };
  }

  /** Saves everything that's waiting to be written. */
  const flushAll = () =>
    Promise.all([store.flush(), planner.flush(), databases.flush()]);

  // A new language (Settings) restarts the window once everything is saved:
  // the whole interface is then drawn in it from the start (lib/i18n).
  onMount(() => {
    const reload = async () => {
      window.dispatchEvent(new Event("td:flush"));
      await flushAll().catch(() => {});
      location.reload();
    };
    window.addEventListener("td:reload", reload);
    return () => window.removeEventListener("td:reload", reload);
  });

  // Only the kind: `store.current` is a new object on every edit (a title
  // keystroke, a save's new timestamp), which mustn't reload the page.
  const currentKind = $derived(store.current?.kind);
  // Sharing a page (or stopping) reloads it: its editor works differently.
  const currentRoom = $derived(store.current?.sharedRoom ?? null);
  let openDailyDraftDate: string | null = null;

  const activePage = $derived.by((): Page | null => {
    if (store.view === "daily" && store.dailyDate) {
      const existing = store.dailyByDate.get(store.dailyDate);
      if (!existing) return { ...store.draftDailyMeta(store.dailyDate), content: "" };
      if (page && page.id === existing.id) return page;
      if (openDailyDraftDate === store.dailyDate) return { ...existing, content: "" };
      return null;
    }
    if (store.view === "page" && store.currentId) {
      if (page && page.id === store.currentId) return page;
      const m = store.byId.get(store.currentId);
      if (m?.kind === "daily" && openDailyDraftDate === m.title) {
        return { ...m, content: "" };
      }
    }
    return null;
  });

  const activePageKey = $derived(
    activePage
      ? activePage.kind === "daily"
        ? `daily:${activePage.title}`
        : activePage.id
      : null,
  );

  // Load the full page (with content) whenever the selection changes.
  $effect(() => {
    const id = store.currentId;
    const draftDate = store.view === "daily" ? store.dailyDate : null;
    void currentRoom;
    // A database shows its rows, not a body.
    if (!id || currentKind === "database") {
      if (draftDate) openDailyDraftDate = draftDate;
      else openDailyDraftDate = null;
      page = null;
      return;
    }
    const nextMeta = untrack(() => store.byId.get(id));
    if (nextMeta?.kind === "daily" && openDailyDraftDate === nextMeta.title) {
      openDailyDraftDate = null;
      page = { ...nextMeta, content: "" };
      return;
    }
    openDailyDraftDate = null;
    let cancelled = false;
    restoringScroll = true;
    void (async () => {
      try {
        // Make sure the page we're leaving (or returning to) is saved first.
        await store.flush();
        const full = await api.getPage(id);
        if (cancelled) return;
        page = full;
        await tick();
        requestAnimationFrame(() => {
          if (cancelled) return;
          restorePageScroll(scroller, id);
          setTimeout(() => {
            if (cancelled) return;
            restorePageScroll(scroller, id);
            restoringScroll = false;
          }, 50);
        });
      } catch (e) {
        if (!cancelled) ui.error(e);
        restoringScroll = false;
      }
    })();
    return () => {
      cancelled = true;
      restoringScroll = false;
    };
  });

  onMount(() => {
    let unlistenClose: (() => void) | undefined;
    let unlistenCapture: (() => void) | undefined;
    let unlistenSync: (() => void) | undefined;
    let unlistenTrayHide: (() => void) | undefined;
    let unlistenTrayRestore: (() => void) | undefined;
    const onSyncApplied = async () => {
      if (!page || store.currentId !== page.id || store.saving) return;
      try {
        const full = await api.getPage(page.id);
        if (full.content !== page.content) {
          page = full;
        }
      } catch {}
    };
    const onFocusSync = () => {
      void sync.syncNow(true);
    };
    const syncTimer = window.setInterval(() => {
      if (document.visibilityState === "visible") void sync.syncNow(true);
    }, 60_000);
    window.addEventListener("td:sync-applied", onSyncApplied);
    window.addEventListener("focus", onFocusSync);

    // Reveal the themed shell on the first painted frame instead of blocking
    // behind database hydration, while LoadingSkeleton renders progress.
    let shown = false;
    const show = () => {
      if (shown) return;
      shown = true;
      void win.show().then(() => win.setFocus());
    };
    requestAnimationFrame(show);
    setTimeout(show, 60);

    void (async () => {
      try {
        // Hydrate data asynchronously while the shell is already visible.
        await Promise.all([
          store.load(),
          planner.load(),
          databases.load(),
          library.load(),
          tags.load(),
        ]);
        tabs.init();
        void warnIfFolderMissing();
        void sync.init();
      } catch (e) {
        ui.error(e);
      }
      // Minimizing or hiding suspends the webview; save everything first.
      document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "hidden") void flushAll();
      });
      // Quick Capture shortcut from anywhere: Rust shows & focuses main window first,
      // then opens Today directly with editor focus.
      unlistenCapture = await listen("td-quick-capture", () => {
        openTodayForWriting();
      }).catch(() => undefined);
      unlistenSync = await listen("td-sync-applied", () => {
        void sync.applyRemoteUpdates();
      }).catch(() => undefined);
      void listen("td-files-changed", () => {
        void library.load();
      }).catch(() => undefined);
      unlistenTrayHide = await listen("td-tray-hidden", () => {
        window.dispatchEvent(new Event("td:flush"));
        void flushAll();
      }).catch(() => undefined);
      unlistenTrayRestore = await listen("td-tray-restoring", () => {
        refreshClock();
        trayWaking = true;
        clearTimeout(trayWakeTimer);
        trayWakeTimer = setTimeout(() => {
          trayWaking = false;
        }, 320);
        void sync.syncNow(true);
      }).catch(() => undefined);
      unlistenClose = await win.onCloseRequested(async (event) => {
        window.dispatchEvent(new Event("td:flush"));
        if (prefs.closeToTray) {
          event.preventDefault();
          void flushAll();
          return;
        }
        await flushAll();
        await sync.syncNow(true);
      });
    })();
    return () => {
      window.clearInterval(syncTimer);
      clearTimeout(trayWakeTimer);
      window.removeEventListener("td:sync-applied", onSyncApplied);
      window.removeEventListener("focus", onFocusSync);
      unlistenClose?.();
      unlistenCapture?.();
      unlistenSync?.();
      unlistenTrayHide?.();
      unlistenTrayRestore?.();
    };
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    // Zoom works everywhere, the welcome screen too: that's where someone
    // who needs bigger text first does.
    const z = shortcuts.match(e, ["zoomIn", "zoomOut", "zoomReset"]);
    if (z) {
      e.preventDefault();
      ACTIONS[z]!();
      return;
    }
    // The welcome screen covers everything; the app's other shortcuts wait for it.
    if (!prefs.welcomed) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();

    // Shortcuts (Settings → Keyboard). Quick Capture's is also caught
    // system-wide when that's on; inside the app it always works.
    const action = shortcuts.match(e, ACTION_IDS);
    if (action) {
      e.preventDefault();
      ACTIONS[action]!();
    } else if (mod && key === "z" && databaseUndo(e)) {
      e.preventDefault();
      if (e.shiftKey) void databases.redo();
      else void databases.undo();
    } else if (mod && key === "y" && databaseUndo(e)) {
      e.preventDefault();
      void databases.redo();
    } else if (mod && key === "s") {
      // Everything autosaves; just flush now instead of "Save page as…".
      e.preventDefault();
      window.dispatchEvent(new Event("td:flush"));
      void flushAll();
    } else if (mod && !e.shiftKey && (key === "o" || key === "j")) {
      // Browser shortcuts (open file, downloads) that make no sense here.
      e.preventDefault();
    } else if (
      import.meta.env.PROD &&
      (e.key === "F5" || (mod && key === "r"))
    ) {
      // A reload would only interrupt typing; data is already saved.
      e.preventDefault();
    }
  }

  /** Ctrl+Z belongs to databases when focus is in one (not in a text box)
   * or nowhere in particular on a database page. */
  function databaseUndo(e: KeyboardEvent): boolean {
    const el = e.target as HTMLElement;
    if (
      el.closest(
        'input, textarea, [contenteditable="true"], [contenteditable="plaintext-only"]',
      )
    )
      return false;
    if (ui.anyModalOpen) return false;
    return (
      !!el.closest(".dbv") ||
      (el === document.body && store.current?.kind === "database")
    );
  }

  // Mouse back/forward buttons.
  function onMouseUp(e: MouseEvent) {
    if (e.button === 3) {
      e.preventDefault();
      store.back();
    } else if (e.button === 4) {
      e.preventDefault();
      store.forward();
    }
  }

  // Files dropped where nothing else takes them go to the library, instead
  // of the webview navigating away to show the file.
  const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
  function onDragOver(e: DragEvent) {
    if (hasFiles(e) && !e.defaultPrevented) e.preventDefault();
  }
  async function onDrop(e: DragEvent) {
    if (!hasFiles(e) || e.defaultPrevented) return;
    e.preventDefault();
    const added = await library.add(Array.from(e.dataTransfer?.files ?? []));
    if (added.length) {
      ui.toast(
        t("app.filesAdded", { count: added.length, name: added[0].name }),
        {
          label: t("common.actions.show"),
          run: () =>
            added.length === 1
              ? library.open(added[0].id)
              : store.go("files"),
        },
      );
    }
  }

  // Only editable areas get the native context menu (spelling, copy/paste).
  function onContextMenu(e: MouseEvent) {
    const el = e.target as HTMLElement;
    if (
      el.closest(
        'input, textarea, [contenteditable="true"], [contenteditable="plaintext-only"]',
      )
    )
      return;
    e.preventDefault();
  }
</script>

<svelte:window
  onkeydown={onKeydown}
  onmouseup={onMouseUp}
  oncontextmenu={onContextMenu}
  ondragover={onDragOver}
  ondrop={onDrop}
/>

<div class="app">
  {#if prefs.sidebarOpen}
    <div
      class="sidebar-slot"
      in:sidebarSlide={{ duration: 280 }}
      out:sidebarSlide={{ duration: 220 }}
    >
      <Sidebar />
    </div>
  {/if}
  <main class="main">
    <TitleBar {words} {scrolled} />
    <div
      class="panes"
      style:padding-right={makeRoom ? `${makeRoom}px` : null}
      bind:clientWidth={panesWidth}
    >
      {#if !store.loaded || trayWaking}
        <LoadingSkeleton waking />
      {/if}
      <!-- Clicking or focusing a side marks it as the one in use (not an action). -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="scroller"
        class:active={showSplit && activePane === "main"}
        class:targeted={split.preview === "main"}
        onfocusin={() => (activePane = "main")}
        onpointerdown={() => (activePane = "main")}
        data-nav={store.navDirection}
        bind:this={scroller}
        use:paneSize
        onscroll={onMainScroll}
      >
        {#if !store.loaded}
          <LoadingSkeleton />
        {:else if store.view === "home"}
          {#if planner.loaded && library.loaded}
            <HomeView />
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if store.view === "tag" && store.tag}
          {#key store.tag}<TagView name={store.tag} />{/key}
        {:else if store.view === "calendar"}
          {#if planner.loaded}
            <CalendarView />
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if store.view === "tasks" || (store.view === "page" && store.currentId === TASKS_DB_ID)}
          {#if databases.loaded}
            <DatabaseView id={TASKS_DB_ID} />
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if store.view === "files" || (store.view === "page" && store.currentId === FILES_DB_ID)}
          {#if databases.loaded && library.loaded}
            <DatabaseView id={FILES_DB_ID} />
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if store.view === "entries"}
          {#if databases.loaded}
            <DatabaseView id={ALL_PAGES_DB_ID} />
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if store.view === "page" && store.current?.kind === "database"}
          {#if databases.loaded}
            {#key store.currentId}<DatabaseView id={store.current.id} />{/key}
          {:else}
            <LoadingSkeleton compact />
          {/if}
        {:else if activePage}
          {#key activePageKey}
            <PageView page={activePage} onstats={(w) => (words = w)} />
          {/key}
        {:else if store.currentId}
          <LoadingSkeleton compact />
        {:else if store.loaded && !store.currentId}
          <div class="empty">
            <Logo size={48} class="empty-logo" />
            <h2>{t("app.empty.title")}</h2>
            <p>{t("app.empty.body")}</p>
            <button class="btn primary" onclick={() => void store.create(null)}>
              <Icon name="plus" size={15} stroke={2.2} />
              {t("app.empty.newPage")}
            </button>
          </div>
        {/if}
      </div>
      {#if showSplit}
        <!-- A focusable separator is a resize control (arrow keys move it). -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="divider"
          class:dragging={resizing}
          role="separator"
          aria-orientation="vertical"
          aria-label={t("app.resizeSplit")}
          aria-valuenow={Math.round((1 - split.ratio) * 100)}
          tabindex="0"
          onpointerdown={startResize}
          ondblclick={() => (split.ratio = 0.5)}
          onkeydown={(e) => {
            if (e.key === "ArrowLeft") split.ratio += 0.02;
            else if (e.key === "ArrowRight") split.ratio -= 0.02;
          }}
          transition:fade={{ duration: 150 }}
        >
          <span class="grip"></span>
        </div>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="side"
          class:active={activePane === "side"}
          class:targeted={split.preview === "side"}
          onfocusin={() => (activePane = "side")}
          onpointerdown={() => (activePane = "side")}
          style:width="{split.ratio * 100}%"
          transition:splitSlide
        >
          <SplitPane />
        </div>
      {/if}
      <SplitDrop tiled={showSplit} narrow={panesWidth < 720} />
    </div>
  </main>
</div>

{#if !prefs.welcomed}<Welcome />{/if}
{#if ui.searchOpen}<SearchPalette />{/if}
{#if ui.settingsOpen}<SettingsModal />{/if}
{#if ui.shortcutsHelp}<ShortcutsHelp />{/if}
{#if ui.trashOpen}<TrashModal />{/if}
{#if ui.menu}
  {#key ui.menu}<Menu menu={ui.menu} />{/key}
{/if}
{#if ui.iconPicker}
  {#key ui.iconPicker}<IconPicker picker={ui.iconPicker} />{/key}
{/if}
{#if ui.eventSheet}
  {#key ui.eventSheet}<EventSheet sheet={ui.eventSheet} />{/key}
{/if}
{#if ui.newDatabase}<NewDatabaseSheet
    parentId={ui.newDatabase.parentId}
    onCreated={ui.newDatabase.onCreated}
  />{/if}
{#if ui.formula}
  {@const f = ui.formula}
  {@const fp = databases.prop(f.dbId, f.propId)}
  {#if fp}<FormulaEditor
      dbId={f.dbId}
      prop={fp}
      onclose={() => (ui.formula = null)}
    />{/if}
{/if}
{#if ui.importSheet}
  {#key ui.importSheet}<ImportSheet
      name={ui.importSheet.name}
      items={ui.importSheet.items}
    />{/key}
{/if}
{#if ui.tagPicker}
  {#key ui.tagPicker}<TagPicker picker={ui.tagPicker} />{/key}
{/if}
{#if ui.datePicker}
  {#key ui.datePicker}<DatePickerPopover picker={ui.datePicker} />{/key}
{/if}
{#if ui.filePicker}
  {#key ui.filePicker}<FilePicker picker={ui.filePicker} />{/key}
{/if}
{#if ui.confirmState}<ConfirmDialog dialog={ui.confirmState} />{/if}
<Toasts />
<Tooltip />

<style>
  .app {
    display: flex;
    height: 100vh;
    overflow: hidden;
  }
  /* A page or view arriving: it fades in and settles, rising for a new
     place, or drifting in from the side it came from on Back and Forward.
     "backwards" fill only: no transform lingers once it has arrived (which
     would misplace fixed-position menus inside it). */
  .scroller > :global(*) {
    animation: route-in 280ms var(--ease-out) backwards;
  }
  .scroller[data-nav="back"] > :global(*) {
    animation-name: route-back;
  }
  .scroller[data-nav="forward"] > :global(*) {
    animation-name: route-forward;
  }
  .scroller[data-nav="tab"] > :global(*) {
    animation: route-tab 160ms var(--ease-out) backwards;
  }
  @keyframes route-tab {
    from {
      opacity: 0;
    }
  }
  @keyframes route-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @keyframes route-back {
    from {
      opacity: 0;
      transform: translateX(-12px);
    }
  }
  @keyframes route-forward {
    from {
      opacity: 0;
      transform: translateX(12px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .scroller > :global(*) {
      animation: none;
    }
  }
  /* While sliding (only then), the slot clips the panel and the panel
     rides the edge; at rest the resize handle may reach past it. */
  .sidebar-slot {
    flex: none;
    display: flex;
    height: 100%;
  }
  .sidebar-slot > :global(.sidebar) {
    transform: translateX(var(--slide, 0px));
    opacity: var(--slide-fade, 1);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .scroller {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-gutter: stable;
  }
  .panes {
    position: relative;
  }
  .side {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow: hidden;
    background: var(--bg);
    border-left: 1px solid var(--separator);
  }
  .side > :global(.pane) {
    flex: 1;
  }
  /* The card a drop would replace eases back a little. */
  .scroller.targeted,
  .side.targeted {
    transform: scale(0.985);
  }
  /* The gap is the divider: grab anywhere in it; a handle shows on hover. */
  .divider {
    position: relative;
    flex: none;
    width: 8px;
    margin-left: -4px;
    margin-right: -4px;
    z-index: 2;
    cursor: col-resize;
    outline: none;
  }
  .grip {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 4px;
    height: 36px;
    border-radius: 2px;
    background: var(--hairline);
    transform: translate(-50%, -50%);
    transition:
      background-color var(--dur-fast) var(--ease),
      height var(--dur-fast) var(--ease);
    pointer-events: none;
  }
  .divider:hover .grip,
  .divider:focus-visible .grip,
  .divider.dragging .grip {
    height: 56px;
    background: var(--accent);
  }
  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 0 32px 12vh;
    text-align: center;
  }
  .empty :global(.empty-logo) {
    margin-bottom: 20px;
  }
  .empty h2 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: var(--fw-650);
    letter-spacing: -0.018em;
  }
  .empty p {
    margin: 0 0 22px;
    max-width: 300px;
    font-size: var(--fs-callout);
    line-height: 1.5;
    color: var(--text-2);
    text-wrap: balance;
  }
</style>
