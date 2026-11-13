/**
 * Ways to start an empty page: meeting notes, project outline, checklist, etc.
 * Each is editor JSON, plus a title and line icon for a page
 * that has none yet.
 */

import type { JSONContent } from '@tiptap/core';
import { lineIcon } from '../page-icon';
import { t } from '../i18n';

export interface Starter {
  key: string;
  label: string;
  icon: string;
  /** Shown on hover. */
  hint: string;
  /** A title for a page that has none (today's date is filled in). */
  title: (date: string) => string;
  content: () => JSONContent[];
}

const text = (value: string): JSONContent => ({ type: 'text', text: value });
const heading = (value: string, level = 2): JSONContent => ({ type: 'heading', attrs: { level }, content: [text(value)] });
const paragraph = (value = ''): JSONContent => (value ? { type: 'paragraph', content: [text(value)] } : { type: 'paragraph' });
const bullets = (...items: string[]): JSONContent => ({
  type: 'bulletList',
  content: items.map((item) => ({ type: 'listItem', content: [paragraph(item)] })),
});
const todos = (...items: string[]): JSONContent => ({
  type: 'taskList',
  content: items.map((item) => ({ type: 'taskItem', attrs: { checked: false }, content: [paragraph(item)] })),
});

export const STARTERS: Starter[] = [
  {
    key: 'meeting',
    label: 'Meeting Notes',
    icon: lineIcon('notebook-pen', 'blue'),
    hint: 'Capture attendees, agenda, and action items',
    title: (date) => `Meeting (${date})`,
    content: () => [
      heading('Attendees'),
      bullets(''),
      heading('Agenda & Notes'),
      bullets(''),
      heading('Action Items'),
      todos(''),
    ],
  },
  {
    key: 'project',
    label: 'Project Plan',
    icon: lineIcon('folder-kanban', 'purple'),
    hint: 'Outline project goals, scope, and milestones',
    title: () => 'Project Plan',
    content: () => [
      heading('Objectives & Goals'),
      paragraph(),
      heading('Scope & Deliverables'),
      bullets(''),
      heading('Milestones & Tasks'),
      todos(''),
    ],
  },
  {
    key: 'checklist',
    label: t('editor.starters.checklist.label'),
    icon: lineIcon('list-checks', 'green'),
    hint: t('editor.starters.checklist.hint'),
    title: () => t('editor.starters.checklist.title'),
    content: () => [todos('')],
  },
];
