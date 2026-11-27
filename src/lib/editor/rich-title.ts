import type { JSONContent } from '@tiptap/core';
import type { Node as PmNode } from '@tiptap/pm/model';

/** Returns true if an inline content array contains marks or non-text nodes (mentions, math, etc.). */
export function hasRichInline(content?: JSONContent[]): boolean {
  if (!content || content.length === 0) return false;
  return content.some((n) => n.type !== 'text' || (Array.isArray(n.marks) && n.marks.length > 0));
}

/** Builds a TipTap doc for a TitleEditor from plain `title` and optional `titleRich` JSON. */
export function titleDocFromMeta(title: string, titleRich?: string): JSONContent {
  if (titleRich) {
    try {
      const parsed = JSON.parse(titleRich) as JSONContent;
      if (parsed && parsed.type === 'doc' && Array.isArray(parsed.content) && parsed.content.length > 0) {
        return parsed;
      }
    } catch {
      // fall through to plain title
    }
  }
  if (title) {
    return { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: title }] }] };
  }
  return { type: 'doc', content: [{ type: 'paragraph' }] };
}

/** Returns TipTap inline JSON content array for a TaskBlock from plain `title` and optional `titleRich`. */
export function inlineContentFromMeta(title: string, titleRich?: string): JSONContent[] {
  const doc = titleDocFromMeta(title, titleRich);
  return doc.content?.[0]?.content ?? [];
}

/** Extracts plain `title` and optional `titleRich` JSON from a single textblock node (paragraph or taskBlock). */
export function extractTitleFromNode(node: PmNode): { title: string; titleRich: string } {
  const title = node.textContent.replace(/\s+/g, ' ');
  const json = node.toJSON() as JSONContent;
  const content = json.content ?? [];
  const titleRich = hasRichInline(content)
    ? JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content }] })
    : '';
  return { title, titleRich };
}
