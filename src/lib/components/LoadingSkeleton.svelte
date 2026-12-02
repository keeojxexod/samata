<script lang="ts">
  import { t } from '../i18n';

  let { compact = false, waking = false }: { compact?: boolean; waking?: boolean } = $props();
</script>

{#if waking}
  <div class="wake-indicator" role="status" aria-live="polite" aria-label={t('app.loading.waking')}>
    <span class="wake-bar"></span>
  </div>
{:else}
  <div class="skeleton-wrap" class:compact role="status" aria-live="polite" aria-label={t('app.loading.starting')}>
    {#if !compact}
      <div class="sk-status">
        <span class="sk-dot"></span>
        <span>{t('app.loading.starting')}</span>
      </div>
      <div class="sk-title"></div>
      <div class="sk-meta"></div>
    {/if}
    <div class="sk-lines">
      <div class="sk-line w-85"></div>
      <div class="sk-line w-70"></div>
      <div class="sk-line w-92"></div>
      <div class="sk-line w-60"></div>
      {#if !compact}
        <div class="sk-gap"></div>
        <div class="sk-line w-78"></div>
        <div class="sk-line w-52"></div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .wake-indicator {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 2px;
    z-index: 40;
    pointer-events: none;
    overflow: hidden;
  }
  .wake-bar {
    display: block;
    width: 38%;
    height: 100%;
    background: var(--accent);
    border-radius: 999px;
    opacity: 0.85;
    animation: wake-slide 750ms var(--ease) infinite;
  }
  @keyframes wake-slide {
    0% {
      transform: translateX(-110%);
    }
    100% {
      transform: translateX(320%);
    }
  }

  .skeleton-wrap {
    max-width: var(--measure, 720px);
    margin: 0 auto;
    padding: 46px 40px 64px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .skeleton-wrap.compact {
    padding-top: 28px;
  }
  .sk-status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-ui-xs, 12px);
    color: var(--text-3);
    margin-bottom: 4px;
  }
  .sk-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    animation: sk-pulse 1s ease-in-out infinite;
  }
  .sk-title,
  .sk-meta,
  .sk-line {
    border-radius: var(--r-xs, 6px);
    background: linear-gradient(
      90deg,
      var(--fill, rgba(128, 128, 128, 0.08)) 25%,
      var(--fill-2, rgba(128, 128, 128, 0.14)) 50%,
      var(--fill, rgba(128, 128, 128, 0.08)) 75%
    );
    background-size: 200% 100%;
    animation: sk-shimmer 1.15s ease-in-out infinite;
  }
  .sk-title {
    width: 44%;
    height: 30px;
    border-radius: var(--r-sm, 8px);
  }
  .sk-meta {
    width: 24%;
    height: 14px;
    margin-bottom: 10px;
  }
  .sk-lines {
    display: flex;
    flex-direction: column;
    gap: 11px;
  }
  .sk-line {
    height: 15px;
  }
  .sk-gap {
    height: 10px;
  }
  .w-92 { width: 92%; }
  .w-85 { width: 85%; }
  .w-78 { width: 78%; }
  .w-70 { width: 70%; }
  .w-60 { width: 60%; }
  .w-52 { width: 52%; }

  @keyframes sk-shimmer {
    0% { background-position: 200% 0; }
    100% { background-position: -200% 0; }
  }
  @keyframes sk-pulse {
    0%, 100% { opacity: 0.35; transform: scale(0.9); }
    50% { opacity: 1; transform: scale(1.1); }
  }
  @media (prefers-reduced-motion: reduce) {
    .wake-bar,
    .sk-dot,
    .sk-title,
    .sk-meta,
    .sk-line {
      animation: none;
    }
  }
</style>
