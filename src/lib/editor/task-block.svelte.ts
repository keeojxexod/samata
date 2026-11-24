import { Node, mergeAttributes } from '@tiptap/core';
import { mount, unmount } from 'svelte';
import TaskBlock from './TaskBlock.svelte';
import { store } from '../store.svelte';
import { t } from '../i18n';

/**
 * An interactive task item shown inside a page: title, checkbox, status,
 * due date, priority, and link to task page.
 */
export const TaskNode = Node.create({
  name: 'taskBlock',
  group: 'block',
  atom: true,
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
    return ['div', mergeAttributes(HTMLAttributes, { 'data-task-block': '' })];
  },

  renderText: ({ node }) => store.byId.get(node.attrs.id)?.title || t('database.templates.tasks.props.title'),

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement('div');
      dom.className = 'task-block-wrapper';
      dom.contentEditable = 'false';
      const id = node.attrs.id as string;
      const app = mount(TaskBlock, {
        target: dom,
        props: {
          id,
          editor,
          getPos: () => (typeof getPos === 'function' ? getPos() : 0),
        },
      });
      return {
        dom,
        update: (updated) => {
          if (updated.type.name !== 'taskBlock' || updated.attrs.id !== id) return false;
          return true;
        },
        destroy: () => void unmount(app),
        selectNode: () => {
          const input = dom.querySelector<HTMLInputElement>('.task-input');
          if (input && document.activeElement !== input) {
            input.focus();
          }
        },
        stopEvent: () => true,
        ignoreMutation: () => true,
      };
    };
  },
});
