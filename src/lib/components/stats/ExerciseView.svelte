<script lang="ts">
  // Statistics → Exercises: weekly tally with navigation, the bouts behind each
  // cell (editable), and all-time totals.
  import { onMount } from 'svelte';
  import {
    exerciseBouts,
    exerciseDeleteBout,
    exerciseTotals,
    exerciseUpdateBout,
    exerciseWeek,
    onExerciseChanged,
  } from '$lib/ipc';
  import type { ExerciseBout, ExerciseTotal, ExerciseWeek } from '$lib/types';
  import {
    exerciseError,
    formatClock,
    formatDuration,
    formatWeight,
    parseClock,
    parseDay,
  } from '$lib/utils/exercise';
  import ExerciseTable from '$lib/components/ExerciseTable.svelte';
  import * as m from '$paraglide/messages.js';
  import { getLocale } from '$paraglide/runtime.js';

  let week = $state<ExerciseWeek | null>(null);
  let totals = $state<ExerciseTotal[]>([]);
  let bouts = $state<ExerciseBout[]>([]);
  let selected = $state<{ exerciseId: number; day: number } | null>(null);
  let editing = $state<{ id: number; text: string } | null>(null);
  let confirmingId = $state<number | null>(null);
  let error = $state('');
  // Date inside the displayed week; null follows the current week.
  let viewDate: string | null = null;

  const dateFmt = $derived(
    new Intl.DateTimeFormat(getLocale(), { day: 'numeric', month: 'long', year: 'numeric' })
  );
  const dayFmt = $derived(
    new Intl.DateTimeFormat(getLocale(), { weekday: 'long', day: 'numeric', month: 'long' })
  );
  const selectedRow = $derived(week?.rows.find((r) => r.exercise_id === selected?.exerciseId));

  async function load() {
    try {
      const w = await exerciseWeek(viewDate);
      const row = w.rows.find((r) => r.exercise_id === selected?.exerciseId);
      if (selected && row && row.counts[selected.day] > 0) {
        bouts = await exerciseBouts(selected.exerciseId, w.days[selected.day]);
      } else {
        selected = null;
      }
      totals = await exerciseTotals();
      week = w;
      error = '';
    } catch (e) {
      error = exerciseError(e);
    }
  }

  function clearSelection() {
    selected = null;
    editing = null;
    confirmingId = null;
  }

  function shiftWeek(by: number) {
    if (!week) return;
    const d = parseDay(week.days[0]);
    d.setDate(d.getDate() + by * 7);
    const pad = (n: number) => String(n).padStart(2, '0');
    viewDate = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
    clearSelection();
    load();
  }

  function showCurrent() {
    viewDate = null;
    clearSelection();
    load();
  }

  function select(exerciseId: number, day: number) {
    const same = selected?.exerciseId === exerciseId && selected.day === day;
    clearSelection();
    if (!same) selected = { exerciseId, day };
    load();
  }

  async function saveEdit() {
    if (!editing) return;
    const secs = parseClock(editing.text);
    if (secs === null) return;
    const id = editing.id;
    editing = null;
    try {
      await exerciseUpdateBout(id, secs);
    } catch (e) {
      error = exerciseError(e);
    }
  }

  async function remove(id: number) {
    confirmingId = null;
    try {
      await exerciseDeleteBout(id);
    } catch (e) {
      error = exerciseError(e);
    }
  }

  onMount(() => {
    load();
    const unlisten = onExerciseChanged(load);
    // Picks up a new day or week when the window has been left open.
    window.addEventListener('focus', load);
    return () => {
      unlisten.then((fn) => fn());
      window.removeEventListener('focus', load);
    };
  });
</script>

