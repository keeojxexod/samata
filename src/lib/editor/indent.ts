import { Extension } from '@tiptap/core';

/**
 * Outliner-style paragraph indentation.
 * Tab indents paragraphs, Shift-Tab (or Backspace at line start) outdents.
 * Enter on an indented line keeps the indent; on an empty indented line it outdents.
 */
export const Indent = Extension.create({
  name: 'indent',
  // Lower priority than list/codeBlock/table (priority 100) so they get the first chance at Tab.
  priority: 50,

  addOptions() {
    return {
      types: ['paragraph', 'heading', 'blockquote'],
      minLevel: 0,
      maxLevel: 8,
    };
  },

  addGlobalAttributes() {
    return [
      {
        types: this.options.types,
        attributes: {
          indent: {
            default: 0,
            parseHTML: (element) => {
              const attr = element.getAttribute('data-indent');
              return attr ? Math.max(0, parseInt(attr, 10) || 0) : 0;
            },
            renderHTML: (attributes) => {
              const indent = attributes.indent ?? 0;
              if (indent <= 0) return {};
              return {
                'data-indent': String(indent),
                style: `margin-left: ${indent * 28}px;`,
              };
            },
          },
        },
      },
    ];
  },

  addKeyboardShortcuts() {
    const types = this.options.types;
    const maxLevel = this.options.maxLevel;
    const minLevel = this.options.minLevel;

    const setIndent = (delta: number) => ({ state, view }: { state: any; view: any }) => {
      const { selection, doc } = state;
      const { from, to } = selection;
      const tr = state.tr;
      let modified = false;

      doc.nodesBetween(from, to, (node: any, pos: number) => {
        if (types.includes(node.type.name)) {
          const parentName = doc.resolve(pos).parent.type.name;
          if (parentName === 'taskItem' || parentName === 'listItem') return false;
          const current = node.attrs.indent ?? 0;
          const next = Math.min(maxLevel, Math.max(minLevel, current + delta));
          if (next !== current) {
            tr.setNodeMarkup(pos, undefined, {
              ...node.attrs,
              indent: next,
            });
            modified = true;
          }
          return false;
        }
        return true;
      });

      if (modified) {
        view.dispatch(tr);
        return true;
      }
      return false;
    };

    return {
      Tab: (ctx) => {
        if (setIndent(+1)(ctx.editor)) return true;
        return true; // Keep focus inside editor
      },
      'Shift-Tab': (ctx) => {
        if (setIndent(-1)(ctx.editor)) return true;
        return true; // Keep focus inside editor
      },
      Backspace: ({ editor }) => {
        const { state, view } = editor;
        const { selection } = state;
        if (!selection.empty) return false;
        const { $from } = selection;
        if ($from.parentOffset !== 0) return false;
        const parent = $from.parent;
        if (types.includes(parent.type.name) && (parent.attrs.indent ?? 0) > 0) {
          const pos = $from.before();
          view.dispatch(
            state.tr.setNodeMarkup(pos, undefined, {
              ...parent.attrs,
              indent: parent.attrs.indent - 1,
            })
          );
          return true;
        }
        return false;
      },
      Enter: ({ editor }) => {
        const { state, view } = editor;
        const { selection } = state;
        if (!selection.empty) return false;
        const { $from } = selection;
        const parent = $from.parent;
        if (!types.includes(parent.type.name)) return false;
        const indent = parent.attrs.indent ?? 0;
        if (indent <= 0) return false;

        // An empty indented block outdents on Enter
        if (parent.content.size === 0) {
          const pos = $from.before();
          view.dispatch(
            state.tr.setNodeMarkup(pos, undefined, {
              ...parent.attrs,
              indent: indent - 1,
            })
          );
          return true;
        }

        // A non-empty paragraph splits and inherits the indent
        if (parent.type.name === 'paragraph') {
          const tr = state.tr.split($from.pos, 1, [{ type: parent.type, attrs: { ...parent.attrs, indent } }]);
          view.dispatch(tr);
          return true;
        }

        return false;
      },
    };
  },
});

