import { TaskItem } from '@tiptap/extension-list';
import { Plugin, PluginKey, TextSelection, type Transaction } from '@tiptap/pm/state';
import { ySyncPluginKey } from '@tiptap/y-tiptap';
import { mount, unmount } from 'svelte';
import TaskItemCheck from './TaskItemCheck.svelte';
import { t } from '../i18n';

const VALID_STATUSES = new Set(['backlog', 'todo', 'in_progress', 'waiting', 'done', 'canceled']);
const DONE_STATUSES = new Set(['done', 'canceled']);
const CYCLE_STATUS: Record<string, string> = {
  todo: 'in_progress',
  in_progress: 'done',
  done: 'todo',
};

export function normalizeStatus(raw: unknown, checked: boolean): string {
  if (typeof raw === 'string' && VALID_STATUSES.has(raw)) return raw;
  return checked ? 'done' : 'todo';
}

function setTaskStatusAttrs(tr: Transaction, pos: number, attrs: Record<string, any>, nextStatus: string, now = Date.now()) {
  if (!attrs.id) tr.setNodeAttribute(pos, 'id', crypto.randomUUID());
  if (!attrs.createdAt) tr.setNodeAttribute(pos, 'createdAt', now);
  tr.setNodeAttribute(pos, 'status', nextStatus);
  tr.setNodeAttribute(pos, 'checked', DONE_STATUSES.has(nextStatus));
  tr.setNodeAttribute(pos, 'updatedAt', now);
}

