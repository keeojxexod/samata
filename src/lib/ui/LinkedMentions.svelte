<script lang="ts">
  /** Pages that link to this page, assignment, event or file ("Linked from"). */
  import PageIcon from '../components/PageIcon.svelte';
  import Icon from '../components/Icon.svelte';
  import { api } from '../api';
  import { clock } from '../clock.svelte';
  import { pageDisplayTitle } from '../dates';
  import { t } from '../i18n';
  import { store } from '../store.svelte';
  import { ui } from '../ui.svelte';
  import type { PageMeta } from '../types';

  let { id, inSheet = false }: { id: string; inSheet?: boolean } = $props();

  let ids = $state<string[]>([]);
  let snippets = $state<Record<string, string>>({});

  function findSnippet(docNode: unknown, targetId: string, targetTitle: string): string | null {
    function stringifyBlock(node: any): string {
      if (!node) return '';
      if (node.type === 'text') return node.text || '';
      if (node.type === 'hardBreak') return '\n';
      if (node.type === 'mention' || node.type === 'pageLink') {
        const target = store.byId.get(node.attrs?.id);
        const name = node.attrs?.id === targetId ? targetTitle : (pageDisplayTitle(target, clock.today) || '...');
        return `[[${name}]]`;
      }
      if (Array.isArray(node.content)) {
        const sep = ['bulletList', 'orderedList', 'taskList', 'listItem', 'taskItem'].includes(node.type) ? '\n' : '';
        return node.content.map(stringifyBlock).filter(Boolean).join(sep);
      }
      return '';
    }

    function hasTarget(node: any): boolean {
      if (!node) return false;
      if ((node.type === 'mention' || node.type === 'pageLink') && node.attrs?.id === targetId) return true;
      if (Array.isArray(node.content)) return node.content.some(hasTarget);
      return false;
    }

    function hasTrailingText(node: any): boolean {
      if (!node || !Array.isArray(node.content)) return false;
      let lastTargetIdx = -1;
      for (let k = 0; k < node.content.length; k++) {
        const child = node.content[k];
        if ((child.type === 'mention' || child.type === 'pageLink') && child.attrs?.id === targetId) {
          lastTargetIdx = k;
        }
      }
      if (lastTargetIdx === -1) {
        for (let k = 0; k < node.content.length; k++) {
          if (hasTarget(node.content[k])) {
            let after = '';
            for (let m = k + 1; m < node.content.length; m++) {
              after += stringifyBlock(node.content[m]);
            }
            if (after.trim()) return true;
            return hasTrailingText(node.content[k]);
          }
        }
        return false;
      }
      let afterStr = '';
      for (let k = lastTargetIdx + 1; k < node.content.length; k++) {
        afterStr += stringifyBlock(node.content[k]);
      }
      return afterStr.trim().length > 0;
    }

    function searchInBlocks(blocks: any[]): string | null {
      if (!Array.isArray(blocks)) return null;
      for (let i = 0; i < blocks.length; i++) {
        const block = blocks[i];
        if (!hasTarget(block)) continue;

        // If block is a container whose children are blocks, search inside its content first
        const isContainer = ['blockquote', 'callout', 'detailsContent', 'details', 'bulletList', 'orderedList', 'taskList', 'listItem', 'taskItem'].includes(block.type);
        if (isContainer && Array.isArray(block.content)) {
          const inner = searchInBlocks(block.content);
          if (inner) return inner;
        }

        // If the link is in the current block and has NO text after it in this block,
        // and there are NO empty lines between the current block and the next block,
        // output the text of the next block.
        const hasAfter = hasTrailingText(block);
        if (!hasAfter) {
          const nextBlock = blocks[i + 1];
          if (nextBlock) {
            const nextText = stringifyBlock(nextBlock).trim();
            if (nextText) {
              const parentIndent = block.attrs?.indent ?? 0;
              const nextIndent = nextBlock.attrs?.indent ?? 0;
              const subTexts = [nextText];

              if (nextIndent > parentIndent) {
                for (let j = i + 2; j < blocks.length; j++) {
                  const foll = blocks[j];
                  const follText = stringifyBlock(foll).trim();
                  if (!follText) break;
                  const follIndent = foll.attrs?.indent ?? 0;
                  if (follIndent > parentIndent) {
                    subTexts.push(follText);
                  } else {
                    break;
                  }
                }
              }

              return subTexts.join('\n');
            }
          }
        }

        const selfText = stringifyBlock(block).trim();
        if (selfText) return selfText;
      }
      return null;
    }

    function search(node: any): string | null {
      if (!node) return null;
      if (Array.isArray(node.content)) {
        const res = searchInBlocks(node.content);
        if (res) return res;
        for (const child of node.content) {
          const cRes = search(child);
          if (cRes) return cRes;
        }
      }
      return null;
    }

    try {
      const raw = typeof docNode === 'string' ? JSON.parse(docNode) : docNode;
      return search(raw);
    } catch {
      return null;
    }
  }

  $effect(() => {
    const pageMeta = store.byId.get(id);
    if (!inSheet && pageMeta && pageMeta.showBacklinks === false) {
      ids = [];
      snippets = {};
      return;
    }
    const target = id;
    let cancelled = false;
    void store
      .flush()
      .then(() => api.backlinks(target))
      .then(async (list) => {
        if (cancelled) return;
        ids = list;
        if (!list.length) {
          snippets = {};
          return;
        }
        const targetTitle = pageDisplayTitle(pageMeta, clock.today) || t('common.untitled');
        try {
          const contents = await api.pageContents(list);
          if (cancelled) return;
          const map: Record<string, string> = {};
          for (const item of contents) {
            const snip = findSnippet(item.content, target, targetTitle);
            if (snip) map[item.id] = snip;
          }
          snippets = map;
        } catch {}
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  const pages = $derived(ids.map((pid) => store.byId.get(pid)).filter((p): p is PageMeta => !!p && !p.deletedAt));

  function open(pid: string) {
    ui.assignmentSheet = null;
    ui.eventSheet = null;
    ui.focusNode = { type: 'mention', targetId: id };
    store.open(pid);
  }

  function pathOf(pid: string) {
    return store
      .ancestors(pid)
      .map((a) => pageDisplayTitle(a, clock.today) || t('common.untitled'))
      .join(' / ');
  }
</script>

{#if pages.length}
  <section class="backlinks" class:in-sheet={inSheet}>
    <h3 class="group-title">
      <span class="head"><Icon name="backlink" size={14} stroke={2} /> {t('sheets.backlinks.linkedFrom', { count: pages.length })}</span>
    </h3>
    <div class="group">
      {#each pages as p (p.id)}
        <button class="group-row link" onclick={() => open(p.id)}>
          <span class="icon">{#if p.icon}<PageIcon icon={p.icon} />{:else}<Icon name="page" size={16} />{/if}</span>
          <span class="text">
            <span class="title">{pageDisplayTitle(p, clock.today) || t('common.untitled')}</span>
            {#if pathOf(p.id)}<span class="path">{pathOf(p.id)}</span>{/if}
            {#if snippets[p.id]}<span class="snippet">{snippets[p.id]}</span>{/if}
          </span>
          <Icon name="chevron-right" size={14} stroke={2} />
        </button>
      {/each}
    </div>
  </section>
{/if}

<style>
  .backlinks {
    margin: 32px 0 0;
    font-family: var(--font-ui);
  }
  .backlinks.in-sheet {
    margin: 0;
  }
  .head {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .link {
    width: 100%;
    display: flex;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 12px;
    min-height: 44px;
    padding: 10px 12px;
    text-align: left;
    color: var(--text-3);
    transition: background-color var(--dur-fast) var(--ease);
  }
  .link:hover {
    background: var(--fill);
  }
  .link:first-child {
    border-top-left-radius: var(--r-md);
    border-top-right-radius: var(--r-md);
  }
  .link:last-child {
    border-bottom-left-radius: var(--r-md);
    border-bottom-right-radius: var(--r-md);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 20px;
    font-size: 16px;
    flex: none;
    margin-top: 1px;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title {
    font-size: var(--fs-body-ui);
    font-weight: var(--fw-500);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .path {
    font-size: var(--fs-footnote);
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .snippet {
    margin-top: 4px;
    font-size: var(--fs-footnote);
    font-weight: var(--fw-400);
    color: var(--text-2);
    line-height: 1.45;
    white-space: pre-line;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-overflow: ellipsis;
    word-break: break-word;
  }
  :global(.link > .icon:last-child) {
    align-self: center;
    flex: none;
  }
</style>
