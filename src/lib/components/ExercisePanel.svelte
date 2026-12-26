<script lang="ts">
  // Next exercise plus the bout stopwatch. Independent of the Pomodoro timer:
  // the bout runs in Rust; this only displays it.
  import {
    exerciseDiscard,
    exerciseRetry,
    exerciseSkip,
    exerciseStart,
    exerciseStop,
  } from '$lib/ipc';
  import { exerciseState } from '$lib/stores/exercise';
  import { exerciseError, formatClock, formatWeight } from '$lib/utils/exercise';
  import * as m from '$paraglide/messages.js';

  let { isCompact = false }: { isCompact?: boolean } = $props();

  let ex = $derived($exerciseState);
  let actionError = $state('');
  let elapsed = $state(0);

  // Count from the wall clock, so a throttled hidden window stays correct.
  $effect(() => {
    const base = ex?.elapsed_secs ?? 0;
    elapsed = base;
    if (!ex?.running) return;
    const t0 = Date.now();
    const id = setInterval(() => (elapsed = base + Math.floor((Date.now() - t0) / 1000)), 250);
    return () => clearInterval(id);
  });

  async function run(action: () => Promise<void>) {
    actionError = '';
    try {
      await action();
    } catch (e) {
      actionError = exerciseError(e);
    }
  }
</script>

{#if ex && isCompact}
  {#if ex.running || (ex.due && !ex.error)}
    <div class="strip" title={actionError || undefined}>
      <span class="strip-name"
        >{ex.name}{ex.weight_kg === null ? '' : ` (${formatWeight(ex.weight_kg)})`}</span
      >
      {#if ex.running}<span class="clock">{formatClock(elapsed)}</span>{/if}
      <button class="btn small" onclick={() => run(ex.running ? exerciseStop : exerciseStart)}>
        {ex.running ? m.exercise_stop() : m.exercise_start()}
      </button>
    </div>
  {/if}
{:else if ex}
  <section class="panel" class:due={ex.due && !ex.running} class:running={ex.running}>
    <div class="head">
      <span>{ex.running ? m.exercise_now() : m.exercise_next()}</span>
      {#if ex.number > 0}<span>{ex.number}/{ex.total}</span>{/if}
    </div>

    {#if ex.error && !ex.running}
      <div class="row">
        <span class="error" title={ex.error}>{m.exercise_unavailable()}</span>
        <button class="btn" onclick={() => run(exerciseRetry)}>{m.exercise_retry()}</button>
      </div>
    {:else}
      <div class="row">
        <span class="name" title={ex.name}>{ex.name}</span>
        {#if ex.weight_kg !== null}<span class="weight">({formatWeight(ex.weight_kg)})</span>{/if}
        <span class="clock">{formatClock(elapsed)}</span>
      </div>
      <div class="row">
        {#if ex.running}
          <button class="link" title={m.exercise_discard_tip()} onclick={() => run(exerciseDiscard)}
            >{m.exercise_discard()}</button
          >
          <button class="btn primary" onclick={() => run(exerciseStop)}>{m.exercise_stop()}</button>
        {:else}
          <button class="link" title={m.exercise_skip_tip()} onclick={() => run(exerciseSkip)}
            >{m.exercise_skip()}</button
          >
          <button class="btn primary" onclick={() => run(exerciseStart)}
            >{m.exercise_start()}</button
          >
        {/if}
      </div>
    {/if}
    {#if actionError}<div class="error small-text" title={actionError}>{actionError}</div>{/if}
  </section>
{/if}

<style>
  .panel {
    width: 300px;
    padding: 9px 14px 10px;
    border: 1px solid var(--color-separator);
    border-radius: 8px;
    background: color-mix(in oklch, var(--color-foreground) 4%, transparent);
    display: flex;
    flex-direction: column;
    gap: 5px;
    transition:
      border-color var(--transition-slow),
      background var(--transition-slow);
  }

  .panel.due,
  .panel.running {
    border-color: var(--color-accent);
    background: color-mix(in oklch, var(--color-accent) 12%, transparent);
  }

  .head,
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .head {
    font-size: 0.65rem;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--color-foreground-darker, var(--color-foreground));
  }

  .name {
    font-size: 1.1rem;
    font-weight: 600;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .weight {
    flex-shrink: 0;
    margin-right: auto;
    font-size: 0.85rem;
    color: var(--color-foreground-darker, var(--color-foreground));
  }

  .clock {
    font-family: 'Mona Sans Mono', monospace;
    font-size: 1.1rem;
    font-variant-numeric: tabular-nums;
  }

  .btn {
    min-width: 92px;
    padding: 5px 16px;
    border: 1.5px solid var(--color-foreground-darker, var(--color-foreground));
    border-radius: 999px;
    background: none;
    color: var(--color-foreground);
    font: inherit;
    font-size: 0.8rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      color var(--transition-default),
      background var(--transition-default),
      border-color var(--transition-default);
  }

  .due .btn.primary,
  .running .btn.primary {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-background);
  }

  .btn:hover {
    border-color: var(--color-accent);
  }

  .link {
    background: none;
    border: none;
    padding: 4px 0;
    color: var(--color-foreground-darker, var(--color-foreground));
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
  }

  .link:hover {
    color: var(--color-foreground);
    text-decoration: underline;
  }

  .error {
    color: var(--color-focus-round);
    font-size: 0.8rem;
  }

  .small-text {
    font-size: 0.7rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .strip {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: calc(100vw - 20px);
    font-size: 0.72rem;
  }

  .strip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }

  .strip .clock {
    font-size: 0.72rem;
  }

  .btn.small {
    min-width: 0;
    padding: 1px 9px;
    font-size: 0.68rem;
    flex-shrink: 0;
    border-color: var(--color-accent);
  }
</style>
