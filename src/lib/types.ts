// Shared TypeScript types mirroring Rust structs (must stay in sync with Rust serde output).

export type RoundType = 'work' | 'short-break' | 'long-break';

/** Mirrors Rust `TimerSnapshot` — emitted via timer:tick / timer:round-change events
 *  and returned by the `timer_get_state` IPC command. */
export interface TimerState {
  round_type: RoundType;
  previous_round_type: string; // round type before this one; "" on first round
  elapsed_secs: number;
  total_secs: number;
  is_running: boolean;
  is_paused: boolean;
  work_round_number: number; // current work round (1-based)
  work_rounds_total: number; // total work rounds before long break
  session_work_count: number; // monotonic focus round count since last reset
}

/** Mirrors Rust `Settings` struct returned by `settings_get`. */
export interface Settings {
  time_work_secs: number;
  time_short_break_secs: number;
  time_long_break_secs: number;
  long_break_interval: number;
  short_breaks_enabled: boolean;
  long_breaks_enabled: boolean;
  auto_start_work: boolean;
  auto_start_break: boolean;
  tray_icon_enabled: boolean;
  min_to_tray: boolean;
  min_to_tray_on_close: boolean;
  notifications_enabled: boolean;
  always_on_top: boolean;
  break_always_on_top: boolean;
  volume: number; // 0.0–1.0
  tick_sounds_during_work: boolean;
  tick_sounds_during_break: boolean;
  shortcut_toggle: string;
  shortcut_reset: string;
  shortcut_skip: string;
  shortcut_restart: string;
  websocket_enabled: boolean;
  websocket_port: number;
  theme_mode: string; // 'auto' | 'light' | 'dark'
  theme_light: string;
  theme_dark: string;
  dial_countdown: boolean;
  language: string; // 'auto' | 'en' | 'es' | 'fr' | 'de' | 'ja'
  verbose_logging: boolean;
  exercise_table_in_main: boolean;
  global_shortcuts_enabled: boolean;
  local_shortcut_toggle: string;
  local_shortcut_reset: string;
  local_shortcut_skip: string;
  local_shortcut_volume_down: string;
  local_shortcut_volume_up: string;
  local_shortcut_mute: string;
  local_shortcut_fullscreen: string;
}

/** Mirrors Rust `CustomAudioInfo` — null means the built-in sound is active. */
export interface CustomAudioInfo {
  work_alert: string | null;
  short_break_alert: string | null;
  long_break_alert: string | null;
}

/** Mirrors Rust `Theme` struct. Color keys include the `--` CSS var prefix. */
export interface Theme {
  name: string;
  colors: Record<string, string>; // keys like "--color-background", "--color-focus-round"
  is_custom: boolean;
}

// ---------------------------------------------------------------------------
// Stats types — mirror Rust structs in commands.rs / queries.rs
// ---------------------------------------------------------------------------

export interface DailyStats {
  rounds: number;
  focus_mins: number;
  completion_rate: number | null; // null when no sessions started today
  by_hour: number[]; // 24 entries, index = hour of day
}

export interface DayStat {
  date: string; // "YYYY-MM-DD"
  rounds: number;
}

export interface HeatmapEntry {
  date: string; // "YYYY-MM-DD"
  count: number;
}

export interface StreakInfo {
  current: number;
  longest: number;
}

/** Returned by stats_get_detailed — Today + This Week + streak in one call. */
export interface DetailedStats {
  today: DailyStats;
  week: DayStat[];
  streak: StreakInfo;
}

/** Returned by stats_get_heatmap — heatmap entries + lifetime totals. */
export interface HeatmapStats {
  entries: HeatmapEntry[];
  total_rounds: number;
  total_hours: number;
  longest_streak: number;
}

// ---------------------------------------------------------------------------
// Exercise types — mirror Rust structs in exercise/mod.rs and exercise/store.rs
// ---------------------------------------------------------------------------

/** Emitted via `exercise:changed` and returned by `exercise_get_state`. */
export interface ExerciseState {
  error: string | null; // why the exercise file cannot be used
  dir: string;
  is_default_dir: boolean;
  exercise_id: number | null;
  name: string; // the running exercise, or the next one
  weight_kg: number | null;
  number: number; // 1-based position in the sequence
  total: number;
  due: boolean; // a break has begun and its exercise is still to be done
  running: boolean;
  elapsed_secs: number;
}

export interface Exercise {
  id: number;
  name: string;
  weight_kg: number | null;
}

export interface ExerciseWeekRow {
  exercise_id: number;
  name: string;
  archived: boolean;
  weight_kg: number | null; // in use, or for past weeks the last one logged
  counts: number[]; // 7 entries, Monday first
}

export interface ExerciseWeek {
  days: string[]; // 7 dates "YYYY-MM-DD", Monday first
  today: string;
  is_current: boolean;
  rows: ExerciseWeekRow[];
}

export interface ExerciseBout {
  id: number;
  time: string; // local "HH:MM"
  duration_secs: number;
  weight_kg: number | null;
}

export interface ExerciseTotal {
  exercise_id: number;
  name: string;
  count: number;
  total_secs: number;
}

/** Editable values of a log entry. */
export interface ExerciseEntryInput {
  exercise_id: number;
  weight_kg: number | null;
  date: string; // local "YYYY-MM-DD"
  time: string; // local "HH:MM"
  duration_secs: number;
}

export interface ExerciseLogEntry extends ExerciseEntryInput {
  id: number;
  name: string;
}

export interface ExerciseHistory {
  total: number; // matching entries, which may exceed entries.length
  entries: ExerciseLogEntry[]; // newest first
  weeks: { monday: string; count: number; total_secs: number }[]; // last 12, oldest first
}
