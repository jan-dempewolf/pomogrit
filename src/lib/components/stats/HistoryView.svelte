<script lang="ts">
  // Statistics → History: every log entry in one list, with adding, editing and
  // deleting, plus a small graph of the last weeks.
  import { onMount } from 'svelte';
  import {
    exerciseDeleteBout,
    exerciseHistory,
    exerciseList,
    exerciseSaveEntry,
    exerciseTotals,
    onExerciseChanged,
  } from '$lib/ipc';
  import type { Exercise, ExerciseHistory, ExerciseLogEntry } from '$lib/types';
  import {
    exerciseError,
    formatClock,
    formatWeight,
    parseClock,
    parseDay,
    parseWeight,
    weightText,
  } from '$lib/utils/exercise';
  import * as m from '$paraglide/messages.js';
  import { getLocale } from '$paraglide/runtime.js';

  const PAGE = 100;
  const BAR_H = 64; // px

  interface Draft {
    id: number | null; // null = new entry
    exercise_id: number;
    date: string;
    time: string;
    weight: string;
    duration: string;
  }

  let data = $state<ExerciseHistory | null>(null);
  let exercises = $state<Exercise[]>([]);
  let filter = $state<number | null>(null);
  let limit = PAGE;
  let draft = $state<Draft | null>(null);
  let confirmingId = $state<number | null>(null);
  let loadError = $state('');
  let saveError = $state('');

  const maxSecs = $derived(Math.max(1, ...(data?.weeks ?? []).map((w) => w.total_secs)));
  const dateFmt = $derived(
    new Intl.DateTimeFormat(getLocale(), {
      weekday: 'short',
      day: '2-digit',
      month: '2-digit',
      year: 'numeric',
    })
  );
  const weekFmt = $derived(
    new Intl.DateTimeFormat(getLocale(), { day: 'numeric', month: 'numeric' })
  );
  const valid = $derived(
    !!draft &&
      !!draft.date &&
      !!draft.time &&
      parseClock(draft.duration) !== null &&
      parseWeight(draft.weight) !== undefined
  );

  async function load() {
    try {
      const [history, active, done] = await Promise.all([
        exerciseHistory(filter, limit),
        exerciseList(),
        exerciseTotals(),
      ]);
      data = history;
      // Deleted exercises stay selectable as long as they have entries.
      exercises = [
        ...active,
        ...done
          .filter((t) => !active.some((e) => e.id === t.exercise_id))
          .map((t) => ({ id: t.exercise_id, name: t.name, weight_kg: null })),
      ];
      loadError = '';
    } catch (e) {
      loadError = exerciseError(e);
    }
  }

  function close() {
    draft = null;
    confirmingId = null;
    saveError = '';
  }

  function refilter() {
    limit = PAGE;
    close();
    load();
  }

  /** Suggest the current weight when another exercise is chosen. */
  function suggestWeight(d: Draft) {
    d.weight = weightText(exercises.find((e) => e.id === d.exercise_id)?.weight_kg ?? null);
  }

  function add() {
    close();
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    draft = {
      id: null,
      exercise_id: filter ?? exercises[0].id,
      date: `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`,
      time: `${pad(now.getHours())}:${pad(now.getMinutes())}`,
      weight: '',
      duration: '1:00',
    };
    suggestWeight(draft);
  }

  function edit(e: ExerciseLogEntry) {
    close();
    draft = {
      id: e.id,
      exercise_id: e.exercise_id,
      date: e.date,
      time: e.time,
      weight: weightText(e.weight_kg),
      duration: formatClock(e.duration_secs),
    };
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const secs = draft && parseClock(draft.duration);
    const weight_kg = draft && parseWeight(draft.weight);
    if (!draft || !secs || weight_kg === undefined) return;
    const { id, exercise_id, date, time } = draft;
    try {
      await exerciseSaveEntry(id, {
        exercise_id,
        date,
        time,
        duration_secs: secs,
        weight_kg,
      });
      close();
    } catch (e) {
      saveError = exerciseError(e);
    }
  }

  async function remove(id: number) {
    close();
    try {
      await exerciseDeleteBout(id);
    } catch (e) {
      saveError = exerciseError(e);
    }
  }

  onMount(() => {
    load();
    const unlisten = onExerciseChanged(load);
    window.addEventListener('focus', load);
    return () => {
      unlisten.then((fn) => fn());
      window.removeEventListener('focus', load);
    };
  });
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') close();
  }}
/>