<div class="view">
  {#if error}<p class="error">{error}</p>{/if}

  {#if week}
    <div class="nav">
      <button onclick={() => shiftWeek(-1)} aria-label={m.exercise_prev_week()}>‹</button>
      <h2>{m.exercise_week_of({ date: dateFmt.format(parseDay(week.days[0])) })}</h2>
      <button
        onclick={() => shiftWeek(1)}
        disabled={week.is_current}
        aria-label={m.exercise_next_week()}>›</button
      >
      {#if !week.is_current}
        <button class="text" onclick={showCurrent}>{m.exercise_this_week()}</button>
      {/if}
    </div>

    <ExerciseTable {week} {selected} onselect={select} />

    {#if selected && selectedRow}
      <div class="detail">
        <h3>{selectedRow.name} · {dayFmt.format(parseDay(week.days[selected.day]))}</h3>
        {#each bouts as bout (bout.id)}
          <div class="bout">
            <span class="time">{bout.time}</span>
            {#if editing?.id === bout.id}
              <!-- svelte-ignore a11y_autofocus -->
              <input
                bind:value={editing.text}
                class:invalid={parseClock(editing.text) === null}
                autofocus
                aria-label="M:SS"
                onkeydown={(e) => {
                  if (e.key === 'Enter') saveEdit();
                  if (e.key === 'Escape') editing = null;
                }}
              />
              <button class="text" onclick={saveEdit} disabled={parseClock(editing.text) === null}
                >{m.exercise_save()}</button
              >
              <button class="text" onclick={() => (editing = null)}>{m.exercise_cancel()}</button>
            {:else if confirmingId === bout.id}
              <span class="grow">{m.exercise_delete_bout_confirm()}</span>
              <button class="text" onclick={() => remove(bout.id)}>{m.exercise_delete()}</button>
              <button class="text" onclick={() => (confirmingId = null)}
                >{m.exercise_cancel()}</button
              >
            {:else}
              <span class="grow"
                >{[formatDuration(bout.duration_secs), formatWeight(bout.weight_kg)]
                  .filter(Boolean)
                  .join(' · ')}</span
              >
              <button
                class="text"
                onclick={() => {
                  confirmingId = null;
                  editing = { id: bout.id, text: formatClock(bout.duration_secs) };
                }}>{m.exercise_edit()}</button
              >
              <button
                class="text"
                onclick={() => {
                  editing = null;
                  confirmingId = bout.id;
                }}>{m.exercise_delete()}</button
              >
            {/if}
          </div>
        {/each}
      </div>
    {:else}
      <p class="hint">{m.exercise_click_hint()}</p>
    {/if}

    <h3 class="all-time">{m.exercise_all_time()}</h3>
    {#if totals.length === 0}
      <p class="hint">{m.exercise_no_history()}</p>
    {:else}
      <div class="totals">
        {#each totals as t (t.exercise_id)}
          <span class="t-name" title={t.name}>{t.name}</span>
          <span class="t-count">{t.count}×</span>
          <span class="t-time">{formatDuration(t.total_secs)}</span>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .view {
    height: 100%;
    overflow-y: auto;
    padding: 14px 32px 24px;
    animation: app-fade-in 0.2s ease;
  }

  .nav {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
  }

  h2 {
    font-size: 1rem;
    font-weight: 600;
  }

  h3 {
    font-size: 0.8rem;
    font-weight: 600;
    margin-bottom: 6px;
  }

  .nav button:not(.text) {
    width: 28px;
    height: 28px;
    background: none;
    border: none;
    border-radius: 4px;
    color: var(--color-foreground);
    font-size: 1.3rem;
    line-height: 1;
    cursor: pointer;
  }

  .nav button:hover:not(:disabled) {
    background: var(--color-hover);
  }

  button:disabled {
    opacity: 0.3;
    cursor: default;
  }

  .text {
    background: none;
    border: none;
    border-radius: 4px;
    padding: 3px 8px;
    color: var(--color-accent);
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }

  .text:hover:not(:disabled) {
    background: var(--color-hover);
  }

  .detail {
    margin-top: 12px;
    padding: 10px 14px;
    border: 1px solid var(--color-separator);
    border-radius: 6px;
    background: color-mix(in oklch, var(--color-foreground) 4%, transparent);
  }

  .bout {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    font-size: 0.82rem;
  }

  .time {
    width: 52px;
    color: var(--color-foreground-darker);
    font-variant-numeric: tabular-nums;
  }

  .grow {
    flex: 1;
  }

  input {
    flex: 1;
    max-width: 110px;
    margin-right: auto;
    padding: 3px 8px;
    background: var(--color-hover);
    border: 1px solid var(--color-accent);
    border-radius: 4px;
    color: var(--color-foreground);
    font: inherit;
    outline: none;
  }

  input.invalid {
    border-color: var(--color-focus-round);
  }

  .hint {
    margin-top: 10px;
    font-size: 0.75rem;
    color: var(--color-foreground-darker);
  }

  .all-time {
    margin-top: 20px;
  }

  .totals {
    display: grid;
    grid-template-columns: minmax(0, 24%) 70px 1fr;
    gap: 6px 4px;
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
  }

  .t-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .t-count {
    text-align: right;
    font-weight: 700;
    padding-right: 16px;
  }

  .t-time {
    color: var(--color-foreground-darker);
  }

  .error {
    color: var(--color-focus-round);
    font-size: 0.82rem;
    margin-bottom: 8px;
  }
</style>
