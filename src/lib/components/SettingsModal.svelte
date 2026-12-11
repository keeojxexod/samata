<script lang="ts">
  import { MOD, isMac } from '../platform';
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Swatches from '../ui/Swatches.svelte';
  import Switch from '../ui/Switch.svelte';
  import ColorWheel from '../ui/ColorWheel.svelte';
  import ShortcutsEditor from './ShortcutsEditor.svelte';
  import { oklchHex, parseHex, rgbToOklch } from '../color-math';
  import { shortcuts } from '../shortcuts.svelte';
  import { api } from '../api';
  import { ACCENTS, PALETTE, PALETTES, colorVar, nextColor, type Accent } from '../colors';
  import { planner } from '../planner.svelte';
  import { prefs, type Font, type TextSize, type RemindAssignments, type RemindEvents, type Theme, type WeekStart } from '../prefs.svelte';
  import { importCalendar } from '../ics-import.svelte';
  import { exportWorkspace } from '../export-workspace';
  import { account } from '../account.svelte';
  import Avatar from './Avatar.svelte';
  import { chooseDataFolder, useDefaultDataFolder } from '../data-folder';
  import { SIDEBAR_ITEMS, setShownInSidebar, shownInSidebar, type SidebarItem } from '../sidebar-items';
  import { changeLook } from '../look-transition';
  import { ui } from '../ui.svelte';
  import { updates } from '../updates.svelte';
  import { sync } from '../sync.svelte';
  import { MAX_ZOOM, MIN_ZOOM, zoomIn, zoomLabel, zoomOut, zoomReset } from '../zoom.svelte';
  import { formatBytes } from '../time';
  import { LANGUAGES, i18n, t, type MessageKey, type PluralKey } from '../i18n';
  import { fmt } from '../i18n/format';
  import Rich from '../i18n/Rich.svelte';
  import type { DataInfo } from '../types';

  let info = $state<DataInfo | null>(null);

  type SectionId =
    | 'you'
    | 'app'
    | 'appearance'
    | 'sidebar'
    | 'writing'
    | 'capture'
    | 'reminders'
    | 'storage'
    | 'sync'
    | 'keyboard';

  const sections: { id: SectionId; icon: string; label: string }[] = [
    { id: 'you', icon: 'user', label: t('settings.you.title') },
    { id: 'app', icon: 'sliders', label: t('settings.app.title') },
    { id: 'appearance', icon: 'palette', label: t('settings.appearance.title') },
    { id: 'sidebar', icon: 'sidebar-left', label: t('settings.sidebar.title') },
    { id: 'writing', icon: 'pencil', label: t('settings.writing.title') },
    { id: 'capture', icon: 'bolt', label: t('settings.capture.title') },
    { id: 'reminders', icon: 'bell', label: t('settings.reminders.title') },
    { id: 'storage', icon: 'database', label: t('settings.storage.title') },
    { id: 'sync', icon: 'repeat', label: 'Синхронизация' },
    { id: 'about', icon: 'info', label: 'О программе' },
  ];

  let activeSection = $state<SectionId>('you');
  let scrollEl = $state<HTMLElement | null>(null);
  let jumpingUntil = 0;

  let syncModeTab = $state<'folder' | 'webdav'>('folder');
  let syncTabInitialized = false;
  let webdavUrl = $state('');
  let webdavUsername = $state('');
  let webdavPassword = $state('');

  $effect(() => {
    const st = sync.status;
    if (!st) return;
    if (!syncTabInitialized) {
      syncTabInitialized = true;
      if (st.mode === 'webdav') syncModeTab = 'webdav';
      else if (st.mode === 'folder') syncModeTab = 'folder';
    }
    if (!webdavUrl && st.webdavUrl) webdavUrl = st.webdavUrl;
    if (!webdavUsername && st.webdavUsername) webdavUsername = st.webdavUsername;
  });

  function sectionOffsetTop(id: SectionId): number | null {
    if (!scrollEl) return null;
    const el = document.getElementById(`settings-${id}`);
    if (!el) return null;
    return el.getBoundingClientRect().top - scrollEl.getBoundingClientRect().top + scrollEl.scrollTop;
  }

  function jumpTo(id: SectionId, behavior: ScrollBehavior = 'smooth') {
    activeSection = id;
    jumpingUntil = behavior === 'smooth' ? Date.now() + 450 : 0;
    const top = sectionOffsetTop(id);
    if (top !== null && scrollEl) {
      scrollEl.scrollTo({ top: Math.max(0, top - 16), behavior });
    }
  }

  function onSettingsScroll() {
    if (!scrollEl || Date.now() < jumpingUntil) return;
    const { scrollTop, clientHeight, scrollHeight } = scrollEl;
    if (scrollTop + clientHeight >= scrollHeight - 20) {
      activeSection = sections[sections.length - 1].id;
      return;
    }
    const containerTop = scrollEl.getBoundingClientRect().top;
    let current: SectionId = sections[0].id;
    for (const sec of sections) {
      const el = document.getElementById(`settings-${sec.id}`);
      if (!el) continue;
      if (el.getBoundingClientRect().top - containerTop <= 72) {
        current = sec.id;
      }
    }
    activeSection = current;
  }

  /** A new language takes a restart of the window: App saves everything, then reloads. */
  function chooseLanguage(next: string) {
    if (next === i18n.choice || !i18n.choose(next)) return;
    window.dispatchEvent(new Event('td:reload'));
  }

  onMount(() => {
    void sync.refreshStatus();
    api.dataInfo().then((d) => (info = d), ui.error);
    if (ui.settingsSection) {
      const target = sections.find((s) => s.id === ui.settingsSection)?.id;
      ui.settingsSection = null;
      if (target) {
        requestAnimationFrame(() => jumpTo(target, 'auto'));
      }
    }
    // Settings is the most expensive screen to draw. Chromium keeps those
    // graphics around for minutes; let it go as soon as Settings closes.
    return () => void api.trimMemory().catch(() => {});
  });

  const themes: { value: Theme; label: string; icon: string }[] = [
    { value: 'light', label: t('settings.appearance.themes.light'), icon: 'sun' },
    { value: 'dark', label: t('settings.appearance.themes.dark'), icon: 'moon' },
    { value: 'system', label: t('settings.appearance.themes.auto'), icon: 'monitor' },
  ];
  const fonts: { value: Font; label: string }[] = [
    { value: 'sans', label: t('settings.appearance.fonts.sans') },
    { value: 'serif', label: t('settings.appearance.fonts.serif') },
    { value: 'mono', label: t('settings.appearance.fonts.mono') },
  ];
  const textSizes: { value: TextSize; label: string }[] = [
    { value: 'small', label: t('settings.appearance.textSizes.small') },
    { value: 'default', label: t('settings.appearance.textSizes.default') },
    { value: 'large', label: t('settings.appearance.textSizes.large') },
    { value: 'xlarge', label: t('settings.appearance.textSizes.xlarge') },
  ];
  const weekdays = fmt.weekdayNames('long');
  const weekStarts: { value: WeekStart; label: string }[] = [
    { value: 0, label: weekdays[0] },
    { value: 1, label: weekdays[1] },
  ];
  const remindAssignments: { value: RemindAssignments; label: string }[] = [
    { value: 'off', label: t('settings.reminders.assignmentsOff') },
    { value: 'evening', label: t('settings.reminders.eveningBefore') },
    { value: 'morning', label: t('settings.reminders.thatMorning') },
  ];
  const remindEvents: { value: RemindEvents; label: string }[] = [
    { value: 0, label: t('settings.reminders.eventsOff') },
    { value: 5, label: t('settings.reminders.minutes', { count: 5 }) },
    { value: 10, label: t('settings.reminders.minutes', { count: 10 }) },
    { value: 15, label: t('settings.reminders.minutes', { count: 15 }) },
    { value: 30, label: t('settings.reminders.minutes', { count: 30 }) },
  ];

  /** Each sidebar item's switch, by its key (sidebar-items.ts): a new item needs its sentence here. */
  const SHOW_IN_SIDEBAR = {
    tasks: 'settings.sidebar.show.tasks',
    files: 'settings.sidebar.show.files',
    entries: 'settings.sidebar.show.entries',
    favorites: 'settings.sidebar.show.favorites',
    databases: 'settings.sidebar.show.databases',
  } as const satisfies Partial<Record<SidebarItem, MessageKey>>;

  /** The wheel's rim is this much chroma (as vivid as sRGB gets for most hues). */
  const MAX_CHROMA = 0.3;
  const customAccentHex = $derived(oklchHex(prefs.customAccent.lightness, prefs.customAccent.chroma, prefs.customAccent.hue));
  const accentLabel = $derived(
    prefs.accent === 'custom'
      ? t('settings.appearance.customAccent', { hex: customAccentHex.toUpperCase() })
      : (ACCENTS.find((a) => a.key === prefs.accent)?.label ?? ACCENTS[0].label),
  );
  let hexDraft = $state('');
  $effect(() => {
    hexDraft = customAccentHex.toUpperCase();
  });

  function setAccentHex(raw: string) {
    const rgb = parseHex(raw);
    if (!rgb) {
      hexDraft = customAccentHex.toUpperCase();
      return;
    }
    const { l, c, h } = rgbToOklch(rgb);
    prefs.customAccent = { hue: c < 0.01 ? prefs.customAccent.hue : h, chroma: Math.min(MAX_CHROMA, c), lightness: l };
  }

  /** The custom theme's sidebar, page and text, for its preview tile and the wheel's knob. */
  const customTheme = $derived.by(() => {
    const { hue: h, tint } = prefs.customTheme;
    return prefs.resolvedTheme === 'dark'
      ? { bg: oklchHex(0.17, 0.028 * tint, h), side: oklchHex(0.2, 0.032 * tint, h), ink: oklchHex(0.95, 0.018 * tint, h), knob: oklchHex(0.5, 0.12 * tint, h) }
      : { bg: oklchHex(0.982, 0.028 * tint, h), side: oklchHex(0.952, 0.042 * tint, h), ink: oklchHex(0.25, 0.045 * tint, h), knob: oklchHex(0.8, 0.12 * tint, h) };
  });

  /** Starting points for a custom theme. */
  const themeIdeas = [
    { label: t('settings.appearance.themeIdeas.ocean'), hue: 235, tint: 0.7 },
    { label: t('settings.appearance.themeIdeas.forest'), hue: 150, tint: 0.6 },
    { label: t('settings.appearance.themeIdeas.sand'), hue: 75, tint: 0.65 },
    { label: t('settings.appearance.themeIdeas.blush'), hue: 15, tint: 0.55 },
    { label: t('settings.appearance.themeIdeas.lavender'), hue: 295, tint: 0.65 },
    { label: t('settings.appearance.themeIdeas.mint'), hue: 175, tint: 0.5 },
  ];

  async function copyPath() {
    if (!info) return;
    try {
      await navigator.clipboard.writeText(info.dataDir);
      ui.toast(t('settings.storage.pathCopied'));
    } catch (e) {
      ui.error(e);
    }
  }

  /** How many of each there are: a big number with its word under it (the message's <num> and <noun>). */
  const stats = $derived<{ n: number; key: PluralKey }[]>(
    info
      ? [
          { n: info.pageCount, key: 'settings.storage.pages' },
          { n: info.eventCount, key: 'settings.storage.events' },
          { n: info.fileCount, key: 'settings.storage.files' },
        ]
      : [],
  );

  /** The account's username as a handle, and its email, as far as there are any. */
  const accountLine = $derived.by(() => {
    const username = account.profile?.username;
    const email = account.user?.email;
    if (username) return email ? t('settings.account.usernameEmail', { username, email }) : t('settings.account.username', { username });
    return email ? t('settings.account.noUsernameEmail', { email }) : t('settings.account.noUsername');
  });
