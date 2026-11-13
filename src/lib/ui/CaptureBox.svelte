<script lang="ts">
  import { MOD } from '../platform';
  /** Type something, press Enter. Used on Home and in the capture sheet. */
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { capture } from '../capture';
  import { t } from '../i18n';
  import Rich from '../i18n/Rich.svelte';

  let {
    text = $bindable(''),
    autofocus = false,
    inline = false,
    onsaved,
  }: { text?: string; autofocus?: boolean; inline?: boolean; onsaved?: () => void } = $props();

  let saving = $state(false);
  let input = $state<HTMLTextAreaElement>();

  onMount(() => {
    if (autofocus) input?.focus();
  });

  // Grow with the text, up to a few lines.
  $effect(() => {
    void text;
    if (!input) return;
    input.style.height = 'auto';
    input.style.height = `${Math.min(input.scrollHeight, 160)}px`;
  });

  export async function save() {
    if (saving || !text.trim()) return;
    saving = true;
    const ok = await capture('note', text);
    saving = false;
    if (ok) {
      text = '';
      onsaved?.();
      input?.focus();
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      void save();
    }
  }
</script>

<div class="capture" class:inline>
  <div class="entry">
    <textarea bind:this={input} bind:value={text} rows="1" placeholder={t('planner.capture.placeholder.note')} spellcheck="true" onkeydown={onKey}></textarea>
  </div>
  {#if inline}
    <p class="hint">
      <Icon name="bolt" size={12} stroke={2} />
      <Rich key="planner.capture.hint" params={{ mod: MOD }} />
    </p>
  {/if}
</div>

<style>
  .capture {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 2px;
  }
  .entry {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  textarea {
    flex: 1;
    min-width: 0;
    /* 12 + 20 + 12 = 44px for one line, matching the Save button. */
    min-height: 44px;
    padding: 12px;
    border: none;
    border-radius: var(--r-md);
    background: var(--raised);
    box-shadow: 0 0 0 1px var(--hairline);
    font-size: var(--fs-callout);
    line-height: 20px;
    resize: none;
    transition: box-shadow var(--dur-fast) var(--ease);
  }
  textarea:focus {
    box-shadow: 0 0 0 1.5px var(--focus);
  }
  .inline .entry .btn {
    height: 44px;
    border-radius: var(--r-md);
  }
  .hint {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: var(--fs-footnote);
    color: var(--text-3);
  }
  /* The keys are drawn by Rich, so outside this component's scope. */
  .hint :global(kbd + kbd) {
    margin-left: -3px;
  }
</style>
