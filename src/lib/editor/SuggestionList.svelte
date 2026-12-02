<script lang="ts">
  import { tick } from 'svelte';
  import PageIcon from '../components/PageIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import type { MenuEntry, SuggestionState } from './suggestion.svelte';

  const SLASH_GROUPS = new Set(['basic', 'media', 'planner', 'pages', 'inline']);

  let { ctl }: { ctl: SuggestionState } = $props();

  let el = $state<HTMLDivElement>();
  let scroller = $state<HTMLDivElement>();
  let height = $state(0);
  let fadeTop = $state(false);
  let fadeBottom = $state(false);
  let lastPointer: { x: number; y: number } | null = null;
  let suppressHoverUntil = 0;

  function onRowMove(e: MouseEvent, i: number) {
    if (performance.now() < suppressHoverUntil || !lastPointer) {
      lastPointer = { x: e.clientX, y: e.clientY };
      return;
    }
    if (e.clientX === lastPointer.x && e.clientY === lastPointer.y) return;
    lastPointer = { x: e.clientX, y: e.clientY };
    ctl.selected = i;
  }

  // Place below the caret, or above it when there isn't room.
  const pos = $derived.by(() => {
    const r = ctl.rect;
    if (!r) return { left: -9999, top: -9999 };
    const width = 286;
    const left = Math.max(8, Math.min(r.left, window.innerWidth - width - 8));
    const below = r.bottom + 8;
    const top = below + height > window.innerHeight - 8 && r.top - height - 8 > 8 ? r.top - height - 8 : below;
    return { left, top };
  });

  function updateFade() {
    if (!scroller) {
      fadeTop = false;
      fadeBottom = false;
      return;
    }
    const { scrollTop, clientHeight, scrollHeight } = scroller;
    fadeTop = ctl.selected > 0 && scrollTop > 4;
    fadeBottom = ctl.selected < ctl.items.length - 1 && scrollTop + clientHeight < scrollHeight - 5;
  }

  // Keep the selected row fully clear of top/bottom fade masks when navigating.
  $effect(() => {
    const i = ctl.selected;
    const total = ctl.items.length;
    if (!scroller || total === 0) return;
    suppressHoverUntil = performance.now() + 120;
    if (i <= 0) {
      scroller.scrollTop = 0;
    } else if (i >= total - 1) {
      scroller.scrollTop = scroller.scrollHeight;
    } else {
      const row = scroller.querySelector(`[data-index="${i}"]`) as HTMLElement | null;
      if (row) {
        const topMargin = 24;
        const bottomMargin = 44;
        const rowTop = row.offsetTop;
        const rowBottom = rowTop + row.offsetHeight;
        const viewTop = scroller.scrollTop;
        const viewBottom = viewTop + scroller.clientHeight;
        if (rowTop < viewTop + topMargin) {
          scroller.scrollTop = Math.max(0, rowTop - topMargin);
        } else if (rowBottom > viewBottom - bottomMargin) {
          scroller.scrollTop = rowBottom - scroller.clientHeight + bottomMargin;
        }
      }
    }
    updateFade();
  });

  $effect(() => {
    void ctl.items;
    void tick().then(updateFade);
  });

  function hasGroupSep(items: MenuEntry[], i: number) {
    return i > 0 && items[i].group && items[i].group !== items[i - 1]?.group;
  }

  function showDesc(item: MenuEntry): string | undefined {
    if (!item.description) return undefined;
    if (item.group && SLASH_GROUPS.has(item.group)) return undefined;
    return item.description;
  }
</script>

<div
  class="suggest popover"
  bind:this={el}
  bind:clientHeight={height}
  style:left="{pos.left}px"
  style:top="{pos.top}px"
  role="listbox"
>
  <div
    class="suggest-scroll"
    class:fade-top={fadeTop}
    class:fade-bottom={fadeBottom}
    bind:this={scroller}
    onscroll={updateFade}
  >
    {#if ctl.items.length === 0}
      <div class="empty">{ctl.empty}</div>
    {:else}
      {#each ctl.items as item, i (item.id)}
        {@const desc = showDesc(item)}
        {#if hasGroupSep(ctl.items, i)}<div class="group-sep" role="separator"></div>{/if}
        <button
          class="row"
          class:selected={i === ctl.selected}
          data-index={i}
          role="option"
          aria-selected={i === ctl.selected}
          onmousedown={(e) => e.preventDefault()}
          onmousemove={(e) => onRowMove(e, i)}
          onclick={() => ctl.pick(i)}
        >
          <span class="glyph">
            {#if item.emoji}<span class="emoji"><PageIcon icon={item.emoji} /></span>{:else if item.label}<span class="label">{item.label}</span>{:else if item.icon}<Icon name={item.icon} size={16} stroke={1.85} />{/if}
          </span>
          <span class="text">
            <span class="title">{item.title}</span>
            {#if desc}<span class="desc">{desc}</span>{/if}
          </span>
          {#if item.hint}<kbd>{item.hint}</kbd>{/if}
        </button>
      {/each}
    {/if}
  </div>
</div>

<style>
  .suggest {
    position: fixed;
    z-index: 60;
    width: 286px;
    border-radius: 12px;
    background: var(--bg-elevated);
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--text) 7%, transparent),
      var(--shadow-pop);
    overflow: hidden;
    animation: suggest-in var(--dur) var(--ease-out);
  }
  @keyframes suggest-in {
    from {
      opacity: 0;
      transform: translateY(-3px) scale(0.985);
    }
  }
  .suggest-scroll {
    position: relative;
    max-height: min(404px, 54vh);
    overflow-y: auto;
    padding: 5px;
    scrollbar-width: none;
  }
  .suggest-scroll::-webkit-scrollbar {
    display: none;
  }
  .suggest-scroll.fade-bottom {
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 42px), transparent 100%);
    mask-image: linear-gradient(to bottom, #000 calc(100% - 42px), transparent 100%);
  }
  .suggest-scroll.fade-top:not(.fade-bottom) {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 22px, #000 100%);
    mask-image: linear-gradient(to bottom, transparent 0%, #000 22px, #000 100%);
  }
  .suggest-scroll.fade-top.fade-bottom {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 22px, #000 calc(100% - 42px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0%, #000 22px, #000 calc(100% - 42px), transparent 100%);
  }
  .group-sep {
    height: 1px;
    margin: 5px -5px;
    background: color-mix(in srgb, var(--text) 6%, transparent);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 33px;
    padding: 5px 10px;
    border-radius: 7px;
    text-align: left;
    transition: background-color var(--dur-fast) var(--ease);
  }
  .row.selected {
    background: var(--fill);
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    color: var(--text-3);
  }
  .row.selected .glyph {
    color: var(--text);
  }
  .emoji {
    font-size: 15px;
    line-height: 1;
  }
  .label {
    font-size: 12px;
    font-weight: var(--fw-650);
    letter-spacing: -0.01em;
    color: var(--text-3);
  }
  .row.selected .label {
    color: var(--text);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .title {
    font-size: var(--fs-body-ui);
    font-weight: var(--fw-400);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .desc {
    font-size: var(--fs-footnote);
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  kbd {
    flex: none;
    border: none;
    background: none;
    box-shadow: none;
    padding: 0;
    color: var(--text-3);
    font-family: var(--font-ui);
    font-size: 12px;
    font-weight: var(--fw-400);
  }
  .empty {
    padding: 12px 10px;
    font-size: var(--fs-ui);
    color: var(--text-3);
  }
</style>
