import { Extension, type Editor, type Range } from '@tiptap/core';
import type { ResolvedPos } from '@tiptap/pm/model';
import { PluginKey } from '@tiptap/pm/state';
import Suggestion, { type SuggestionMatch } from '@tiptap/suggestion';
import { api } from '../api';
import { clock } from '../clock.svelte';
import { databases } from '../databases.svelte';
import { formatDate } from '../dates';
import { t, type MessageKey } from '../i18n';
import { KINDS, fileKind, library } from '../library.svelte';
import { planner } from '../planner.svelte';
import { store } from '../store.svelte';
import type { PageMeta, SearchHit } from '../types';
import type { MentionKind } from './page-link';
import { rankGroups, suggestionRenderer, mentionPluginKey, shouldShowSuggestion, type MenuEntry } from './suggestion.svelte';
import { inlineContentFromMeta } from './rich-title';

/** The "@" and "#" menu's sections and what each is called. */
const GROUP_LABELS = {
  pages: 'blocks.mention.groups.pages',
  events: 'blocks.mention.groups.events',
  files: 'blocks.mention.groups.files',
  create: 'blocks.mention.groups.create',
} satisfies Record<string, MessageKey>;

function insertMention(editor: Editor, range: Range | null, id: string, kind: MentionKind) {
  const isTask = kind === 'page' && !!databases.tasksDbId && store.byId.get(id)?.parentId === databases.tasksDbId;
  if (isTask && range) {
    const $from = editor.state.doc.resolve(range.from);
    const isSolo = $from.parent.type.name === 'paragraph' && $from.parent.content.size === (range.to - range.from);
    if (isSolo) {
      const p = store.byId.get(id);
      const inlineContent = inlineContentFromMeta(p?.title ?? '', p?.titleRich);
      const paraFrom = $from.before();
      const paraTo = $from.after();
      editor
        .chain()
        .focus()
        .deleteRange({ from: paraFrom, to: paraTo })
        .insertContentAt(paraFrom, {
          type: 'taskBlock',
          attrs: { id },
          ...(inlineContent.length ? { content: inlineContent } : {}),
        })
        .run();
      return;
    }
  }
  const content = [{ type: 'mention', attrs: { id, kind } }, { type: 'text', text: ' ' }];
  const chain = editor.chain().focus();
  if (range) chain.insertContentAt(range, content).run();
  else chain.insertContent(content).run();
}

/**
 * Matches either "@" or "#" suggestion triggers with spaces allowed.
 */
