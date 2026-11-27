import { Node, mergeAttributes } from '@tiptap/core';
import type { Node as PmNode } from '@tiptap/pm/model';
import { mount, unmount } from 'svelte';
import TaskBlock from './TaskBlock.svelte';
import { databases } from '../databases.svelte';
import { store } from '../store.svelte';
import { ui } from '../ui.svelte';
import { t } from '../i18n';
import { mentionPluginKey } from './suggestion.svelte';
import { extractTitleFromNode } from './rich-title';

function dismissEmptyTask(editor: any, pos: number, node: PmNode) {
  const id = node.attrs.id as string;
  editor
    .chain()
    .focus()
    .deleteRange({ from: pos, to: pos + node.nodeSize })
    .insertContentAt(pos, { type: 'paragraph' })
    .setTextSelection(pos + 1)
    .run();

  const row = databases.rows[id];
  const meta = store.byId.get(id);
  const hasCustomCells = row?.cells && Object.keys(row.cells).some((k) => k !== 'status' || (row.cells[k] !== 'todo' && row.cells[k] !== null));
  if (!meta?.title && !hasCustomCells) {
    void store.deleteForever(id);
  } else {
    void store.trashPage(id);
  }
}

/**
 * An interactive task item shown inside a page: native ProseMirror inline
 * textblock (supports bold, italic, links, @mentions, #tags) with checkbox,
 * status, due date, priority, and link to task page.
 */
export const TaskNode = Node.create({
  name: 'taskBlock',
  group: 'block',
  content: 'inline*',
  defining: true,
  selectable: true,
  draggable: false,

  addAttributes: () => ({
    id: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute('data-task-id'),
      renderHTML: (attrs: Record<string, any>) => ({ 'data-task-id': attrs.id }),
    },
  }),

  parseHTML: () => [{ tag: 'div[data-task-block]' }],

  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-task-block': '' }), 0];
  },

  renderText: ({ node }) => node.textContent || store.byId.get(node.attrs.id)?.title || t('database.templates.tasks.props.title'),

  addKeyboardShortcuts() {
    return {
      Enter: ({ editor }) => {
        const { state } = editor;
        const sel = state.selection;
        const head = sel.$head;
        if (head.parent.type.name !== 'taskBlock') return false;
        if (mentionPluginKey.getState(state)?.active) return false;

        const pos = head.before();
        const current = head.parent;
        const id = current.attrs.id as string;

        if (sel.empty && current.content.size === 0) {
          dismissEmptyTask(editor, pos, current);
          return true;
        }

        // Flush current task title immediately before creating the next task
        const { title, titleRich } = extractTitleFromNode(current);
        store.update(id, { title, titleRich }, { immediate: true });

        const insertPos = pos + current.nodeSize;
        void (async () => {
          const dbId = databases.tasksDbId ?? (await databases.ensureTasksDatabase());
          if (!dbId || editor.isDestroyed) return;
          const newRow = await databases.addRow(dbId, { title: '', cells: { status: 'todo' } });
          if (!newRow || editor.isDestroyed) return;
          const livePos = Math.min(insertPos, editor.state.doc.content.size);
          editor
            .chain()
            .focus()
            .insertContentAt(livePos, {
              type: 'taskBlock',
              attrs: { id: newRow.id },
            })
            .setTextSelection(livePos + 1)
            .run();
          ui.focusTaskId = newRow.id;
        })();

        return true;
      },
      Backspace: ({ editor }) => {
        const { state } = editor;
        const sel = state.selection;
        const head = sel.$head;
        if (!sel.empty || head.parent.type.name !== 'taskBlock') return false;
        if (head.parent.content.size === 0) {
          dismissEmptyTask(editor, head.before(), head.parent);
          return true;
        }
        if (head.parentOffset === 0) {
          // Keep taskBlock intact when backspacing at offset 0 of a non-empty task
          return true;
        }
        return false;
      },
    };
  },

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement('div');
      dom.className = 'task-block-wrapper';

      const contentDOM = document.createElement('div');
      contentDOM.className = 'task-content-dom';

      let currentNode = node;
      const id = node.attrs.id as string;

      const app = mount(TaskBlock, {
        target: dom,
        props: {
          id,
          editor,
          contentDOM,
          getPos: () => (typeof getPos === 'function' ? getPos() : 0),
          getNode: () => currentNode,
        },
      });

      return {
        dom,
        contentDOM,
        update: (updated) => {
          if (updated.type.name !== 'taskBlock' || updated.attrs.id !== id) return false;
          currentNode = updated;
          return true;
        },
        destroy: () => void unmount(app),
        ignoreMutation: (mutation) => {
          return !contentDOM.contains(mutation.target) && mutation.target !== contentDOM;
        },
        stopEvent: (event) => {
          const target = event.target as HTMLElement | null;
          if (!target) return false;
          if (contentDOM.contains(target)) return false;
          if (target.closest('button, input, .popover, .option-picker, [role="dialog"]')) {
            return true;
          }
          return false;
        },
        selectNode: () => {
          if (typeof getPos === 'function' && !editor.isDestroyed) {
            const p = getPos();
            if (typeof p === 'number') {
              editor.commands.focus(p + currentNode.content.size + 1);
            }
          }
        },
      };
    };
  },
});
