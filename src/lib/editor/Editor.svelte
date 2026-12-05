<script lang="ts">
  import { Editor, getSchema, generateJSON, type JSONContent } from '@tiptap/core';
  import { Selection, TextSelection, NodeSelection } from '@tiptap/pm/state';
  import { prosemirrorJSONToYXmlFragment } from '@tiptap/y-tiptap';
  import { onMount, untrack } from 'svelte';
  import * as Y from 'yjs';
  import { api, normalizeFileUrl } from '../api';
  import { prefs } from '../prefs.svelte';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import type { Page, PagePatch, DbView } from '../types';
  import { databases, VIEW_NAMES, createDefaultView } from '../databases.svelte';
  import { shortId } from '../db/schema';
  import { insertUploads } from './images';
  import { blockMenuItems } from './blocks';
  import { buildExtensions } from './extensions';
  import { titleOf, type MentionKind } from './page-link';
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
    onmaterialize,
  }: {
    page: Page;
    onstats?: (words: number) => void;
    /** Whether the page body is empty (told on start and as it changes). */
    onempty?: (empty: boolean) => void;
    onfocusTitle?: () => void;
    /** Promotes an unsaved draft (e.g. a daily note) into a persisted page and returns its new id. */
    onmaterialize?: (content: string, text: string) => Promise<string | null>;
  } = $props();

  let host: HTMLDivElement;
  let editor = $state<Editor | null>(null);
  let ydoc: Y.Doc | null = null;
  let isRemoteSync = false;
  let mounted = false;
  let destroyed = false;
  let materializedId = '';
  let materializing: Promise<void> | null = null;

  const SAVE_DELAY = 350;
  let dirty = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** Converts legacy taskBlock nodes into standard taskList -> taskItem nodes cleanly. */
  function legacyTaskText(node: JSONContent): string {
    const id = String(node.attrs?.id ?? '');
    const metaTitle = id ? store.byId.get(id)?.title ?? '' : '';
    if (node.content?.length) {
      const inner = node.content
        .map((n) => {
          if (n.type === 'text') return n.text ?? '';
          if (n.type === 'mention') return titleOf(String(n.attrs?.id ?? ''), (n.attrs?.kind as MentionKind) || 'page');
          if (n.type === 'inlineMath') return `$${String(n.attrs?.latex ?? '')}$`;
          return '';
        })
        .join('')
        .replace(/[\r\n\t]+/g, ' ');
      if (inner) return inner;
    }
    return metaTitle;
  }

  /** Fixes stored image URLs and migrates legacy taskBlock nodes into taskList/taskItem. */
  function normalize(node: JSONContent) {
    if (node.type === 'image' && typeof node.attrs?.src === 'string') {
      node.attrs.src = normalizeFileUrl(node.attrs.src);
    }
    if (Array.isArray(node.content)) {
      node.content = node.content.map((child) => {
        if (child.type === 'taskBlock') {
          const text = legacyTaskText(child);
          return {
            type: 'taskList',
            content: [
              {
                type: 'taskItem',
                attrs: { id: crypto.randomUUID(), checked: false, status: 'todo' },
                content: [{ type: 'paragraph', content: text ? [{ type: 'text', text }] : [] }],
              },
            ],
          };
        }
        normalize(child);
        return child;
      });
    }
  }

  /** Migrates any legacy taskBlock Y.XmlElements into taskList -> taskItem before mounting. */
  function sanitizeYTaskBlocks(root: Y.XmlFragment | Y.XmlElement, yDocument: Y.Doc) {
    const extractPlain = (el: Y.XmlElement): string => {
      let plain = '';
      for (const child of el.toArray()) {
        if (child instanceof Y.XmlText) {
          for (const op of child.toDelta()) {
            if (typeof op.insert === 'string') plain += op.insert;
          }
        } else if (child instanceof Y.XmlElement) {
          if (child.nodeName === 'mention') {
            plain += titleOf(String(child.getAttribute('id') ?? ''), (child.getAttribute('kind') as MentionKind) || 'page');
          } else if (child.nodeName === 'inlineMath') {
            plain += `$${String(child.getAttribute('latex') ?? '')}$`;
          } else {
            plain += extractPlain(child);
          }
        }
      }
      return plain.replace(/[\r\n\t]+/g, ' ');
    };

    const replacements: { parent: Y.XmlFragment | Y.XmlElement; index: number; text: string }[] = [];
    const walk = (container: Y.XmlFragment | Y.XmlElement) => {
      const items = container.toArray();
      for (let i = 0; i < items.length; i++) {
        const child = items[i];
        if (!(child instanceof Y.XmlElement)) continue;
        if (child.nodeName === 'taskBlock') {
          const idAttr = child.getAttribute('id');
          const text = extractPlain(child) || (idAttr ? store.byId.get(idAttr)?.title ?? '' : '');
          replacements.push({ parent: container, index: i, text });
        } else {
          walk(child);
        }
      }
    };
    walk(root);
    if (!replacements.length) return;
    yDocument.transact(() => {
      for (let k = replacements.length - 1; k >= 0; k--) {
        const { parent, index, text } = replacements[k];
        parent.delete(index, 1);
        const list = new Y.XmlElement('taskList');
        const item = new Y.XmlElement('taskItem');
        item.setAttribute('id', crypto.randomUUID());
        item.setAttribute('checked', false as any);
        item.setAttribute('status', 'todo');
        const para = new Y.XmlElement('paragraph');
        if (text) para.insert(0, [new Y.XmlText(text)]);
        item.insert(0, [para]);
        list.insert(0, [item]);
        parent.insert(index, [list]);
      }
    });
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

  /** The search text and content JSON last sent; avoids redundant writes and prop mutation. */
  let savedText: string | undefined;
  let savedContent = untrack(() => page.content);

  function save() {
    clearTimeout(timer);
    if (!dirty || !editor || editor.isDestroyed || isRemoteSync || !mounted) return;
    const pid = page.id || materializedId;
    if (page.deletedAt || (pid && store.byId.get(pid)?.deletedAt)) return;
    if (!pid) {
      if (!onmaterialize) return;
      if (materializing) return;
      if (editor.isEmpty) {
        dirty = false;
        return;
      }
      dirty = false;
      const json = editor.getJSON();
      const newContent = JSON.stringify(json);
      const text = editor.getText({ blockSeparator: '\n' });
      savedText = text;
      savedContent = newContent;
      materializing = onmaterialize(newContent, text)
        .then((newId) => {
          if (!newId || destroyed) return;
          materializedId = newId;
          window.dispatchEvent(new CustomEvent('td:reminders-changed'));
          if (ydoc) {
            try {
              const update = Y.encodeStateAsUpdate(ydoc);
              api.savePageYjs(newId, update).catch((e) => {
                console.warn('Failed to save Yjs state', e);
              });
            } catch (e) {
              console.warn('Failed to encode Yjs state', e);
            }
          }
          if (dirty) save();
        })
        .finally(() => {
          materializing = null;
        });
      return;
    }
    dirty = false;
    const json = editor.getJSON();
    const newContent = JSON.stringify(json);
    if (newContent === savedContent) return;
    const patch: PagePatch = { content: newContent };
    // Formatting, moving blocks and ticking boxes don't change the words.
    const text = editor.getText({ blockSeparator: '\n' });
    if (text !== savedText) patch.text = savedText = text;
    store.update(pid, patch, { immediate: true });
    savedContent = newContent;
    if (ydoc) {
      try {
        const update = Y.encodeStateAsUpdate(ydoc);
        api.savePageYjs(pid, update).catch((e) => {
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

  $effect(() => {
    const ed = editor;
    const target = ui.focusNode;
    if (!ed || ed.isDestroyed || !target) return;
    ui.focusNode = null;
    let foundPos: number | null = null;
    ed.state.doc.descendants((node, pos) => {
      if (foundPos !== null) return false;
      if (target.type === 'task' && node.type.name === 'taskItem' && node.attrs?.id === target.id) {
        foundPos = Math.min(pos + 2, ed.state.doc.content.size);
        return false;
      }
      if (target.type === 'mention' && (node.type.name === 'mention' || node.type.name === 'pageLink') && node.attrs?.id === target.targetId) {
        foundPos = Math.min(pos + node.nodeSize, ed.state.doc.content.size);
        return false;
      }
      if (target.type === 'reminder' && node.type.name === 'reminder') {
        if (!target.time || node.attrs?.time === target.time) {
          foundPos = Math.min(pos + node.nodeSize, ed.state.doc.content.size);
          return false;
        }
      }
      return true;
    });
    if (foundPos === null) return;
    const pos = foundPos;
    requestAnimationFrame(() => {
      if (ed.isDestroyed) return;
      const sel = TextSelection.near(ed.state.doc.resolve(pos));
      ed.view.dispatch(ed.state.tr.setSelection(sel).scrollIntoView());
      ed.view.focus();
      try {
        const dom = ed.view.domAtPos(pos).node;
        const el = dom instanceof Element ? dom : dom.parentElement;
        el?.scrollIntoView({ block: 'center', behavior: 'smooth' });
      } catch {
        /* fallback to ProseMirror scrollIntoView */
      }
    });
  });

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

  /** Inserts files dropped onto the page outside the ProseMirror surface. */
  export function insertDroppedFiles(files: File[]) {
    if (!editor || editor.isDestroyed || !files.length) return;
    void insertUploads(editor, files);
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
          const delay = !(page.id || materializedId) ? 100 : SAVE_DELAY;
          timer = setTimeout(() => {
            save();
            stats();
          }, delay);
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

    if (!page.id) {
      seedFromContent();
      sanitizeYTaskBlocks(doc.getXmlFragment('default'), doc);
      mount();
    } else if (page.sharedRoom && cowork.isLive(page.id)) {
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
          sanitizeYTaskBlocks(doc.getXmlFragment('default'), doc);
          mount();
        },
        () => {
          if (!gone) {
            seedFromContent();
            sanitizeYTaskBlocks(doc.getXmlFragment('default'), doc);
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
              sanitizeYTaskBlocks(doc.getXmlFragment('default'), doc);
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
      // If the editor only has an empty trailing paragraph, replace or remove it before inserting
      const doc = ed.state.doc;
      const lastChild = doc.lastChild;
      if (lastChild?.type.name === 'paragraph' && lastChild.content.size === 0) {
        const from = doc.content.size - lastChild.nodeSize;
        const to = doc.content.size;
        ed.chain().focus().deleteRange({ from, to }).insertContentAt(from, { type: 'pageLink', attrs: { id: targetId } }).run();
      } else {
        ed.chain().insertContentAt(doc.content.size, { type: 'pageLink', attrs: { id: targetId } }).run();
      }
    };
    const updateInlineTask = (e: Event) => {
      const detail = (e as CustomEvent<{
        pageId: string;
        taskId?: string;
        index: number;
        status?: string;
        text?: string;
        handled?: boolean;
      }>).detail;
      if (detail.pageId !== page.id || !ed || ed.isDestroyed) return;
      const findMatch = (byId: boolean) => {
        let foundPos: number | null = null;
        let foundNode: any = null;
        let at = 0;
        ed!.state.doc.descendants((node, pos) => {
          if (foundPos !== null) return false;
          if (node.type.name !== 'taskItem') return true;
          const itemId = String(node.attrs.id ?? '');
          const hit = byId
            ? Boolean(detail.taskId && itemId === detail.taskId)
            : at === detail.index;
          if (hit) {
            foundPos = pos;
            foundNode = node;
            return false;
          }
          at++;
          return true;
        });
        return foundPos !== null ? { pos: foundPos, node: foundNode } : null;
      };
      const match = (detail.taskId ? findMatch(true) : null) ?? findMatch(false);
      if (!match) return;
      const now = Date.now();
      const tr = ed.state.tr;
      const { pos, node } = match;
      if (!node.attrs.createdAt) tr.setNodeAttribute(pos, 'createdAt', now);
      tr.setNodeAttribute(pos, 'updatedAt', now);
      if (detail.status !== undefined) {
        tr.setNodeAttribute(pos, 'status', detail.status);
        tr.setNodeAttribute(pos, 'checked', detail.status === 'done' || detail.status === 'canceled');
      }
      if (detail.text !== undefined) {
        const firstChild = node.firstChild;
        if (firstChild && firstChild.type.name === 'paragraph') {
          const from = pos + 2;
          const to = from + firstChild.content.size;
          if (detail.text) tr.replaceWith(from, to, ed.state.schema.text(detail.text));
          else tr.delete(from, to);
        }
      }
      ed.view.dispatch(tr);
      dirty = true;
      save();
      detail.handled = true;
    };
    window.addEventListener('td:append-todo', appendTodo);
    window.addEventListener('td:append-page-link', appendPageLink);
    window.addEventListener('td:update-inline-task', updateInlineTask);
    return () => {
      gone = true;
      destroyed = true;
      window.removeEventListener('td:sync-applied', onSyncApplied);
      document.removeEventListener('visibilitychange', flushOnHide);
      window.removeEventListener('td:flush', save);
      window.removeEventListener('td:append-todo', appendTodo);
      window.removeEventListener('td:append-page-link', appendPageLink);
      window.removeEventListener('td:update-inline-task', updateInlineTask);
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