function findMentionMatch(config: {
  allowSpaces: boolean;
  allowedPrefixes: string[] | null;
  startOfLine: boolean;
  $position: ResolvedPos;
}): SuggestionMatch {
  const { allowSpaces, allowedPrefixes, startOfLine, $position } = config;
  const prefix = startOfLine ? '^' : '';
  const regexp = allowSpaces
    ? new RegExp(`${prefix}[@#].*?(?=\\s[@#]|$)`, 'gm')
    : new RegExp(`${prefix}(?:^)?(?:[@#])[^\\s@#]*`, 'gm');
  const suffix = /\s[@#]$/;

  const text = $position.nodeBefore?.isText ? $position.nodeBefore.text : null;
  if (!text) return null;

  const textFrom = $position.pos - text.length;
  const matches = Array.from(text.matchAll(regexp));

  for (let i = matches.length - 1; i >= 0; i--) {
    const match = matches[i];
    if (!match || match.input === undefined || match.index === undefined) continue;

    const matchPrefix = match.input.slice(Math.max(0, match.index - 1), match.index);
    const matchPrefixIsAllowed = new RegExp(`^[${allowedPrefixes?.join('') ?? ''}\0]?$`).test(matchPrefix);
    if (allowedPrefixes !== null && !matchPrefixIsAllowed) continue;

    const from = textFrom + match.index;
    let to = from + match[0].length;
    let matchedText = match[0];

    if (allowSpaces && suffix.test(text.slice(to - 1, to + 1))) {
      matchedText += ' ';
      to += 1;
    }

    if (from < $position.pos && to >= $position.pos) {
      return {
        range: { from, to },
        query: matchedText.slice(1),
        text: matchedText,
      };
    }
  }

  return null;
}

/**
 * "@" and "#" link to anything in the workspace: pages, events and
 * files. When searching, searches across page titles, full content, and database fields.
 * With no query it offers recent pages and upcoming events.
 */
export const MentionSuggest = Extension.create({
  name: 'mentionSuggest',
  addProseMirrorPlugins() {
    return [
      Suggestion<MenuEntry, MenuEntry>({
        editor: this.editor,
        pluginKey: mentionPluginKey,
        char: '@',
        allowSpaces: true,
        findSuggestionMatch: findMentionMatch,
        allow: ({ state, range }) => !state.doc.resolve(range.from).parent.type.spec.code,
        shouldShow: ({ editor, transaction, range }) =>
          shouldShowSuggestion(mentionPluginKey, editor, transaction, range),
        items: async ({ query }) => {
          const q = query.trim();
          const qLower = q.toLowerCase();
          const qStripped = qLower.replace(/^[@#]/, '').trim();

          if (!q) {
            const pages: MenuEntry[] = store.all
              .filter((p) => !p.deletedAt && p.id !== store.currentId)
              .sort((a, b) => b.updatedAt - a.updatedAt)
              .slice(0, 5)
              .map((p) => {
                const path = store.ancestors(p.id).map((a) => a.title || t('common.untitled'));
                return {
                  id: p.id,
                  title: p.title || t('common.untitled'),
                  description: path.length ? path.join(' / ') : undefined,
                  emoji: p.icon || undefined,
                  icon: p.icon ? undefined : (p.kind === 'database' ? 'database' : (p.parentId === databases.tasksDbId ? 'check-square' : 'page')),
                  group: 'pages',
                  groupLabel: t(GROUP_LABELS.pages),
                  run: (editor, range) => insertMention(editor, range, p.id, 'page'),
                };
              });

            const events: MenuEntry[] = planner.liveEvents
              .filter((e) => e.endDate >= clock.today)
              .sort((a, b) => a.startDate.localeCompare(b.startDate))
              .slice(0, 2)
              .map((e) => ({
                id: `e:${e.id}`,
                title: e.title || t('common.untitled'),
                description: e.repeat !== 'none' ? t('blocks.mention.eventRepeats', { date: formatDate(e.startDate) }) : formatDate(e.startDate),
                icon: 'calendar',
                group: 'events',
                groupLabel: t(GROUP_LABELS.events),
                run: (editor, range) => insertMention(editor, range, e.id, 'event'),
              }));

            const files: MenuEntry[] = library.live.slice(0, 2).map((f) => ({
              id: `f:${f.id}`,
              title: f.name,
              description: KINDS[fileKind(f)].label,
              icon: KINDS[fileKind(f)].icon,
              group: 'files',
              groupLabel: t(GROUP_LABELS.files),
              run: (editor, range) => insertMention(editor, range, f.id, 'file'),
            }));

            return [...pages, ...events, ...files];
          }

          // Full-text content search via backend SQLite FTS
          let backendHits: SearchHit[] = [];
          try {
            backendHits = await api.search(q, 30);
          } catch {
            backendHits = [];
          }

          // Database properties/fields search
          const dbRows = databases.findRows(q, 10);
          const rowMatchMap = new Map<string, { desc: string; text: string }>();
          for (const { row, prop, text } of dbRows) {
            if (row.id === store.currentId) continue;
            const dbTitle = store.byId.get(row.dbId)?.title || t('common.untitledDatabase');
            const desc = t('onboarding.search.rowPath', { database: dbTitle, property: prop.name, value: text });
            rowMatchMap.set(row.id, { desc, text: `${prop.name} ${text}` });
          }

          const hitMap = new Map<string, SearchHit>();
          for (const h of backendHits) {
            hitMap.set(h.id, h);
          }

          const seen = new Set<string>();
          const candidatePages: PageMeta[] = [];

          // 1. In-memory pages matching title, tags, content hits, or row properties
          for (const p of store.all) {
            if (p.deletedAt || p.id === store.currentId) continue;
            const titleLower = (p.title || '').toLowerCase();
            const tagMatch = p.tags?.some((t) => t.toLowerCase().includes(qLower) || (qStripped && t.toLowerCase().includes(qStripped)));
            const titleMatch = titleLower.includes(qLower) || (qStripped && titleLower.includes(qStripped));
            const isHit = hitMap.has(p.id);
            const isRowMatch = rowMatchMap.has(p.id);

            if (titleMatch || tagMatch || isHit || isRowMatch) {
              seen.add(p.id);
              candidatePages.push(p);
            }
          }

          // 2. Any additional hit from backend search not yet seen
          for (const h of backendHits) {
            if (h.id === store.currentId || seen.has(h.id)) continue;
            const p = store.byId.get(h.id);
            if (p && !p.deletedAt) {
              seen.add(p.id);
              candidatePages.push(p);
            }
          }

          // 3. Any additional database row not yet seen
          for (const { row } of dbRows) {
            if (row.id === store.currentId || seen.has(row.id)) continue;
            const p = store.byId.get(row.id);
            if (p && !p.deletedAt) {
              seen.add(p.id);
              candidatePages.push(p);
            }
          }

          const pages: MenuEntry[] = candidatePages.map((p) => {
            const hit = hitMap.get(p.id);
            const rowMatch = rowMatchMap.get(p.id);
            const cleanSnippet = hit?.snippet ? hit.snippet.replace(/[\u0001\u0002]/g, '').trim() : '';
            const path = store.ancestors(p.id).map((a) => a.title || t('common.untitled')).join(' / ');
            const tagText = p.tags?.length ? p.tags.map((t) => `#${t} ${t}`).join(' ') : '';
            const rowText = rowMatch?.text ?? '';

            let description: string | undefined;
            if (rowMatch) {
              description = rowMatch.desc;
            } else if (cleanSnippet) {
              description = path ? `${path} — ${cleanSnippet}` : cleanSnippet;
            } else if (path) {
              description = path;
            }

            const matchBonus = hit || rowMatch ? q : '';
            const keywords = `${path} ${cleanSnippet} ${rowText} ${tagText} ${matchBonus}`.trim();

            return {
              id: p.id,
              title: p.title || t('common.untitled'),
              description,
              emoji: p.icon || undefined,
              icon: p.icon ? undefined : (p.kind === 'database' ? 'database' : (p.parentId === databases.tasksDbId ? 'check-square' : 'page')),
              group: 'pages',
              groupLabel: t(GROUP_LABELS.pages),
              keywords,
              run: (editor, range) => insertMention(editor, range, p.id, 'page'),
            };
          });

          const events: MenuEntry[] = planner.liveEvents.map((e) => ({
            id: `e:${e.id}`,
            title: e.title || t('common.untitled'),
            description: e.repeat !== 'none' ? t('blocks.mention.eventRepeats', { date: formatDate(e.startDate) }) : formatDate(e.startDate),
            icon: 'calendar',
            group: 'events',
            groupLabel: t(GROUP_LABELS.events),
            keywords: `${e.location} ${e.notes} ${e.tags.map((tag) => `#${tag} ${tag}`).join(' ')}`.trim(),
            run: (editor, range) => insertMention(editor, range, e.id, 'event'),
          }));

          const files: MenuEntry[] = library.live.map((f) => ({
            id: `f:${f.id}`,
            title: f.name,
            description: KINDS[fileKind(f)].label,
            icon: KINDS[fileKind(f)].icon,
            group: 'files',
            groupLabel: t(GROUP_LABELS.files),
            keywords: KINDS[fileKind(f)].label,
            run: (editor, range) => insertMention(editor, range, f.id, 'file'),
          }));

          const results: MenuEntry[] = rankGroups([[pages, 8], [events, 3], [files, 3]], q);

          results.push({
            id: '__page__',
            title: t('blocks.mention.newPage', { query: q }),
            description: t('blocks.mention.newPageHint'),
            icon: 'page-plus',
            group: 'create',
            groupLabel: t(GROUP_LABELS.create),
            run: (editor, range) => {
              editor.chain().focus().deleteRange(range).run();
              void store.create(null, { open: false, title: q }).then((meta) => {
                if (meta && !editor.isDestroyed) insertMention(editor, null, meta.id, 'page');
              });
            },
          });

          return results;
        },
        command: ({ editor, range, props }) => props.run(editor, range),
        render: suggestionRenderer(t('blocks.mention.nothingFound')),
      }),
    ];
  },
});