</script>

<Modal onclose={() => (ui.settingsOpen = false)} width={840} label={t('common.views.settings')}>
  <header class="modal-head">
    <h2>{t('common.views.settings')}</h2>
    <button class="icon-btn" onclick={() => (ui.settingsOpen = false)} aria-label={t('common.actions.close')}><Icon name="x" /></button>
  </header>

  <div class="settings-shell">
    <nav class="settings-nav" aria-label={t('common.views.settings')}>
      <div class="settings-nav-list">
        {#each sections as sec (sec.id)}
          <button
            type="button"
            class="settings-nav-item"
            class:active={activeSection === sec.id}
            onclick={() => jumpTo(sec.id)}
          >
            <Icon name={sec.icon} size={15} stroke={1.8} />
            <span>{sec.label}</span>
          </button>
        {/each}
      </div>
    </nav>

    <div class="modal-body settings-scroll fade" bind:this={scrollEl} onscroll={onSettingsScroll}>
      <h3 class="group-title with-icon" id="settings-you"><Icon name="user" size={15} /> {t('settings.you.title')}</h3>
      <div class="group">
        <div class="group-row">
          <div class="row-label">
            {t('settings.you.name')}
            <small>{t('settings.you.nameHint')}</small>
          </div>
          <input
            class="field name-field"
            value={prefs.name}
            placeholder={t('settings.you.yourName')}
            maxlength="40"
            spellcheck="false"
            aria-label={t('settings.you.yourName')}
            onchange={(e) => (prefs.name = e.currentTarget.value.trim())}
            onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
          />
        </div>
      </div>

      <h3 class="group-title with-icon" id="settings-app"><Icon name="sliders" size={15} /> {t('settings.app.title')}</h3>
      <div class="group">
        <div class="group-row">
          <div class="row-label">
            {t('settings.app.closeToTray')}
            <small>{t('settings.app.closeToTrayHint')}</small>
          </div>
          <Switch
            on={prefs.closeToTray}
            label={t('settings.app.closeToTray')}
            onchange={() => (prefs.closeToTray = !prefs.closeToTray)}
          />
        </div>
        <div class="group-row">
          <div class="row-label">
            {t('settings.app.autoUpdate')}
            <small>{t('settings.app.autoUpdateHint')}</small>
          </div>
          <Switch
            on={prefs.autoUpdate}
            label={t('settings.app.autoUpdate')}
            onchange={() => (prefs.autoUpdate = !prefs.autoUpdate)}
          />
        </div>
        <div class="group-row">
          <div class="row-label">
            {t('settings.app.updates')}
            <small>
              {#if updates.progress !== null}
                {updates.progress
                  ? t('settings.about.updatingPercent', { percent: fmt.number(Math.round(updates.progress * 100) / 100, { style: 'percent' }) })
                  : t('settings.about.updating')}
              {:else if updates.available}
                {t('settings.app.readyLabel', { version: updates.available.version })}
              {:else}
                {t('settings.app.versionLabel', { version: info?.version ?? '3.0.4' })}
              {/if}
            </small>
          </div>
          {#if updates.available}
            <button
              class="btn small raised"
              disabled={updates.progress !== null}
              onclick={() => void updates.install()}
            >
              {updates.readyPath ? t('app.updates.installRestart') : t('settings.about.install', { version: updates.available.version })}
            </button>
          {:else}
            <button
              class="btn small raised"
              disabled={updates.checking || updates.progress !== null}
              onclick={() => void updates.check(false)}
            >
              {updates.checking ? t('settings.about.checking') : t('settings.about.check')}
            </button>
          {/if}
        </div>
      </div>

      <h3 class="group-title with-icon" id="settings-appearance"><Icon name="palette" size={15} /> {t('settings.appearance.title')}</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">{t('settings.appearance.theme')}</div>
        <Segmented options={themes} value={prefs.theme} onchange={(v) => changeLook(() => (prefs.theme = v))} label={t('settings.appearance.theme')} />
      </div>
      <div class="group-row stack">
        <div class="row-label">
          {t('settings.appearance.colorTheme')}
          <small>{t('settings.appearance.colorThemeHint')}</small>
        </div>
        <div class="palettes" role="radiogroup" aria-label={t('settings.appearance.colorTheme')}>
          {#each PALETTES as p (p.key)}
            {@const [bg, side, ink] = prefs.resolvedTheme === 'dark' ? p.dark : p.light}
            <button class="palette" class:on={prefs.palette === p.key} role="radio" aria-checked={prefs.palette === p.key} onclick={() => (prefs.palette = p.key)}>
              <span class="mini" style:--bg={bg} style:--side={side} style:--ink={ink}>
                <span class="mini-side"><i></i><i></i><i></i></span>
                <span class="mini-page"><b></b><i></i><i></i><i class="short"></i></span>
              </span>
              <span class="pname">{p.label}</span>
            </button>
          {/each}
          <button class="palette" class:on={prefs.palette === 'custom'} role="radio" aria-checked={prefs.palette === 'custom'} onclick={() => (prefs.palette = 'custom')}>
            <span class="mini" style:--bg={customTheme.bg} style:--side={customTheme.side} style:--ink={customTheme.ink}>
              <span class="mini-side"><i></i><i></i><i></i></span>
              <span class="mini-page"><b></b><i></i><i></i><i class="short"></i></span>
              <span class="mini-wheel round"></span>
            </span>
            <span class="pname">{t('settings.appearance.customTheme')}</span>
          </button>
        </div>
        {#if prefs.palette === 'custom'}
          <div class="picker">
            <ColorWheel
              kind="theme"
              label={t('settings.appearance.themeColor')}
              hue={prefs.customTheme.hue}
              amount={prefs.customTheme.tint}
              knob={customTheme.knob}
              onchange={(hue, tint) => (prefs.customTheme = { hue, tint })}
            />
            <div class="picker-side">
              <div class="picker-text">
                <strong>{t('settings.appearance.ownTheme')}</strong>
                <span>{t('settings.appearance.ownThemeHint')}</span>
              </div>
              <label class="slider">
                <span>{t('settings.appearance.tint')}</span>
                <input
                  class="range"
                  type="range"
                  min="0"
                  max="1"
                  step="0.01"
                  value={prefs.customTheme.tint}
                  style:--track="linear-gradient(to right, {oklchHex(0.9, 0, 0)}, {oklchHex(0.82, 0.12, prefs.customTheme.hue)})"
                  oninput={(e) => (prefs.customTheme = { ...prefs.customTheme, tint: Number(e.currentTarget.value) })}
                />
              </label>
              <div class="ideas">
                {#each themeIdeas as idea (idea.hue)}
                  <button
                    class="chip idea"
                    style:--c={oklchHex(0.8, 0.1, idea.hue)}
                    onclick={() => (prefs.customTheme = { hue: idea.hue, tint: idea.tint })}
                  ><span class="dot"></span>{idea.label}</button>
                {/each}
              </div>
            </div>
          </div>
        {/if}
      </div>
      <div class="group-row">
        <div class="row-label">
          {t('settings.appearance.accentColor')}
          <small>{accentLabel}</small>
        </div>
        <Swatches keys={[...ACCENTS]} value={prefs.accent} onchange={(k) => (prefs.accent = k as Accent)} label={t('settings.appearance.accentColor')} custom={customAccentHex} />
      </div>
      {#if prefs.accent === 'custom'}
        <div class="group-row stack">
          <div class="picker">
            <ColorWheel
              kind="accent"
              label={t('settings.appearance.accentColor')}
              hue={prefs.customAccent.hue}
              amount={Math.min(1, prefs.customAccent.chroma / MAX_CHROMA)}
              knob={customAccentHex}
              onchange={(hue, amount) => (prefs.customAccent = { ...prefs.customAccent, hue, chroma: amount * MAX_CHROMA })}
            />
            <div class="picker-side">
              <label class="slider">
                <span>{t('settings.appearance.brightness')}</span>
                <input
                  class="range"
                  type="range"
                  min="0.35"
                  max="0.9"
                  step="0.005"
                  value={prefs.customAccent.lightness}
                  style:--track="linear-gradient(to right, {oklchHex(0.35, prefs.customAccent.chroma, prefs.customAccent.hue)}, {oklchHex(0.62, prefs.customAccent.chroma, prefs.customAccent.hue)}, {oklchHex(0.9, prefs.customAccent.chroma, prefs.customAccent.hue)})"
                  oninput={(e) => (prefs.customAccent = { ...prefs.customAccent, lightness: Number(e.currentTarget.value) })}
                />
              </label>
              <div class="hex-row">
                <label class="field hex">
                  <span class="swatch-dot round" style:background={customAccentHex}></span>
                  <input
                    value={hexDraft}
                    spellcheck="false"
                    aria-label={t('settings.appearance.hexColor')}
                    maxlength="7"
                    oninput={(e) => (hexDraft = e.currentTarget.value)}
                    onchange={(e) => setAccentHex(e.currentTarget.value)}
                    onkeydown={(e) => e.key === 'Enter' && setAccentHex(e.currentTarget.value)}
                  />
                </label>
                <div class="accent-preview" aria-hidden="true">
                  <span class="pv-btn">{t('settings.appearance.previewButton')}</span>
                  <span class="pv-check round"></span>
                  <span class="pv-sel">{t('settings.appearance.previewSelected')}</span>
                </div>
              </div>
            </div>
          </div>
        </div>
      {/if}
      <div class="group-row tall">
        <div class="row-label">
          {t('settings.appearance.pageFont')}
          <small>{t('settings.appearance.pageFontHint')}</small>
        </div>
        <div class="fonts" role="radiogroup" aria-label={t('settings.appearance.pageFont')}>
          {#each fonts as f}
            <button class="font" class:on={prefs.font === f.value} data-font={f.value} role="radio" aria-checked={prefs.font === f.value} onclick={() => (prefs.font = f.value)}>
              <span class="ag">{t('settings.appearance.fontSample')}</span>
              <span class="fname">{f.label}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="group-row">
        <div class="row-label">
          {t('settings.appearance.zoom')}
          <small>{isMac ? t('settings.appearance.zoomHintMac') : t('settings.appearance.zoomHint', { mod: MOD })}</small>
        </div>
        <div class="stepper" role="group" aria-label={t('settings.appearance.zoom')}>
          <button onclick={zoomOut} disabled={prefs.zoom <= MIN_ZOOM} aria-label={t('settings.commands.zoomOut')} data-tip={t('settings.commands.zoomOut')} data-tip-key={shortcuts.label('zoomOut')}><Icon name="minus" size={14} stroke={2} /></button>
          <button class="level" onclick={zoomReset} disabled={prefs.zoom === 1} aria-label={t('settings.appearance.zoomLevel', { level: zoomLabel(prefs.zoom), normal: zoomLabel(1) })} data-tip={t('settings.commands.zoomReset')} data-tip-key={shortcuts.label('zoomReset')}>{zoomLabel(prefs.zoom)}</button>
          <button onclick={zoomIn} disabled={prefs.zoom >= MAX_ZOOM} aria-label={t('settings.commands.zoomIn')} data-tip={t('settings.commands.zoomIn')} data-tip-key={shortcuts.label('zoomIn')}><Icon name="plus" size={14} stroke={2} /></button>
        </div>
      </div>
      <div class="group-row">
        <div class="row-label">
          {t('settings.appearance.textSize')}
          <small>{t('settings.appearance.textSizeHint')}</small>
        </div>
        <Segmented options={textSizes} value={prefs.textSize} onchange={(v) => (prefs.textSize = v)} label={t('settings.appearance.textSize')} />
      </div>
      {#if LANGUAGES.length > 1}
        <div class="group-row">
          <div class="row-label">
            {t('settings.language.label')}
            <small>{t('settings.language.hint')}</small>
          </div>
          <select class="field language" value={i18n.choice} onchange={(e) => chooseLanguage(e.currentTarget.value)} aria-label={t('settings.language.label')}>
            <option value="system">{t('settings.language.system', { language: LANGUAGES.find((l) => l.code === i18n.systemLanguage)?.name ?? 'English' })}</option>
            {#each LANGUAGES as l (l.code)}
              <option value={l.code}>{l.name === l.english ? l.name : `${l.name} (${l.english})`}</option>
            {/each}
          </select>
        </div>
      {/if}
    </div>

    <h3 class="group-title with-icon" id="settings-sidebar"><Icon name="sidebar-left" size={15} /> {t('settings.sidebar.title')}</h3>
    <div class="group">
      {#each SIDEBAR_ITEMS.filter((item) => item.key in SHOW_IN_SIDEBAR) as item (item.key)}
        <div class="group-row">
          <div class="row-label">{item.label}</div>
          <Switch on={shownInSidebar(item.key)} label={t(SHOW_IN_SIDEBAR[item.key])} onchange={() => setShownInSidebar(item.key, !shownInSidebar(item.key))} />
        </div>
      {/each}
    </div>
    <p class="group-note">{t('settings.sidebar.note')}</p>

    <h3 class="group-title with-icon" id="settings-writing"><Icon name="pencil" size={15} /> {t('settings.writing.title')}</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">
          {t('settings.writing.spellcheck')}
          <small>{t('settings.writing.spellcheckHint')}</small>
        </div>
        <Switch on={prefs.spellcheck} label={t('settings.writing.spellcheck')} onchange={() => (prefs.spellcheck = !prefs.spellcheck)} />
      </div>
    </div>

    <h3 class="group-title with-icon" id="settings-capture"><Icon name="bolt" size={15} /> {t('settings.capture.title')}</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">
          {t('settings.capture.anywhere')}
          <small
            >{shortcuts.label('capture')
              ? t('settings.capture.anywhereHint', { shortcut: shortcuts.label('capture') })
              : t('settings.capture.anywhereHintNoShortcut')}</small
          >
        </div>
        <Switch on={prefs.globalCapture} label={t('settings.capture.anywhere')} onchange={() => (prefs.globalCapture = !prefs.globalCapture)} />
      </div>
    </div>

    <h3 class="group-title with-icon" id="settings-calendar"><Icon name="calendar" size={15} /> {t('settings.calendar.title')}</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">{t('settings.calendar.weekStart')}</div>
        <Segmented options={weekStarts} value={prefs.weekStart} onchange={(v) => (prefs.weekStart = v)} label={t('settings.calendar.weekStart')} />
      </div>
      <div class="group-row">
        <div class="row-label">
          {t('settings.calendar.import')}
          <small>{t('settings.calendar.importHint')}</small>
        </div>
        <button class="btn small raised" onclick={importCalendar}><Icon name="download" size={13} stroke={2.2} /> {t('settings.calendar.importButton')}</button>
      </div>
    </div>

    <h3 class="group-title with-icon" id="settings-reminders"><Icon name="bell" size={15} /> {t('settings.reminders.title')}</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">
          {t('settings.reminders.events')}
          <small>{t('settings.reminders.eventsHint')}</small>
        </div>
        <Segmented options={remindEvents} value={prefs.remindEvents} onchange={(v) => (prefs.remindEvents = v)} label={t('settings.reminders.eventReminders')} />
      </div>
    </div>

    <h3 class="group-title with-icon" id="settings-storage"><Icon name="database" size={15} /> {t('settings.storage.title')}</h3>
    <div class="group">
      {#if info}
        <div class="group-row stats">
          {#each stats as st}
            <div class="stat"
              ><Rich key={st.key} params={{ count: st.n }}
                >{#snippet num(text: string)}<strong>{text}</strong>{/snippet}{#snippet noun(text: string)}<span>{text}</span>{/snippet}</Rich
              ></div
            >
          {/each}
        </div>
        <div class="group-row">
          <div class="row-label">{t('settings.storage.size')}</div>
          <span class="value">{t('settings.storage.sizes', { database: formatBytes(info.dbBytes), files: formatBytes(info.fileBytes) })}</span>
        </div>
        <div class="group-row">
          <div class="row-label path-label">
            {t('settings.storage.location')}
            <small class="path" data-tip={info.dataDir}>{info.dataDir}</small>
          </div>
          <button class="btn small raised" onclick={copyPath}>{t('settings.storage.copyPath')}</button>
          {#if !info.envDir}
            <button class="btn small raised" onclick={() => void chooseDataFolder()}>{t('settings.storage.change')}</button>
          {/if}
        </div>
        {#if info.missingDir}
          <div class="group-row">
            <div class="row-label path-label">
              {t('settings.storage.missing')}
              <small class="path" data-tip={info.missingDir}>{t('settings.storage.missingHint', { path: info.missingDir })}</small>
            </div>
            <button class="btn small raised" onclick={() => void useDefaultDataFolder(true)}>{t('settings.storage.useThisFolder')}</button>
          </div>
        {:else if info.chosenDir && !info.envDir}
          <div class="group-row">
            <div class="row-label path-label">
              {t('settings.storage.ownFolder')}
              <small class="path" data-tip={info.defaultDir}>{info.defaultDir}</small>
            </div>
            <button class="btn small raised" onclick={() => void useDefaultDataFolder()}>{t('settings.storage.useDefault')}</button>
          </div>
        {/if}
        <div class="group-row">
          <div class="row-label">
            {t('settings.storage.export')}
            <small>{t('settings.storage.exportHint')}</small>
          </div>
          <button class="btn small raised" onclick={() => void exportWorkspace()}>{t('settings.storage.exportButton')}</button>
        </div>
      {:else}
        <div class="group-row"><div class="row-label"><small>{t('common.loading')}</small></div></div>
      {/if}
    </div>
    <p class="group-note">{t('settings.storage.note')}</p>

    <h3 class="group-title with-icon" id="settings-sync"><Icon name="repeat" size={15} /> Синхронизация</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">
          Способ синхронизации
          <small>Выберите папку или сервер WebDAV</small>
        </div>
        <select class="field" bind:value={syncModeTab} aria-label="Способ синхронизации" style="width: 240px; flex: none; box-sizing: border-box;">
          <option value="folder">Папка</option>
          <option value="webdav">WebDAV</option>
        </select>
      </div>

      {#if syncModeTab === 'folder'}
        <div class="group-row">
          <div class="row-label path-label">
            {t('settings.sync.folder')}
            <small class="path" data-tip={sync.status?.folder ?? ''}>{sync.status?.folder ?? t('settings.sync.notSet')}</small>
          </div>
          <button class="btn small raised" disabled={sync.syncing} onclick={() => void sync.chooseFolder()}>{t('settings.sync.choose')}</button>
          {#if sync.status?.mode === 'folder' && sync.status?.folder}
            <button class="btn small raised" disabled={sync.syncing} onclick={() => void sync.disconnect()}>{t('settings.sync.disconnect')}</button>
          {/if}
        </div>
      {:else}
        <div class="group-row">
          <div class="row-label" style="min-width: 0;">
            URL сервера WebDAV
            <small style="word-break: break-all;">https://cloud.example.com/remote.php/dav/files/user/Samata</small>
          </div>
          <input
            class="field"
            type="url"
            placeholder="https://..."
            bind:value={webdavUrl}
            style="width: 240px; flex: none; box-sizing: border-box;"
          />
        </div>
        <div class="group-row">
          <div class="row-label">Логин</div>
          <input
            class="field"
            type="text"
            placeholder="username"
            bind:value={webdavUsername}
            style="width: 240px; flex: none; box-sizing: border-box;"
          />
        </div>
        <div class="group-row">
          <div class="row-label">
            Пароль
            {#if sync.status?.webdavHasPassword && !webdavPassword}
              <small>Пароль сохранён</small>
            {/if}
          </div>
          <input
            class="field"
            type="password"
            placeholder={sync.status?.webdavHasPassword ? '••••••••' : 'password'}
            bind:value={webdavPassword}
            style="width: 240px; flex: none; box-sizing: border-box;"
          />
        </div>
        <div class="group-row">
          <div class="row-label">Подключение</div>
          <div style="display: flex; gap: 8px; flex: none;">
            <button
              class="btn small raised"
              disabled={sync.syncing || !webdavUrl.trim()}
              onclick={() => void sync.setWebdav(webdavUrl.trim(), webdavUsername.trim(), webdavPassword || null)}
            >Подключить</button>
            <button
              class="btn small raised"
              disabled={sync.syncing || (sync.status?.mode !== 'webdav' && !sync.status?.webdavUrl)}
              onclick={() => void sync.setWebdav(null, null, null)}
            >{t('settings.sync.disconnect')}</button>
          </div>
        </div>
      {/if}

      {#if sync.status?.mode && sync.status.mode !== 'none'}
        <div class="group-row">
          <div class="row-label">
            {t('settings.sync.status')}
            <small>
              {sync.status.lastSync
                ? t('settings.sync.lastSync', {
                    time: fmt.dateTime(sync.status.lastSync, { hour: 'numeric', minute: 'numeric', second: 'numeric' }),
                  })
                : t('settings.sync.never')}
              · {t('settings.sync.pending', { count: sync.status.pending })}
              {#if sync.lastResult}
                · {t('settings.sync.transferred', sync.lastResult)}
              {/if}
            </small>
            {#if sync.lastError}
              <small style="color: var(--danger)">{sync.lastError}</small>
            {/if}
          </div>
          <button class="btn small raised" disabled={sync.syncing} onclick={() => void sync.syncNow(false, true)}>
            {sync.syncing ? t('settings.sync.syncing') : t('settings.sync.syncNow')}
          </button>
        </div>
      {/if}
    </div>
    <p class="group-note">{t('settings.sync.note')}</p>

    <h3 class="group-title with-icon" id="settings-about"><Icon name="info" size={15} /> О программе</h3>
    <div class="group">
      <div class="group-row">
        <div class="row-label">
          <strong>Samata</strong>
          <small>{t('settings.about.version', { version: info?.version ?? '3.0.10' })} · Локальный блокнот и базы данных</small>
        </div>
        {#if updates.progress !== null}
          <span class="hint">
            {updates.progress
              ? t('settings.about.updatingPercent', { percent: fmt.number(Math.round(updates.progress * 100) / 100, { style: 'percent' }) })
              : t('settings.about.updating')}
          </span>
        {:else if updates.available}
          <button class="btn small raised" onclick={() => void updates.install()}>
            {updates.readyPath ? t('app.updates.installRestart') : t('settings.about.install', { version: updates.available.version })}
          </button>
        {:else}
          <button class="btn small raised" disabled={updates.checking} onclick={() => void updates.check(false)}>
            {updates.checking ? t('settings.about.checking') : t('settings.about.check')}
          </button>
        {/if}
      </div>
      <div class="group-row">
        <div class="row-label">
          Лицензия
          <small>AGPL-3.0-or-later · Открытый исходный код</small>
        </div>
        <a class="link" href="https://github.com/keeojxexod/samata" target="_blank" rel="noreferrer">GitHub</a>
      </div>
      <div class="group-row">
        <div class="row-label">
          Обучение
          <small>Показать экран приветствия</small>
        </div>
        <button
          class="btn small raised"
          onclick={() => {
            ui.settingsOpen = false;
            prefs.welcomed = false;
          }}>{t('settings.about.showWelcome')}</button>
      </div>
    </div>
    </div>
  </div>
</Modal>

<style>
  .settings-shell {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .settings-nav {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 204px;
    flex: none;
    min-height: 0;
    padding: 12px 10px 14px 14px;
    box-shadow: inset -1px 0 0 var(--hairline);
  }
  .settings-nav-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .settings-nav-item {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 10px;
    border-radius: var(--r-sm);
    color: var(--text-2);
    font-size: var(--fs-ui);
    font-weight: var(--fw-500);
    text-align: left;
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease);
  }
  .settings-nav-item:hover {
    color: var(--text);
    background: var(--fill);
  }
  .settings-nav-item.active {
    color: var(--text);
    background: var(--fill-2);
    font-weight: var(--fw-600);
  }
  .settings-nav-item span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .settings-scroll {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
  }
  .group-title.with-icon {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  @media (max-width: 660px) {
    .settings-shell {
      flex-direction: column;
    }
    .settings-nav {
      flex-direction: column;
      width: auto;
      padding: 8px 12px;
      box-shadow: inset 0 -1px 0 var(--hairline);
    }
    .settings-nav-list {
      flex-direction: row;
      overflow-x: auto;
      overflow-y: hidden;
    }
    .settings-nav-foot {
      flex-direction: row;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      padding-top: 6px;
    }
    .settings-nav-item {
      width: auto;
      flex: none;
    }
  }
  /* Colour themes: a tiny window drawn in each theme's colours. */
  .palettes {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
  }
  .palette {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 4px;
    border-radius: var(--r-md);
    color: var(--text-2);
    transition: color var(--dur) var(--ease);
  }
  .palette:hover,
  .palette.on {
    color: var(--text);
  }
  /* 10px tile − 4px padding = 6px picture corners. */
  .mini {
    position: relative;
    display: flex;
    width: 100%;
    aspect-ratio: 4 / 3;
    border-radius: var(--r-xs);
    background: var(--bg);
    box-shadow: 0 0 0 1px var(--hairline);
    overflow: hidden;
    transition: box-shadow var(--dur) var(--ease);
  }
  .palette.on .mini {
    box-shadow:
      0 0 0 2px var(--bg-grouped),
      0 0 0 4px var(--accent);
  }
  .mini-side {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 30%;
    padding: 8px 4px;
    background: var(--side);
  }
  .mini-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 6px;
  }
  .mini i,
  .mini b {
    display: block;
    height: 3px;
    border-radius: 2px;
    background: var(--ink);
    opacity: 0.22;
  }
  .mini b {
    width: 60%;
    height: 5px;
    opacity: 0.85;
  }
  .mini i.short {
    width: 50%;
  }
  .pname {
    font-size: var(--fs-footnote);
    font-weight: var(--fw-500);
  }

  /* The custom tile shows a little wheel in its corner. */
  .palettes {
    grid-template-columns: repeat(7, 1fr);
  }
  .mini-wheel {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: conic-gradient(
      oklch(0.75 0.15 0),
      oklch(0.75 0.15 90),
      oklch(0.75 0.15 180),
      oklch(0.75 0.15 270),
      oklch(0.75 0.15 360)
    );
    box-shadow: 0 0 0 1.5px var(--bg);
  }

  /* Colour wheel rows */
  .picker {
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 8px 0 4px;
  }
  .picker-side {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .picker-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .picker-text strong {
    font-size: var(--fs-body-ui);
    font-weight: var(--fw-600);
  }
  .picker-text span {
    font-size: var(--fs-footnote);
    line-height: 16px;
    color: var(--text-2);
  }
  .slider {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .slider > span {
    font-size: var(--fs-footnote);
    font-weight: var(--fw-500);
    color: var(--text-2);
  }
  .ideas {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .idea {
    gap: 6px;
    height: var(--h-xs);
    padding: 0 10px 0 8px;
    font-size: var(--fs-footnote);
    background: var(--raised);
    box-shadow: 0 0 0 0.5px var(--hairline);
  }
  .idea .dot {
    --dot: var(--c);
  }
  .hex-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .field.language {
    max-width: 220px;
    cursor: pointer;
  }
  .field.hex {
    width: 128px;
    font-family: var(--font-mono);
    font-size: var(--fs-ui);
  }
  .swatch-dot {
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.2);
  }
  .accent-preview {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .pv-btn {
    display: inline-grid;
    place-items: center;
    height: var(--h-sm);
    padding: 0 12px;
    border-radius: var(--r-sm);
    background: var(--accent);
    color: var(--on-accent);
    font-size: var(--fs-ui);
    font-weight: var(--fw-600);
  }
  .pv-check {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--accent) var(--check) center / 72% no-repeat;
  }
  .pv-sel {
    padding: 1px 3px;
    border-radius: 3px;
    background: var(--selection);
    font-size: var(--fs-ui);
  }

  /* Font picker */
  /* Zoom: minus, the level (click for 100%), plus, on one track like a segmented control. */
  .stepper {
    display: flex;
    flex: none;
    padding: 2px;
    border-radius: var(--r-sm);
    background: var(--fill-2);
  }
  .stepper button {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: var(--h-sm);
    border-radius: var(--r-xs);
    color: var(--text-2);
    transition:
      background-color var(--dur-fast) var(--ease),
      color var(--dur-fast) var(--ease);
  }
  .stepper button:hover:not(:disabled) {
    background: var(--knob);
    color: var(--text);
    box-shadow:
      0 0 0 0.5px var(--hairline),
      var(--shadow-sm);
  }
  .stepper button:disabled {
    color: var(--text-4);
  }
  .stepper .level {
    width: 56px;
    font-size: var(--fs-ui);
    font-weight: var(--fw-500);
    font-variant-numeric: tabular-nums;
  }
  .stepper .level:disabled {
    color: var(--text);
  }
  .fonts {
    display: flex;
    gap: 8px;
    flex: none;
  }
  .font {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    width: 64px;
    height: 56px;
    border-radius: var(--r-sm);
    background: var(--raised);
    box-shadow: 0 0 0 1px var(--hairline);
    color: var(--text-2);
    transition:
      box-shadow var(--dur) var(--ease),
      color var(--dur) var(--ease);
  }
  .font:hover {
    color: var(--text);
  }
  .font.on {
    color: var(--text);
    box-shadow: 0 0 0 2px var(--accent);
  }
  .ag {
    font-size: 21px;
    line-height: 1.15;
  }
  .font[data-font='sans'] .ag {
    font-family: var(--font-sans);
    font-weight: var(--fw-500);
  }
  .font[data-font='serif'] .ag {
    font-family: var(--font-serif);
  }
  .font[data-font='mono'] .ag {
    font-family: var(--font-mono);
    font-size: 18px;
  }
  .fname {
    font-size: var(--fs-caption);
    font-weight: var(--fw-500);
  }

  /* Courses */
  .course {
    justify-content: flex-start;
    gap: 12px;
    min-height: 48px;
  }
  .course-color {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--r-xs);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .course-color:hover {
    background: var(--fill-2);
  }
  .course-color .dot {
    width: 12px;
    height: 12px;
  }
  .course-name {
    flex: 1;
  }
  .course-actions {
    display: flex;
    gap: 2px;
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease);
  }
  .course:hover .course-actions,
  .course-actions:focus-within {
    opacity: 1;
  }
  .course + :global(.course)::before {
    left: 52px;
  }

  .account-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  /* Storage */
  .stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 0;
    padding: 14px 16px;
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .stat + .stat {
    padding-left: 16px;
    box-shadow: inset 1px 0 0 var(--hairline);
  }
  .stat strong {
    font-size: 17px;
    font-weight: var(--fw-600);
    letter-spacing: -0.012em;
    font-variant-numeric: tabular-nums;
  }
  .stat span {
    font-size: var(--fs-footnote);
    color: var(--text-3);
  }
  .value {
    font-size: var(--fs-ui);
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }
  .path-label {
    flex: 1;
  }
  .path {
    font-family: var(--font-mono);
    font-size: 12px !important;
    color: var(--text-2) !important;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: text;
  }

  .about {
    flex: none;
    margin-top: auto;
    padding: 10px 8px 0;
    border-top: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--fs-footnote);
    color: var(--text-3);
  }
  .about-ver {
    color: var(--text-2);
    font-weight: var(--fw-500);
  }
  .about-actions {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }
  .about .link {
    font-size: inherit;
    color: var(--text-2);
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .about .link:hover {
    color: var(--text);
  }
  .name-field {
    width: 220px;
  }
</style>
