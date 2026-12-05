import { Extension, type Editor } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { fileUrl } from '../api';
import { t } from '../i18n';
import { library, pickFiles } from '../library.svelte';
import { ui } from '../ui.svelte';
import type { FileMeta } from '../types';

const MAX_IMAGE_MB = 25;
const MAX_IMAGE_BYTES = MAX_IMAGE_MB * 1024 * 1024;

export async function pickImageFile(): Promise<File | null> {
  return (await pickFiles({ multiple: false, accept: 'image/*' }))[0] ?? null;
}

/** The node that shows a library file in a page: images inline, others as cards. */
export function fileNode(f: FileMeta) {
  return f.mime.startsWith('image/')
    ? { type: 'image', attrs: { src: fileUrl(f.stored), alt: f.name.replace(/\.[^.]+$/, '') } }
    : { type: 'fileBlock', attrs: { id: f.id } };
}

/** Inserts library files at `pos` (or the selection). */
export function insertFiles(editor: Editor, files: FileMeta[], pos?: number) {
  if (editor.isDestroyed || !files.length) return;
  const nodes = files.map(fileNode);
  if (pos === undefined) editor.chain().focus().insertContent(nodes).run();
  else editor.chain().focus().insertContentAt(pos, nodes).run();
}

/** Inserts library files as inline file link chips (`mention` kind="file"). */
export function insertFileChips(editor: Editor, files: FileMeta[], pos?: number) {
  if (editor.isDestroyed || !files.length) return;
  const nodes = files.flatMap((f) => [
    { type: 'mention', attrs: { id: f.id, kind: 'file' } },
    { type: 'text', text: ' ' },
  ]);
  if (pos === undefined) editor.chain().focus().insertContent(nodes).run();
  else editor.chain().focus().insertContentAt(pos, nodes).run();
}

function removeNodeById(editor: Editor, nodeType: string, id: string) {
  if (editor.isDestroyed) return;
  let found: { from: number; to: number } | null = null;
  editor.state.doc.descendants((node, pos) => {
    if (found) return false;
    if (node.type.name === nodeType && node.attrs?.id === id) {
      found = { from: pos, to: pos + node.nodeSize };
      return false;
    }
    return true;
  });
  if (found) {
    const { from, to } = found;
    editor.view.dispatch(editor.state.tr.delete(from, to));
  }
}

function replaceFileBlockWithImage(editor: Editor, id: string, meta: FileMeta) {
  if (editor.isDestroyed) return;
  let found: { from: number; to: number } | null = null;
  editor.state.doc.descendants((node, pos) => {
    if (found) return false;
    if (node.type.name === 'fileBlock' && node.attrs?.id === id) {
      found = { from: pos, to: pos + node.nodeSize };
      return false;
    }
    return true;
  });
  if (found) {
    const { from, to } = found;
    editor.chain().insertContentAt({ from, to }, fileNode(meta)).run();
  }
}

/**
 * Adds files from the computer to the library, immediately inserting pending
 * cards that animate while copying and continue even if the user switches pages.
 */
export async function insertUploads(editor: Editor, files: File[], pos?: number) {
  const ok = files.filter((f) => {
    if (f.type.startsWith('image/') && f.size > MAX_IMAGE_BYTES) {
      ui.toast(t('blocks.images.tooLarge', { size: t('common.units.megabytes', { size: MAX_IMAGE_MB }) }));
      return false;
    }
    return true;
  });
  if (!ok.length) return;
  const { items, done } = library.upload(ok, ({ id, meta, error }) => {
    if (error) removeNodeById(editor, 'fileBlock', id);
    else if (meta?.mime.startsWith('image/')) replaceFileBlockWithImage(editor, id, meta);
  });
  if (!editor.isDestroyed && items.length) {
    const nodes = items.map((item) => ({ type: 'fileBlock', attrs: { id: item.id } }));
    if (pos === undefined) editor.chain().focus().insertContent(nodes).run();
    else editor.chain().focus().insertContentAt(pos, nodes).run();
  }
  await done;
}

/**
 * Adds files from the computer to the library, immediately inserting pending
 * inline file chips that animate while copying and continue even if the user switches pages.
 */
export async function insertUploadChips(editor: Editor, files: File[], pos?: number) {
  if (!files.length) return;
  const { items, done } = library.upload(files, ({ id, error }) => {
    if (error) removeNodeById(editor, 'mention', id);
  });
  if (!editor.isDestroyed && items.length) {
    const nodes = items.flatMap((item) => [
      { type: 'mention', attrs: { id: item.id, kind: 'file' } },
      { type: 'text', text: ' ' },
    ]);
    if (pos === undefined) editor.chain().focus().insertContent(nodes).run();
    else editor.chain().focus().insertContentAt(pos, nodes).run();
  }
  await done;
}

/** Saves an image into the library and inserts it at `pos`. */
export async function insertImage(editor: Editor, file: File, pos?: number) {
  if (file.type.startsWith('image/')) await insertUploads(editor, [file], pos);
}

/** Handles files pasted or dropped into the editor: images and any other file. */
export const ImageDrop = Extension.create({
  name: 'imageDrop',
  addProseMirrorPlugins() {
    const editor = this.editor;
    const files = (list?: FileList | null) => Array.from(list ?? []);
    return [
      new Plugin({
        key: new PluginKey('imageDrop'),
        props: {
          handlePaste(_view, event) {
            const list = files(event.clipboardData?.files);
            if (list.length === 0) return false;
            event.preventDefault();
            void insertUploads(editor, list);
            return true;
          },
          handleDrop(view, event, _slice, moved) {
            if (moved) return false;
            const list = files(event.dataTransfer?.files);
            if (list.length === 0) return false;
            event.preventDefault();
            const at = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
            void insertUploads(editor, list, at);
            return true;
          },
        },
      }),
    ];
  },
});
