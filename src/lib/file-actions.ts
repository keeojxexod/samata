/** Context menu for a library file, shared by Files, previews and pages. */

import type { Editor } from '@tiptap/core';
import { fileUrl } from './api';
import { library } from './library.svelte';
import { store } from './store.svelte';
import { ui, type MenuItem } from './ui.svelte';
import { t } from './i18n';
import type { FileMeta } from './types';

export type FileViewMode = 'chip' | 'card' | 'image';

export async function renameFile(id: string) {
  const f = library.byId.get(id);
  if (!f) return;
  const res = await ui.prompt({ title: t('pages.file.renameTitle'), value: f.name, confirmLabel: t('common.actions.rename'), icon: 'file', select: 'stem' });
  if (res) await library.rename(id, res.value);
}

export function fileMenuItems(id: string, trashOpts?: { currentPageId?: string | null; onTrashed?: () => void }): MenuItem[] {
  const f = library.byId.get(id);
  if (!f) return [];
  return [
    { label: t('pages.file.openInDefaultApp'), icon: 'external', disabled: f.missing, action: () => void library.open(id) },
    { label: t('pages.showInFolder'), icon: 'folder', disabled: f.missing, action: () => void library.reveal(id) },
    { separator: true },
    { label: t('common.actions.moveToTrash'), icon: 'trash', danger: true, action: () => void library.trash(id, trashOpts) },
  ];
}

export function editorFileMenuItems(
  id: string,
  currentView: FileViewMode,
  onSwitch: (view: FileViewMode) => void,
  onRemove?: () => void,
): MenuItem[] {
  const f = library.byId.get(id);
  if (!f) return [];
  const viewItems: MenuItem[] = [
    { label: t('pages.file.viewChip'), icon: 'tag', checked: currentView === 'chip', action: () => onSwitch('chip') },
    { label: t('pages.file.viewCard'), icon: 'file', checked: currentView === 'card', action: () => onSwitch('card') },
  ];
  if (f.mime.startsWith('image/')) {
    viewItems.push({ label: t('pages.file.viewImage'), icon: 'image', checked: currentView === 'image', action: () => onSwitch('image') });
  }
  return [...viewItems, { separator: true }, ...fileMenuItems(id, { currentPageId: store.currentId, onTrashed: onRemove })];
}

/** Removes a file node at `pos` from the editor. */
export function removeFileNode(editor: Editor, pos: number) {
  if (editor.isDestroyed) return;
  const node = editor.state.doc.nodeAt(pos);
  if (!node) return;
  editor.chain().focus().deleteRange({ from: pos, to: pos + node.nodeSize }).run();
}

/** Switches a file reference node in the editor between chip, card, and image. */
export function switchFileNodeView(editor: Editor, pos: number, file: FileMeta, target: FileViewMode) {
  if (editor.isDestroyed) return;
  const { state } = editor;
  const node = state.doc.nodeAt(pos);
  if (!node) return;

  if (target === 'chip') {
    if (node.type.name === 'mention') return;
    editor
      .chain()
      .focus()
      .insertContentAt(
        { from: pos, to: pos + node.nodeSize },
        { type: 'paragraph', content: [{ type: 'mention', attrs: { id: file.id, kind: 'file' } }] },
      )
      .run();
    return;
  }

  const blockNode =
    target === 'image'
      ? { type: 'image', attrs: { src: fileUrl(file.stored), alt: file.name.replace(/\.[^.]+$/, '') } }
      : { type: 'fileBlock', attrs: { id: file.id } };

  if (node.type.name === 'mention') {
    const $pos = state.doc.resolve(pos);
    const parent = $pos.parent;
    const onlyThisMention =
      parent.type.name === 'paragraph' &&
      parent.content.content.every((c) => c === node || (c.isText && !c.text?.trim()));
    if (onlyThisMention) {
      const from = $pos.before();
      const to = $pos.after();
      editor.chain().focus().insertContentAt({ from, to }, blockNode).run();
    } else {
      const after = $pos.after();
      editor
        .chain()
        .focus()
        .deleteRange({ from: pos, to: pos + node.nodeSize })
        .insertContentAt(after - node.nodeSize, blockNode)
        .run();
    }
    return;
  }

  if ((target === 'card' && node.type.name === 'fileBlock') || (target === 'image' && node.type.name === 'image')) {
    return;
  }
  editor.chain().focus().insertContentAt({ from: pos, to: pos + node.nodeSize }, blockNode).run();
}