{#snippet form(d: Draft)}
  <form class="row editing" onsubmit={save}>
    <input type="date" bind:value={d.date} max="9999-12-31" aria-label={m.history_date()} />
    <input type="time" bind:value={d.time} aria-label={m.history_time()} />
    <select
      bind:value={d.exercise_id}
      onchange={() => suggestWeight(d)}
      aria-label={m.history_exercise()}
    >
      {#each exercises as ex (ex.id)}<option value={ex.id}>{ex.name}</option>{/each}
    </select>
    <input
      class="number"
      bind:value={d.weight}
      class:invalid={parseWeight(d.weight) === undefined}
      inputmode="decimal"
      placeholder="kg"
      title={m.exercise_weight()}
      aria-label={m.exercise_weight()}
    />
    <input
      class="number"
      bind:value={d.duration}
      class:invalid={parseClock(d.duration) === null}
      title={m.history_duration()}
      aria-label={m.history_duration()}
    />
    <span class="actions">
      <button class="text" type="submit" disabled={!valid}>{m.exercise_save()}</button>
      <button class="text" type="button" onclick={close}>{m.exercise_cancel()}</button>
    </span>
  </form>
  {#if saveError}<p class="error">{saveError}</p>{/if}
{/snippet}

<div class="view">
  {#if loadError}<p class="error">{loadError}</p>{/if}

  {#if data}
    <div class="bar">
      <select bind:value={filter} onchange={refilter} aria-label={m.history_exercise()}>
        <option value={null}>{m.history_all()}</option>
        {#each exercises as ex (ex.id)}<option value={ex.id}>{ex.name}</option>{/each}
      </select>
      <span class="count">{m.history_entries({ n: data.total })}</span>
      <button class="text" onclick={add} disabled={exercises.length === 0}
        >+ {m.history_add()}</button
      >
    </div>

    {#if data.total > 0}
      <h3>{m.history_chart()}</h3>
      <div class="chart">
        {#each data.weeks as w (w.monday)}
          <div class="week" title="{w.count}×">
            <span class="value">{w.total_secs ? formatClock(w.total_secs) : ''}</span>
            <span class="column" style="height: {(w.total_secs / maxSecs) * BAR_H}px"></span>
            <span class="label">{weekFmt.format(parseDay(w.monday))}</span>
          </div>
        {/each}
      </div>
    {/if}

    {#if draft && draft.id === null}{@render form(draft)}{/if}
    {#if saveError && !draft}<p class="error">{saveError}</p>{/if}

    {#each data.entries as e (e.id)}
      {#if draft && draft.id === e.id}
        {@render form(draft)}
      {:else}
        <div class="row">
          <span>{dateFmt.format(parseDay(e.date))}</span>
          <span class="muted">{e.time}</span>
          {#if confirmingId === e.id}
            <span class="wide">{m.exercise_delete_bout_confirm()}</span>
            <span class="actions">
              <button class="text danger" onclick={() => remove(e.id)}>{m.exercise_delete()}</button
              >
              <button class="text" onclick={close}>{m.exercise_cancel()}</button>
            </span>
          {:else}
            <span class="name" title={e.name}>{e.name}</span>
            <span class="number muted">{formatWeight(e.weight_kg)}</span>
            <span class="number">{formatClock(e.duration_secs)}</span>
            <span class="actions">
              <button class="text" onclick={() => edit(e)}>{m.exercise_edit()}</button>
              <button
                class="text"
                onclick={() => {
                  close();
                  confirmingId = e.id;
                }}>{m.exercise_delete()}</button
              >
            </span>
          {/if}
        </div>
      {/if}
    {:else}
      <p class="muted">{m.exercise_no_history()}</p>
    {/each}

    {#if data.total > data.entries.length}
      <button
        class="text more"
        onclick={() => {
          limit += PAGE;
          load();
        }}>{m.history_more()}</button
      >
    {/if}
  {/if}
</div>

<style>
  .view {
    height: 100%;
    overflow-y: auto;
    padding: 14px 32px 24px;
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
    animation: app-fade-in 0.2s ease;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-bottom: 12px;
  }

  .count {
    flex: 1;
  }

  .count,
  .muted,
  .label,
  h3 {
    color: var(--color-foreground-darker);
  }

  h3 {
    font-size: 0.75rem;
    font-weight: 500;
  }

  .chart {
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    align-items: end;
    gap: 8px;
    margin: 4px 0 14px;
    font-size: 0.68rem;
  }

  .week {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
  }

  .column {
    width: 100%;
    max-width: 40px;
    min-height: 1px;
    border-radius: 3px 3px 0 0;
    background: var(--color-accent);
  }

  .row {
    display: grid;
    grid-template-columns: 130px 86px minmax(0, 1fr) 68px 68px 150px;
    align-items: center;
    gap: 10px;
    min-height: 34px;
    border-bottom: 1px solid var(--color-separator);
  }

  .editing {
    background: color-mix(in oklch, var(--color-foreground) 5%, transparent);
  }

  .wide {
    grid-column: span 3;
  }

  .number {
    text-align: right;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }

  input,
  select {
    width: 100%;
    min-width: 0;
    height: 27px;
    padding: 2px 6px;
    background: var(--color-background);
    border: 1px solid color-mix(in oklch, var(--color-foreground) 25%, transparent);
    border-radius: 4px;
    color: var(--color-foreground);
    font: inherit;
    outline: none;
  }

  /* Without this, WebKitGTK (Linux) draws a light system control in dark themes. */
  select {
    appearance: none;
    padding-right: 24px;
    background-image:
      linear-gradient(45deg, transparent 50%, currentColor 50%),
      linear-gradient(-45deg, transparent 50%, currentColor 50%);
    background-position:
      right 13px center,
      right 8px center;
    background-size: 5px 5px;
    background-repeat: no-repeat;
  }

  .bar select {
    width: 220px;
  }

  option {
    background: var(--color-background);
    color: var(--color-foreground);
  }

  input:focus,
  select:focus {
    border-color: var(--color-accent);
  }

  input.invalid {
    border-color: var(--color-focus-round);
  }

  /* The built-in icon is black; mid-gray is visible in every theme. */
  input::-webkit-calendar-picker-indicator {
    margin: 0;
    filter: invert(50%);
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

  .text:disabled {
    opacity: 0.3;
    cursor: default;
  }

  .danger,
  .error {
    color: var(--color-focus-round);
  }

  .error {
    padding: 6px 0;
  }

  .more {
    display: block;
    margin: 10px auto 0;
  }
</style>
