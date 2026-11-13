import { Node, mergeAttributes } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { mount, unmount } from 'svelte';
import DatabaseBlock from '../db/DatabaseBlock.svelte';
import { t } from '../i18n';
import { store } from '../store.svelte';
import { shortId } from '../db/schema';
import type { DbView } from '../types';

/**
 * A database shown inside a page: its views, rows and toolbar, live. The
 * block remembers which view it shows and its custom view settings; the database
 * itself lives on (in the sidebar) if the block is deleted.
 */
export const DatabaseNode = Node.create({
  name: 'databaseBlock',
  group: 'block',
  atom: true,
  selectable: true,
  draggable: true,

  addAttributes: () => ({
    id: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute('data-database'),
      renderHTML: (attrs: Record<string, any>) => ({ 'data-database': attrs.id }),
    },
    title: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute('data-title'),
      renderHTML: (attrs: Record<string, any>) => (attrs.title ? { 'data-title': attrs.title } : {}),
    },
    view: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute('data-view'),
      renderHTML: (attrs: Record<string, any>) => (attrs.view ? { 'data-view': attrs.view } : {}),
    },
    views: {
      default: null,
      parseHTML: (el: HTMLElement) => {
        try {
          const raw = el.getAttribute('data-views');
          return raw ? JSON.parse(raw) : null;
        } catch {
          return null;
        }
      },
      renderHTML: (attrs: Record<string, any>) => (attrs.views ? { 'data-views': JSON.stringify(attrs.views) } : {}),
    },
  }),
  parseHTML: () => [{ tag: 'div[data-database]' }],
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes)];
  },
  renderText: ({ node }) => (node.attrs.title as string | null) || store.byId.get(node.attrs.id)?.title || t('blocks.database.fallbackTitle'),

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement('div');
      dom.className = 'database-block';
      dom.contentEditable = 'false';
      const props = $state({
        id: node.attrs.id as string,
        title: (node.attrs.title as string | null) ?? null,
        view: (node.attrs.view as string | null) ?? null,
        views: (node.attrs.views as DbView[] | null) ?? null,
        ontitle: (title: string) => {
          props.title = title;
          const pos = typeof getPos === 'function' ? getPos() : undefined;
          if (pos === undefined || editor.isDestroyed) return;
          const current = editor.state.doc.nodeAt(pos);
          if (!current) return;
          editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, title }));
        },
        onview: (view: string) => {
          props.view = view;
          const pos = typeof getPos === 'function' ? getPos() : undefined;
          if (pos === undefined || editor.isDestroyed) return;
          const current = editor.state.doc.nodeAt(pos);
          if (!current) return;
          editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, view }));
        },
        onviews: (views: DbView[]) => {
          props.views = views;
          const pos = typeof getPos === 'function' ? getPos() : undefined;
          if (pos === undefined || editor.isDestroyed) return;
          const current = editor.state.doc.nodeAt(pos);
          if (!current) return;
          editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, views: JSON.parse(JSON.stringify(views)) }));
        },
      });
      const app = mount(DatabaseBlock, { target: dom, props });
      return {
        dom,
        update: (updated) => {
          if (updated.type.name !== 'databaseBlock' || updated.attrs.id !== props.id) return false;
          if (updated.attrs.title !== undefined && updated.attrs.title !== props.title) {
            props.title = updated.attrs.title ?? null;
          }
          if (updated.attrs.view !== undefined && updated.attrs.view !== props.view) {
            props.view = updated.attrs.view ?? null;
          }
          if (updated.attrs.views !== undefined && JSON.stringify(updated.attrs.views) !== JSON.stringify(props.views)) {
            props.views = updated.attrs.views ?? null;
          }
          return true;
        },
        // Everything inside is the database's: typing, clicks, paste, drags.
        stopEvent: () => true,
        ignoreMutation: () => true,
        destroy: () => void unmount(app),
      };
    };
  },

  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey('databaseBlockUniqueViews'),
        appendTransaction: (transactions, _old, state) => {
          if (!transactions.some((tx) => tx.docChanged)) return null;
          const seen = new Set<string>();
          const fix: { pos: number; views: DbView[]; view: string | null }[] = [];
          state.doc.descendants((node, pos) => {
            if (node.type.name !== 'databaseBlock') return true;
            const views = node.attrs.views as DbView[] | null;
            if (!views || !views.length) return false;
            let hasCollision = false;
            for (const v of views) {
              if (seen.has(v.id)) {
                hasCollision = true;
                break;
              }
            }
            if (hasCollision) {
              const idMap = new Map<string, string>();
              const newViews: DbView[] = views.map((v) => {
                const newId = shortId();
                idMap.set(v.id, newId);
                seen.add(newId);
                return { ...JSON.parse(JSON.stringify(v)), id: newId };
              });
              const currentActive = node.attrs.view as string | null;
              const newActive = currentActive && idMap.has(currentActive) ? idMap.get(currentActive)! : (newViews[0]?.id ?? null);
              fix.push({ pos, views: newViews, view: newActive });
            } else {
              for (const v of views) seen.add(v.id);
            }
            return false;
          });
          if (!fix.length) return null;
          const tr = state.tr;
          for (const item of fix) {
            tr.setNodeAttribute(item.pos, 'views', item.views);
            tr.setNodeAttribute(item.pos, 'view', item.view);
          }
          return tr;
        },
      }),
    ];
  },
});
