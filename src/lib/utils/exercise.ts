import * as m from '$paraglide/messages.js';
import { getLocale } from '$paraglide/runtime.js';

/** "1:38", or "1:02:03" from one hour. */
export function formatClock(secs: number): string {
  const h = Math.floor(secs / 3600);
  const mm = Math.floor((secs % 3600) / 60);
  const ss = String(secs % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(mm).padStart(2, '0')}:${ss}` : `${mm}:${ss}`;
}

/** "1 minute 38 seconds", in the app language. */
export function formatDuration(secs: number): string {
  const parts: [number, string][] = [
    [Math.floor(secs / 3600), 'hour'],
    [Math.floor((secs % 3600) / 60), 'minute'],
    [secs % 60, 'second'],
  ];
  const text = parts
    .filter(([n]) => n > 0)
    .map(([n, unit]) =>
      new Intl.NumberFormat(getLocale(), { style: 'unit', unit, unitDisplay: 'long' }).format(n)
    );
  return text.join(' ');
}

/** Parse "M:SS", "H:MM:SS" or plain seconds. Returns null if invalid or zero. */
export function parseClock(input: string): number | null {
  const parts = input.trim().split(':');
  if (parts.length > 3 || parts.some((p) => !/^\d+$/.test(p))) return null;
  const nums = parts.map(Number);
  if (nums.slice(1).some((n) => n > 59)) return null;
  const secs = nums.reduce((total, n) => total * 60 + n, 0);
  return secs > 0 && secs < 86400 ? secs : null;
}

/** "16 kg" in the app language, or "" without a weight. */
export function formatWeight(kg: number | null): string {
  if (kg === null) return '';
  return new Intl.NumberFormat(getLocale(), {
    style: 'unit',
    unit: 'kilogram',
    maximumFractionDigits: 2,
  }).format(kg);
}

/** Weight as editable text, with the decimal separator of the app language. */
export const weightText = (kg: number | null) =>
  kg === null ? '' : new Intl.NumberFormat(getLocale(), { maximumFractionDigits: 2 }).format(kg);

/** Parse a weight typed with comma or point. Empty = null, invalid = undefined. */
export function parseWeight(input: string): number | null | undefined {
  const text = input.trim().replace(',', '.');
  if (text === '') return null;
  return /^\d{1,3}(\.\d{1,2})?$/.test(text) ? Number(text) : undefined;
}

/** Local calendar date for "YYYY-MM-DD" (avoids the UTC shift of `new Date(str)`). */
export function parseDay(day: string): Date {
  const [y, mo, d] = day.split('-').map(Number);
  return new Date(y, mo - 1, d);
}

/** One color per weekday, Monday first; blended to stay readable in any theme. */
const DAY_HUES = [250, 145, 60, 320, 195, 25, 95];
export const dayColor = (i: number) =>
  `color-mix(in oklch, oklch(0.68 0.19 ${DAY_HUES[i]}) 78%, var(--color-foreground))`;

/** Readable message for an error returned by an exercise command. */
export function exerciseError(e: unknown): string {
  switch (String(e)) {
    case 'empty_name':
      return m.exercise_err_empty();
    case 'name_too_long':
      return m.exercise_err_long();
    case 'duplicate_name':
      return m.exercise_err_duplicate();
    case 'last_exercise':
      return m.exercise_err_last();
    case 'bout_running':
      return m.exercise_err_running();
    case 'invalid_weight':
      return m.exercise_err_weight();
    case 'future_time':
      return m.exercise_err_future();
    case 'invalid_time':
      return m.exercise_err_time();
    default:
      return m.exercise_err_other({ error: String(e) });
  }
}
