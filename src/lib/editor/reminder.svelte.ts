import { Node, mergeAttributes } from '@tiptap/core';
import { mount, unmount } from 'svelte';
import ReminderChip from './ReminderChip.svelte';
import { clock } from '../clock.svelte';
import { formatReminderAt, nextReminderOccurrence } from '../dates';
import type { Repeat } from '../types';
import { ui } from '../ui.svelte';

function normRepeat(v: unknown): Repeat {
  return v === 'daily' || v === 'weekly' || v === 'monthly' ? v : 'none';
}

/** Inline reminder chip with clickable date + time + repeat editing (`YYYY-MM-DDTHH:MM`). */
export const Reminder = Node.create({
  name: 'reminder',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: false,

  addAttributes: () => ({
    at: {
      default: '',
      parseHTML: (el: HTMLElement) => el.getAttribute('data-at') || '',
      renderHTML: (attrs: Record<string, any>) => (attrs.at ? { 'data-at': attrs.at } : {}),
    },
    repeat: {
      default: 'none',
      parseHTML: (el: HTMLElement) => normRepeat(el.getAttribute('data-repeat')),
      renderHTML: (attrs: Record<string, any>) => {
        const repeat = normRepeat(attrs.repeat);
        return repeat !== 'none' ? { 'data-repeat': repeat } : {};
      },
    },
    until: {
      default: null,
      parseHTML: (el: HTMLElement) => el.getAttribute('data-until') || null,
      renderHTML: (attrs: Record<string, any>) =>
        normRepeat(attrs.repeat) !== 'none' && attrs.until ? { 'data-until': attrs.until } : {},
    },
  }),

  parseHTML: () => [{ tag: 'span[data-reminder]' }],

  renderHTML({ HTMLAttributes }) {
    return ['span', mergeAttributes(HTMLAttributes, { 'data-reminder': '' })];
  },

  renderText: ({ node }) => {
    const at = String(node.attrs.at ?? '');
    const repeat = normRepeat(node.attrs.repeat);
    const until = typeof node.attrs.until === 'string' ? node.attrs.until : null;
    const shown = repeat === 'none' ? at : (nextReminderOccurrence(at, repeat, until, clock.today, clock.time) ?? at);
    return formatReminderAt(shown, clock.today);
  },

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const dom = document.createElement('span');
      dom.className = 'inline-reminder';
      dom.contentEditable = 'false';

      const applyPatch = (nextAt: string, repeat: Repeat, until: string | null) => {
        const pos = typeof getPos === 'function' ? getPos() : null;
        if (typeof pos !== 'number' || editor.isDestroyed) return;
        editor
          .chain()
          .focus()
          .command(({ tr }) => {
            tr.setNodeAttribute(pos, 'at', nextAt);
            tr.setNodeAttribute(pos, 'repeat', repeat);
            tr.setNodeAttribute(pos, 'until', repeat === 'none' ? null : until);
            return true;
          })
          .run();
      };

      const props = $state<{
        at: string;
        repeat: Repeat;
        until: string | null;
        onEdit: (anchor: HTMLElement) => void;
      }>({
        at: String(node.attrs.at ?? ''),
        repeat: normRepeat(node.attrs.repeat),
        until: typeof node.attrs.until === 'string' ? node.attrs.until : null,
        onEdit: (anchor: HTMLElement) => {
          ui.pickDate(
            anchor,
            (nextAt) => applyPatch(nextAt, props.repeat, props.until),
            props.at,
            {
              withTime: true,
              repeat: props.repeat,
              until: props.until,
              onPickReminder: ({ at, repeat, until }) => applyPatch(at, repeat, until),
              onRemove: () => {
                const pos = typeof getPos === 'function' ? getPos() : null;
                if (typeof pos !== 'number' || editor.isDestroyed) return;
                const n = editor.state.doc.nodeAt(pos);
                if (!n) return;
                editor
                  .chain()
                  .focus()
                  .command(({ tr }) => {
                    tr.delete(pos, pos + n.nodeSize);
                    return true;
                  })
                  .run();
              },
              onCancel: () => {
                if (!editor.isDestroyed) editor.commands.focus();
              },
            },
          );
        },
      });

      const chip = mount(ReminderChip, { target: dom, props });

      return {
        dom,
        update: (updated) => {
          if (updated.type.name !== 'reminder') return false;
          props.at = String(updated.attrs.at ?? '');
          props.repeat = normRepeat(updated.attrs.repeat);
          props.until = typeof updated.attrs.until === 'string' ? updated.attrs.until : null;
          return true;
        },
        destroy: () => void unmount(chip),
        ignoreMutation: () => true,
      };
    };
  },
});
