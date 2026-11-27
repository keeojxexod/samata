<script lang="ts">
  import { Editor } from '@tiptap/core';
  import { onMount, tick } from 'svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import { t } from '../i18n';
  import BubbleMenu from './BubbleMenu.svelte';
  import { buildTitleExtensions } from './extensions';
  import { extractTitleFromNode, titleDocFromMeta } from './rich-title';
  import { mentionPluginKey } from './suggestion.svelte';

  let {
    pageId,
    initialTitle,
    initialTitleRich = '',
    onenter,
  }: {
    pageId: string;
    initialTitle: string;
    initialTitleRich?: string;
    onenter: () => void;
  } = $props();

  let host: HTMLHeadingElement;
  let editor = $state<Editor | null>(null);
  let lastSavedTitle = initialTitle;
  let lastSavedRich = initialTitleRich;

  const meta = $derived(store.byId.get(pageId));

  export function focusEnd() {
    if (!editor || editor.isDestroyed) return;
    editor.chain().focus('end').run();
  }

  export function focusAll() {
    if (!editor || editor.isDestroyed) return;
    const end = editor.state.doc.content.size;
    editor.chain().focus().setTextSelection({ from: 1, to: Math.max(1, end - 1) }).run();
  }

  export function contains(el: Element | null): boolean {
    return !!el && !!host && host.contains(el);
  }

  onMount(() => {
    const ed = new Editor({
      element: host,
      extensions: buildTitleExtensions({
        onEnter: () => {
          if (mentionPluginKey.getState(ed.state)?.active) return;
          if (ui.hasOverlay()) return;
          onenter();
        },
        onArrowDown: () => {
          if (mentionPluginKey.getState(ed.state)?.active) return false;
          if (ui.hasOverlay()) return false;
          const sel = ed.state.selection;
          if (!sel.empty) return false;
          const coords = ed.view.coordsAtPos(sel.$head.pos);
          const endCoords = ed.view.coordsAtPos(Math.max(1, ed.state.doc.content.size - 1));
          if (Math.abs(coords.bottom - endCoords.bottom) < 6) {
            onenter();
            return true;
          }
          return false;
        },
      }),
      content: titleDocFromMeta(initialTitle, initialTitleRich),
      editorProps: {
        attributes: {
          spellcheck: 'false',
        },
      },
      onUpdate: ({ editor: cur }) => {
        const first = cur.state.doc.firstChild;
        if (!first) return;
        const { title, titleRich } = extractTitleFromNode(first);
        if (title !== lastSavedTitle || titleRich !== lastSavedRich) {
          lastSavedTitle = title;
          lastSavedRich = titleRich;
          store.update(pageId, { title, titleRich });
        }
      },
    });
    editor = ed;

    return () => {
      ed.destroy();
      editor = null;
    };
  });

  // Sync external title changes (e.g. from TaskBlock, sidebar rename, or sync) when not actively editing here
  $effect(() => {
    const tVal = meta?.title;
    const rVal = meta?.titleRich ?? '';
    if (tVal === undefined || !editor || editor.isDestroyed || editor.isFocused) return;
    if (tVal === lastSavedTitle && rVal === lastSavedRich) return;
    lastSavedTitle = tVal;
    lastSavedRich = rVal;
    editor.commands.setContent(titleDocFromMeta(tVal, rVal), { emitUpdate: false });
  });

  // Focus title when requested (e.g. new page or Rename)
  $effect(() => {
    if (ui.focusTitle !== pageId || !editor) return;
    ui.focusTitle = null;
    void tick().then(() => {
      focusAll();
    });
  });
</script>

<h1 class="title" bind:this={host}></h1>
{#if editor}<BubbleMenu {editor} inlineOnly />{/if}

<style>
  .title {
    margin: 0 0 10px;
    font-family: var(--font-page);
    font-size: var(--title-fs);
    font-weight: var(--fw-700);
    line-height: 1.15;
    letter-spacing: -0.03em;
    color: var(--text);
    overflow-wrap: break-word;
    text-wrap: balance;
    outline: none;
    cursor: text;
  }
  :global(:root[data-font="serif"]) .title {
    letter-spacing: -0.015em;
  }
  :global(:root[data-font="mono"]) .title {
    font-size: calc(var(--title-fs) * 0.85);
    letter-spacing: -0.02em;
  }
  .title :global(.ProseMirror) {
    outline: none;
    min-height: 1.15em;
  }
  .title :global(.ProseMirror p) {
    margin: 0;
    font: inherit;
    letter-spacing: inherit;
    line-height: inherit;
  }
  .title :global(.ProseMirror p.is-editor-empty:first-child::before) {
    content: attr(data-placeholder);
    color: var(--text-4);
    pointer-events: none;
    float: left;
    height: 0;
  }
  .title :global(.page-mention) {
    font-size: 0.85em;
    vertical-align: baseline;
  }
  .title :global(a) {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .title :global(code) {
    font-family: var(--font-mono);
    font-size: 0.85em;
    padding: 2px 5px;
    border-radius: var(--r-xs);
    background: var(--fill);
  }
</style>
