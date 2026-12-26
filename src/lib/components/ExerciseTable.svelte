<script lang="ts">
  // Weekly workout table: exercises × weekdays, one color per day.
  // `mini` is the version for the main window: smaller and read-only.
  import type { ExerciseWeek, ExerciseWeekRow } from '$lib/types';
  import { dayColor, formatWeight, parseDay } from '$lib/utils/exercise';
  import * as m from '$paraglide/messages.js';
  import { getLocale } from '$paraglide/runtime.js';
  import TallyMarks from './TallyMarks.svelte';

  interface Props {
    week: ExerciseWeek;
    mini?: boolean;
    selected?: { exerciseId: number; day: number } | null;
    onselect?: (exerciseId: number, day: number) => void;
  }
  let { week, mini = false, selected = null, onselect }: Props = $props();

  const short = $derived(new Intl.DateTimeFormat(getLocale(), { weekday: 'short' }));
  const narrow = $derived(new Intl.DateTimeFormat(getLocale(), { weekday: 'narrow' }));
  const long = $derived(new Intl.DateTimeFormat(getLocale(), { weekday: 'long' }));
  const dayTotals = $derived(
    week.days.map((_, i) => week.rows.reduce((sum, r) => sum + r.counts[i], 0))
  );
  const label = (row: ExerciseWeekRow) =>
    row.weight_kg === null ? row.name : `${row.name} (${formatWeight(row.weight_kg)})`;
  const sum = (counts: number[]) => counts.reduce((a, b) => a + b, 0);
</script>

<table class:mini>
  <thead>
    <tr>
      <th></th>
      {#each week.days as day, i}
        <th class:today={day === week.today} style="color: {dayColor(i)}"
          >{(mini ? narrow : short).format(parseDay(day))}</th
        >
      {/each}
      <th class="total">{mini ? 'Σ' : m.exercise_total()}</th>
    </tr>
  </thead>
  <tbody>
    {#each week.rows as row (row.exercise_id)}
      <tr class:archived={row.archived}>
        <th scope="row" title={label(row)}>{label(row)}</th>
        {#each row.counts as count, i}
          <td class:today={week.days[i] === week.today}>
            {#if count > 0 && mini}
              {#if count <= 5}
                <TallyMarks {count} color={dayColor(i)} height={11} />
              {:else}
                <span class="number" style="color: {dayColor(i)}">{count}</span>
              {/if}
            {:else if count > 0}
              <button
                class:selected={selected?.exerciseId === row.exercise_id && selected.day === i}
                aria-label={m.exercise_cell_label({
                  name: row.name,
                  day: long.format(parseDay(week.days[i])),
                  n: count,
                })}
                onclick={() => onselect?.(row.exercise_id, i)}
              >
                <TallyMarks {count} color={dayColor(i)} />
              </button>
            {/if}
          </td>
        {/each}
        <td class="total">{sum(row.counts) || ''}</td>
      </tr>
    {/each}
  </tbody>
  <tfoot>
    <tr>
      <th scope="row">{m.exercise_total()}</th>
      {#each dayTotals as n, i}
        <td class:today={week.days[i] === week.today}>{n || ''}</td>
      {/each}
      <td class="total">{sum(dayTotals)}</td>
    </tr>
  </tfoot>
</table>

<style>
  table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    font-size: 0.82rem;
    font-variant-numeric: tabular-nums;
  }

  th,
  td {
    height: 32px;
    padding: 2px 4px;
    text-align: center;
    border-bottom: 1px solid var(--color-separator);
  }

  thead th {
    font-size: 0.72rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  th:first-child {
    width: 28%;
    text-align: left;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .today {
    background: color-mix(in oklch, var(--color-foreground) 6%, transparent);
  }

  .total,
  tfoot th,
  tfoot td {
    font-weight: 700;
    color: var(--color-foreground);
  }

  tfoot th,
  tfoot td {
    border-bottom: none;
  }

  .archived th {
    opacity: 0.6;
    font-style: italic;
  }

  button {
    background: none;
    border: 1px solid transparent;
    border-radius: 4px;
    padding: 3px 6px;
    cursor: pointer;
  }

  button:hover {
    background: var(--color-hover);
  }

  button.selected {
    border-color: var(--color-accent);
  }

  .number {
    font-weight: 700;
  }

  .mini {
    width: 320px;
    font-size: 0.7rem;
  }

  .mini th,
  .mini td {
    height: 20px;
    padding: 0 2px;
  }

  .mini thead th {
    font-size: 0.65rem;
  }

  .mini th:first-child {
    width: 138px;
  }
</style>