export const CustomTaskItem = TaskItem.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      id: {
        default: null,
        keepOnSplit: false,
        parseHTML: (el: HTMLElement) => el.getAttribute('data-task-id') || null,
        renderHTML: (attrs: Record<string, any>) => (attrs.id ? { 'data-task-id': attrs.id } : {}),
      },
      status: {
        default: null,
        keepOnSplit: false,
        parseHTML: (el: HTMLElement) => {
          const s = el.getAttribute('data-status');
          if (s && VALID_STATUSES.has(s)) return s;
          const dc = el.getAttribute('data-checked');
          return dc === '' || dc === 'true' ? 'done' : null;
        },
        renderHTML: (attrs: Record<string, any>) => ({
          'data-status': normalizeStatus(attrs.status, !!attrs.checked),
        }),
      },
      createdAt: {
        default: null,
        keepOnSplit: false,
        parseHTML: (el: HTMLElement) => {
          const n = Number(el.getAttribute('data-created-at'));
          return Number.isFinite(n) && n > 0 ? n : null;
        },
        renderHTML: (attrs: Record<string, any>) => (attrs.createdAt ? { 'data-created-at': String(attrs.createdAt) } : {}),
      },
      updatedAt: {
        default: null,
        keepOnSplit: false,
        parseHTML: (el: HTMLElement) => {
          const n = Number(el.getAttribute('data-updated-at'));
          return Number.isFinite(n) && n > 0 ? n : null;
        },
        renderHTML: (attrs: Record<string, any>) => (attrs.updatedAt ? { 'data-updated-at': String(attrs.updatedAt) } : {}),
      },
      indent: {
        default: 0,
        keepOnSplit: true,
        parseHTML: (el: HTMLElement) => {
          const attr = el.getAttribute('data-indent');
          return attr ? Math.min(8, Math.max(0, parseInt(attr, 10) || 0)) : 0;
        },
        renderHTML: (attrs: Record<string, any>) => {
          const indent = Number(attrs.indent ?? 0);
          return indent > 0 ? { 'data-indent': String(indent), style: `margin-left: ${indent * 28}px;` } : {};
        },
      },
    };
  },

  addKeyboardShortcuts() {
    const findTaskContext = () => {
      const head = this.editor.state.selection.$from;
      let taskDepth = -1;
      let hasParentTask = false;
      for (let d = head.depth; d >= 1; d--) {
        const name = head.node(d).type.name;
        if (name === 'listItem' && taskDepth === -1) break;
        if (name === this.name) {
          if (taskDepth === -1) taskDepth = d;
          else {
            hasParentTask = true;
            break;
          }
        }
      }
      return taskDepth === -1 ? null : { depth: taskDepth, pos: head.before(taskDepth), node: head.node(taskDepth), hasParentTask };
    };

    const shiftTaskIndent = (delta: number) => {
      const { state, view } = this.editor;
      const { selection, doc } = state;
      const tr = state.tr;
      let modified = false;
      if (selection.empty) {
        const ctx = findTaskContext();
        if (!ctx) return false;
        const cur = Number(ctx.node.attrs.indent ?? 0);
        const next = Math.min(8, Math.max(0, cur + delta));
        if (next !== cur) {
          tr.setNodeAttribute(ctx.pos, 'indent', next);
          modified = true;
        }
      } else {
        doc.nodesBetween(selection.from, selection.to, (node, pos) => {
          if (node.type.name === this.name) {
            if (pos < selection.from && pos + node.nodeSize > selection.to) return true;
            const cur = Number(node.attrs.indent ?? 0);
            const next = Math.min(8, Math.max(0, cur + delta));
            if (next !== cur) {
              tr.setNodeAttribute(pos, 'indent', next);
              modified = true;
            }
            return false;
          }
          return true;
        });
      }
      if (modified) view.dispatch(tr);
      return modified;
    };

    const parentShortcuts = this.parent?.() ?? {};

    return {
      ...parentShortcuts,
      Tab: () => {
        if (!findTaskContext()) return false;
        shiftTaskIndent(+1);
        return true;
      },
      'Shift-Tab': () => {
        const ctx = findTaskContext();
        if (!ctx) return false;
        if (Number(ctx.node.attrs.indent ?? 0) > 0) {
          shiftTaskIndent(-1);
          return true;
        }
        if (ctx.hasParentTask) {
          this.editor.commands.liftListItem(this.name);
          return true;
        }
        return true;
      },
      Enter: (props) => {
        const { state, view } = this.editor;
        const { selection } = state;
        if (selection.empty) {
          const ctx = findTaskContext();
          if (ctx) {
            const indent = Number(ctx.node.attrs.indent ?? 0);
            if (indent > 0 && ctx.node.childCount === 1 && ctx.node.textContent.length === 0) {
              view.dispatch(state.tr.setNodeAttribute(ctx.pos, 'indent', indent - 1));
              return true;
            }
          }
        }
        return parentShortcuts.Enter?.(props) ?? this.editor.commands.splitListItem(this.name);
      },
      Backspace: () => {
        const { state, view } = this.editor;
        const { selection } = state;
        if (!selection.empty) return false;
        const head = selection.$from;
        if (head.parentOffset !== 0) return false;
        const ctx = findTaskContext();
        if (!ctx) return false;
        const indent = Number(ctx.node.attrs.indent ?? 0);
        if (indent > 0 && head.index(ctx.depth) === 0) {
          view.dispatch(state.tr.setNodeAttribute(ctx.pos, 'indent', indent - 1));
          return true;
        }
        return false;
      },
      Delete: () => {
        const { state, view } = this.editor;
        const { selection, doc } = state;
        if (!selection.empty) return false;
        const fromPos = selection.$from;
        if (!fromPos.parent.isTextblock || fromPos.parentOffset !== fromPos.parent.content.size) return false;
        const ctx = findTaskContext();
        if (!ctx) return false;
        // Intercept only at the end of the last block of the last taskItem before a sibling textblock,
        // preventing ProseMirror's deleteBarrier from wrapping that trailing block into a new taskItem.
        if (fromPos.index(ctx.depth) !== ctx.node.childCount - 1) return false;
        const listDepth = ctx.depth - 1;
        if (listDepth < 1 || fromPos.node(listDepth).type.name !== 'taskList') return false;
        const list = fromPos.node(listDepth);
        if (fromPos.index(listDepth) !== list.childCount - 1) return false;
        const cutPos = fromPos.after(listDepth);
        const after = doc.nodeAt(cutPos);
        if (!after || !after.isTextblock) return false;

        const tr = state.tr;
        if (after.content.size === 0) {
          tr.delete(cutPos, cutPos + after.nodeSize);
        } else {
          const joinPos = fromPos.pos;
          tr.delete(cutPos, cutPos + after.nodeSize);
          tr.insert(joinPos, after.content);
          tr.setSelection(TextSelection.create(tr.doc, joinPos));
        }
        view.dispatch(tr.scrollIntoView());
        return true;
      },
      'Mod-Enter': () => {
        const ctx = findTaskContext();
        if (ctx) {
          const curStatus = normalizeStatus(ctx.node.attrs.status, !!ctx.node.attrs.checked);
          const nextStatus = CYCLE_STATUS[curStatus] ?? 'todo';
          return this.editor
            .chain()
            .command(({ tr }) => {
              setTaskStatusAttrs(tr, ctx.pos, ctx.node.attrs, nextStatus);
              return true;
            })
            .run();
        }
        const head = this.editor.state.selection.$from;
        const paraIndent = Number(head.parent.attrs?.indent ?? 0);
        const ok = this.editor.chain().focus().toggleTaskList().run();
        if (ok && paraIndent > 0) {
          const nextCtx = findTaskContext();
          if (nextCtx) {
            this.editor.commands.command(({ tr }) => {
              tr.setNodeAttribute(nextCtx.pos, 'indent', Math.min(8, paraIndent));
              const firstChild = nextCtx.node.firstChild;
              if (firstChild && Number(firstChild.attrs?.indent ?? 0) > 0) {
                tr.setNodeAttribute(nextCtx.pos + 1, 'indent', 0);
              }
              return true;
            });
          }
        }
        return ok;
      },
    };
  },

  addProseMirrorPlugins() {
    return [
      ...(this.parent?.() ?? []),
      new Plugin({
        key: new PluginKey('taskItemMeta'),
        props: {
          handleDOMEvents: {
            cut: (view) => {
              const sel = view.state.selection;
              const fromPos = sel.$from;
              const toPos = sel.$to;
              if (
                fromPos.sameParent(toPos) &&
                fromPos.parentOffset === 0 &&
                toPos.parentOffset === toPos.parent.content.size &&
                toPos.parent.content.size > 0
              ) {
                for (let d = fromPos.depth; d >= 1; d--) {
                  if (fromPos.node(d).type.name === 'taskItem') {
                    queueMicrotask(() => {
                      if (!this.editor.isDestroyed && this.editor.state.selection.$from.parent.content.size === 0) {
                        this.editor.commands.liftListItem('taskItem');
                      }
                    });
                    break;
                  }
                }
              }
              return false;
            },
          },
        },
        view: (initialView) => {
          const prevTexts = new Map<string, string>();
          const dirtyIds = new Set<string>();
          let timer: ReturnType<typeof setTimeout> | undefined;
          let destroyed = false;

          const snapshot = (doc: typeof initialView.state.doc) => {
            prevTexts.clear();
            doc.descendants((node) => {
              if (node.type.name === 'taskItem' && node.attrs.id) {
                prevTexts.set(String(node.attrs.id), node.textContent);
              }
              return true;
            });
          };
          snapshot(initialView.state.doc);

          const syncMeta = () => {
            timer = undefined;
            if (destroyed) return;
            const ystate = ySyncPluginKey.getState(initialView.state);
            if (ystate?.binding && (ystate.binding.prosemirrorView === null || ystate.binding.projectionError !== null)) {
              return;
            }

            const now = Date.now();
            const seen = new Set<string>();
            const tr = initialView.state.tr;
            let touched = false;

            initialView.state.doc.descendants((node, pos) => {
              if (node.type.name !== 'taskItem') return true;
              const curId = node.attrs.id as string | null;
              const curCreated = node.attrs.createdAt as number | null;
              const curUpdated = node.attrs.updatedAt as number | null;

              if (!curId || seen.has(curId)) {
                const id = crypto.randomUUID();
                seen.add(id);
                prevTexts.set(id, node.textContent);
                tr.setNodeAttribute(pos, 'id', id);
                if (!curCreated) tr.setNodeAttribute(pos, 'createdAt', now);
                tr.setNodeAttribute(pos, 'updatedAt', now);
                touched = true;
                return true;
              }

              seen.add(curId);
              if (!curCreated) {
                tr.setNodeAttribute(pos, 'createdAt', curUpdated ?? now);
                touched = true;
              }
              if (dirtyIds.has(curId) || !curUpdated) {
                tr.setNodeAttribute(pos, 'updatedAt', now);
                touched = true;
              }
              prevTexts.set(curId, node.textContent);
              return true;
            });

            dirtyIds.clear();
            if (!touched) return;
            tr.setMeta('addToHistory', false);
            initialView.dispatch(tr);
          };

          const schedule = (delay: number) => {
            clearTimeout(timer);
            timer = setTimeout(syncMeta, delay);
          };

          return {
            update(view, prevState) {
              if (view.state.doc === prevState.doc) return;
              const ystate = ySyncPluginKey.getState(view.state);
              if (ystate?.isChangeOrigin) {
                snapshot(view.state.doc);
                dirtyIds.clear();
                return;
              }

              const seen = new Set<string>();
              let needsImmediate = false;
              let textChanged = false;

              view.state.doc.descendants((node) => {
                if (node.type.name !== 'taskItem') return true;
                const id = node.attrs.id as string | null;
                if (!id || seen.has(id) || !node.attrs.createdAt || !node.attrs.updatedAt) {
                  needsImmediate = true;
                  if (id) seen.add(id);
                  return true;
                }
                seen.add(id);
                const prev = prevTexts.get(id);
                if (prev !== undefined && prev !== node.textContent) {
                  dirtyIds.add(id);
                  prevTexts.set(id, node.textContent);
                  textChanged = true;
                } else if (prev === undefined) {
                  prevTexts.set(id, node.textContent);
                }
                return true;
              });

              if (needsImmediate) schedule(0);
              else if (textChanged) schedule(150);
            },
            destroy() {
              destroyed = true;
              clearTimeout(timer);
            },
          };
        },
      }),
    ];
  },

  addNodeView() {
    return ({ node, HTMLAttributes, getPos, editor }) => {
      const listItem = document.createElement('li');
      const label = document.createElement('label');
      const content = document.createElement('div');
      label.contentEditable = 'false';

      const applyAttrs = (n: typeof node) => {
        const status = normalizeStatus(n.attrs.status, !!n.attrs.checked);
        const checked = n.attrs.status ? DONE_STATUSES.has(status) : !!n.attrs.checked;
        listItem.dataset.type = this.name;
        listItem.dataset.checked = String(checked);
        listItem.dataset.status = status;
        const indent = Number(n.attrs.indent ?? 0);
        if (indent > 0) {
          listItem.dataset.indent = String(indent);
          listItem.style.marginLeft = `${indent * 28}px`;
        } else {
          delete listItem.dataset.indent;
          listItem.style.marginLeft = '';
        }
        if (n.attrs.id) listItem.dataset.taskId = String(n.attrs.id);
        else delete listItem.dataset.taskId;
        label.setAttribute(
          'aria-label',
          n.textContent ? t('editor.taskCheckbox', { text: n.textContent }) : t('editor.taskCheckboxEmpty'),
        );
        return status;
      };

      const checkProps = $state({
        status: applyAttrs(node),
        editable: editor.isEditable,
        onselect: (nextStatus: string) => {
          if (!editor.isEditable || typeof getPos !== 'function') return;
          const pos = getPos();
          if (typeof pos !== 'number') return;
          const cur = editor.state.doc.nodeAt(pos);
          if (!cur || cur.type.name !== 'taskItem') return;
          editor
            .chain()
            .command(({ tr }) => {
              setTaskStatusAttrs(tr, pos, cur.attrs, nextStatus);
              return true;
            })
            .run();
        },
      });

      const app = mount(TaskItemCheck, { target: label, props: checkProps });

      Object.entries(this.options.HTMLAttributes ?? {}).forEach(([k, v]) => {
        if (v !== null && v !== undefined) listItem.setAttribute(k, String(v));
      });
      Object.entries(HTMLAttributes ?? {}).forEach(([k, v]) => {
        if (v !== null && v !== undefined && k !== 'data-checked' && k !== 'data-status' && k !== 'data-task-id') {
          listItem.setAttribute(k, String(v));
        }
      });

      listItem.append(label, content);

      return {
        dom: listItem,
        contentDOM: content,
        update: (updated) => {
          if (updated.type.name !== this.name) return false;
          checkProps.status = applyAttrs(updated);
          checkProps.editable = editor.isEditable;
          return true;
        },
        destroy: () => {
          void unmount(app);
        },
        ignoreMutation: (mutation) => {
          return !content.contains(mutation.target);
        },
      };
    };
  },
});
