<script lang="ts">
  import { Editor, getSchema, generateJSON, type JSONContent } from '@tiptap/core';
  import { Selection, TextSelection, NodeSelection } from '@tiptap/pm/state';
  import { prosemirrorJSONToYXmlFragment } from '@tiptap/y-tiptap';
  import { onMount } from 'svelte';
  import * as Y from 'yjs';
  import { api, normalizeFileUrl } from '../api';
  import { prefs } from '../prefs.svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import type { Page, PagePatch, DbView } from '../types';
  import { databases, VIEW_NAMES, createDefaultView } from '../databases.svelte';
  import { shortId } from '../db/schema';
  import { blockMenuItems } from './blocks';
  import { buildExtensions } from './extensions';
  import { cowork, type Session } from '../cowork.svelte';
  import BubbleMenu from './BubbleMenu.svelte';
  import TableMenu from './TableMenu.svelte';
  import { slashPluginKey, mentionPluginKey } from './suggestion.svelte';
  import { t } from '../i18n';

  let {
    page,
    onstats,
    onempty,
    onfocusTitle,
  }: {
    page: Page;
    onstats?: (words: number) => void;
    /** Whether the page body is empty (told on start and as it changes). */
    onempty?: (empty: boolean) => void;
    onfocusTitle?: () => void;
  } = $props();

  let host: HTMLDivElement;
  let editor = $state<Editor | null>(null);
  let ydoc: Y.Doc | null = null;
  let isRemoteSync = false;
  let mounted = false;

  const SAVE_DELAY = 350;
  let dirty = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** Fixes stored image URLs for this platform; walks the doc in place. */
  function normalize(node: JSONContent) {
    if (node.type === 'image' && typeof node.attrs?.src === 'string') {
      node.attrs.src = normalizeFileUrl(node.attrs.src);
    }
    node.content?.forEach(normalize);
  }

  function parseContent(raw: string): { content: JSONContent | string; legacy: boolean } {
    if (!raw) return { content: '', legacy: false };
    try {
      const json = JSON.parse(raw) as JSONContent;
      normalize(json);
      return { content: json, legacy: false };
    } catch {
      // Seeded pages are stored as HTML until their first save.
      return { content: raw, legacy: true };
    }
  }

  /** The search text last sent; re-indexing is skipped when it's unchanged. */
  let savedText: string | undefined;

  function save() {
    clearTimeout(timer);
    if (!dirty || !editor || editor.isDestroyed || isRemoteSync || !mounted) return;
    if (page.deletedAt || store.byId.get(page.id)?.deletedAt) return;
    dirty = false;
    const json = editor.getJSON();
    const newContent = JSON.stringify(json);
    if (newContent === page.content) return;
    const patch: PagePatch = { content: newContent };
    // Formatting, moving blocks and ticking boxes don't change the words.
    const text = editor.getText({ blockSeparator: '\n' });
    if (text !== savedText) patch.text = savedText = text;
    store.update(page.id, patch, { immediate: true });
    page.content = newContent;
    if (ydoc) {
      try {
        const update = Y.encodeStateAsUpdate(ydoc);
        api.savePageYjs(page.id, update).catch((e) => {
          console.warn('Failed to save Yjs state', e);
        });
      } catch (e) {
        console.warn('Failed to encode Yjs state', e);
      }
    }
  }

  function stats() {
    if (editor && !editor.isDestroyed) onstats?.(editor.storage.characterCount.words());
  }

  /**
   * Puts the caret at the start or end right away. TipTap's focus() waits a
   * frame, and a key typed in that frame (Enter in the title, then straight
   * on typing) would still land where focus was.
   */
  function focusAt(where: 'start' | 'end') {
    if (!editor || editor.isDestroyed) return;
    const { state, view } = editor;
    let sel: Selection;
    if (where === 'start') {
      let at: number | null = null;
      state.doc.descendants((node, pos) => {
        if (at !== null) return false;
        if (node.isTextblock) at = pos + 1;
        return true;
      });
      sel = at !== null ? TextSelection.create(state.doc, at) : Selection.atStart(state.doc);
    } else {
      sel = Selection.atEnd(state.doc);
    }
    view.dispatch(state.tr.setSelection(sel).scrollIntoView());
    view.focus();
  }

  export function focusStart() {
    focusAt('start');
  }

  export function focusEnd() {
    focusAt('end');
  }

  /** Fills an empty page with starter blocks, the caret in the first empty line. */
  export function start(content: JSONContent[]) {
    if (!editor || editor.isDestroyed) return;
    editor.commands.setContent({ type: 'doc', content }, { emitUpdate: true });
    let at: number | null = null;
    editor.state.doc.descendants((node, pos) => {
      if (at !== null) return false;
      if (node.isTextblock && node.content.size === 0) at = pos + 1;
      return true;
    });
    editor.chain().focus(at ?? 'end').run();
  }

  /** Puts a database (made from the page's starter row) into the page. */
  export function insertDatabase(id: string) {
    if (!editor || editor.isDestroyed) return;
    const initialView = createDefaultView(id);
    editor.chain().focus('end').insertContent([{ type: 'databaseBlock', attrs: { id, view: initialView.id, views: [initialView] } }, { type: 'paragraph' }]).run();
  }

  onMount(() => {
    let ed: Editor | null = null;
    let session: Session | null = null;
    let unwatch: (() => void) | null = null;
    let gone = false;
    const doc = new Y.Doc();
    ydoc = doc;

    /** Builds the editor: on the shared document for a shared page, else on the stored body. */
    function mount() {
      const handle = {
        onMenu: (target: Parameters<typeof blockMenuItems>[1], anchor: HTMLElement) => {
          const rect = anchor.getBoundingClientRect();
          if (ed) ui.openMenu({ x: rect.left, y: rect.bottom + 4, items: blockMenuItems(ed, target) });
        },
      };
      const made = new Editor({
        element: host,
        extensions: buildExtensions(
          handle,
          doc,
          session
            ? { doc: session.doc, provider: { awareness: session.awareness }, user: session.user, friendColor: () => session?.people.find((p) => !p.me)?.color, awake: (id) => !!session?.isAwake(id) }
            : undefined,
        ),
        editorProps: {
          attributes: {
            class: 'prose',
            spellcheck: String(prefs.spellcheck),
            'aria-label': t('editor.pageContent'),
          },
          handleKeyDown(view, event) {
            if (
              event.defaultPrevented ||
              ui.hasOverlay() ||
              slashPluginKey.getState(view.state)?.active ||
              mentionPluginKey.getState(view.state)?.active
            ) {
              return false;
            }
            if (event.key === 'ArrowUp' && !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey) {
              const { selection } = view.state;
              if (selection.empty) {
                const startPos = Selection.atStart(view.state.doc).from;
                const isAtDocStart = selection.from <= startPos;
                const isFirstBlockStart = selection.$from.depth <= 1 && selection.$from.index(0) === 0 && selection.$from.parentOffset === 0;
                if (isAtDocStart || isFirstBlockStart) {
                  if (onfocusTitle) {
                    event.preventDefault();
                    onfocusTitle();
                    return true;
                  }
                }
              }
            }
            return false;
          },
        },
        // A shared page renders its document while the editor is still being made.
        onUpdate: ({ editor: e }) => {
          onempty?.(e.isEmpty);
          if (!mounted || isRemoteSync) return;
          dirty = true;
          clearTimeout(timer);
          timer = setTimeout(() => {
            save();
            stats();
          }, SAVE_DELAY);
        },
      });
      ed = made;
      editor = made;
      savedText = made.getText({ blockSeparator: '\n' });
      if (made.state.selection instanceof NodeSelection) {
        let textPos: number | null = null;
        made.state.doc.descendants((node, pos) => {
          if (textPos !== null) return false;
          if (node.isTextblock) {
            textPos = pos + 1;
            return false;
          }
          return true;
        });
        if (textPos !== null) {
          made.view.dispatch(made.state.tr.setSelection(TextSelection.create(made.state.doc, textPos)));
        } else {
          const end = made.state.doc.content.size;
          const tr = made.state.tr.insert(end, made.state.schema.nodes.paragraph.create());
          tr.setSelection(TextSelection.create(tr.doc, end + 1));
          made.view.dispatch(tr);
        }
      }
      if (import.meta.env.DEV) (window as any).__editor = made;
      onempty?.(made.isEmpty);
      stats();
      queueMicrotask(() => {
        if (!gone) mounted = true;
      });
    }

    function seedFromContent() {
      if (doc.getXmlFragment('default').length === 0) {
        const { content, legacy } = parseContent(page.content);
        if (content) {
          try {
            const ext = buildExtensions({ onMenu: () => {} });
            const schema = getSchema(ext);
            let json: JSONContent;
            if (legacy && typeof content === 'string') {
              json = generateJSON(content, ext);
            } else if (typeof content === 'object') {
              json = content;
            } else {
              json = { type: 'doc', content: [{ type: 'paragraph' }] };
            }
            prosemirrorJSONToYXmlFragment(schema, json, doc.getXmlFragment('default'));
          } catch (err) {
            console.warn('Failed to seed Yjs state from content', err);
          }
        }
      }
    }

    if (page.sharedRoom && cowork.isLive(page.id)) {
      void cowork.open(page.id, page.sharedRoom).then(
        (s) => {
          if (gone) return cowork.release(page.id);
          session = s;
          mount();
          // Being at the page keeps the session connected (or reconnects it).
          unwatch = s.watch(host);
        },
        (e) => ui.error(e),
      );
    } else {
      void api.getPageYjs(page.id).then(
        (buf) => {
          if (gone) return;
          if (buf && buf.byteLength > 0) {
            try {
              Y.applyUpdate(doc, new Uint8Array(buf));
            } catch (err) {
              console.warn('Failed to apply stored Yjs state', err);
            }
          }
          seedFromContent();
          mount();
        },
        () => {
          if (!gone) {
            seedFromContent();
            mount();
          }
        },
      );
    }

    const onSyncApplied = async (e: Event) => {
      const detail = (e as CustomEvent<{ changes?: { kind: string; id: string }[] }>).detail;
      const touchedThisPage = !detail?.changes || detail.changes.some((c) => c.kind === 'page' && c.id === page.id);
      if (touchedThisPage && !gone) {
        try {
          const buf = await api.getPageYjs(page.id);
          if (buf && buf.byteLength > 0) {
            const wasDirty = dirty;
            isRemoteSync = true;
            try {
              Y.applyUpdate(doc, new Uint8Array(buf), 'sync');
            } finally {
              if (!wasDirty) {
                dirty = false;
                clearTimeout(timer);
              }
              queueMicrotask(() => {
                isRemoteSync = false;
              });
            }
          }
        } catch (err) {
          console.warn('Failed to apply sync update to open editor', err);
        }
      }
    };
    window.addEventListener('td:sync-applied', onSyncApplied);

    const flushOnHide = () => document.visibilityState === 'hidden' && save();
    document.addEventListener('visibilitychange', flushOnHide);
    window.addEventListener('td:flush', save);
    // Quick Capture adding a to-do or page link to this page while it's open.
    const appendTodo = (e: Event) => {
      const { pageId, text } = (e as CustomEvent<{ pageId: string; text: string }>).detail;
      if (pageId !== page.id || !ed || ed.isDestroyed) return;
      const item = { type: 'taskItem', attrs: { checked: false }, content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] };
      ed.chain().insertContentAt(ed.state.doc.content.size, { type: 'taskList', content: [item] }).run();
    };
    const appendPageLink = (e: Event) => {
      const { pageId, targetId } = (e as CustomEvent<{ pageId: string; targetId: string }>).detail;
      if (pageId !== page.id || !ed || ed.isDestroyed) return;
      const isTask = !!databases.tasksDbId && store.byId.get(targetId)?.parentId === databases.tasksDbId;
      const blockType = isTask ? 'taskBlock' : 'pageLink';
      // If the editor only has an empty trailing paragraph, replace or remove it before inserting
      const doc = ed.state.doc;
      const lastChild = doc.lastChild;
      if (lastChild?.type.name === 'paragraph' && lastChild.content.size === 0) {
        const from = doc.content.size - lastChild.nodeSize;
        const to = doc.content.size;
        ed.chain().focus().deleteRange({ from, to }).insertContentAt(from, { type: blockType, attrs: { id: targetId } }).run();
      } else {
        ed.chain().insertContentAt(doc.content.size, { type: blockType, attrs: { id: targetId } }).run();
      }
    };
    window.addEventListener('td:append-todo', appendTodo);
    window.addEventListener('td:append-page-link', appendPageLink);
    return () => {
      gone = true;
      window.removeEventListener('td:sync-applied', onSyncApplied);
      document.removeEventListener('visibilitychange', flushOnHide);
      window.removeEventListener('td:flush', save);
      window.removeEventListener('td:append-todo', appendTodo);
      window.removeEventListener('td:append-page-link', appendPageLink);
      save();
      ed?.destroy();
      doc.destroy();
      ydoc = null;
      unwatch?.();
      if (session) cowork.release(page.id);
    };
  });

  // Live-apply the spellcheck preference.
  $effect(() => {
    const value = String(prefs.spellcheck);
    editor?.view.dom.setAttribute('spellcheck', value);
  });
</script>

<!-- --list-hint: the hint app.css shows in an empty list item (a CSS string, hence the quotes). -->
<div class="editor-host" bind:this={host} style:--list-hint={JSON.stringify(t('editor.placeholder.listItem'))}></div>
{#if editor}
  <BubbleMenu {editor} />
  <TableMenu {editor} />
{/if}
