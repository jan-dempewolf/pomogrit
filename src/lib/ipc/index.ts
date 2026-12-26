// Typed wrappers around Tauri invoke() and listen().
// All backend communication goes through this module.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open as dialogOpen } from '@tauri-apps/plugin-dialog';
import type {
  TimerState,
  Settings,
  Theme,
  CustomAudioInfo,
  DetailedStats,
  HeatmapStats,
  Exercise,
  ExerciseBout,
  ExerciseEntryInput,
  ExerciseHistory,
  ExerciseState,
  ExerciseTotal,
  ExerciseWeek,
} from '$lib/types';

// --- Timer commands ---

export const timerToggle = () => invoke<void>('timer_toggle');
export const timerReset = () => invoke<void>('timer_reset');
export const timerRestartRound = () => invoke<void>('timer_restart_round');
export const timerSkip = () => invoke<void>('timer_skip');
export const getTimerState = () => invoke<TimerState>('timer_get_state');

// --- Settings commands ---

export const getSettings = () => invoke<Settings>('settings_get');
/** Save a single setting key/value pair and receive the full updated settings. */
export const setSetting = (key: string, value: string) =>
  invoke<Settings>('settings_set', { key, value });
export const resetSettings = () => invoke<Settings>('settings_reset_defaults');
export const reloadShortcuts = () => invoke<void>('shortcuts_reload');

// --- Theme commands ---

export const getThemes = () => invoke<Theme[]>('themes_list');

// --- Notification commands ---

export const notificationShow = (title: string, body: string) =>
  invoke<void>('notification_show', { title, body });

// --- Window commands ---

export const setWindowVisibility = (visible: boolean) =>
  invoke<void>('window_set_visibility', { visible });

// --- Audio commands ---

export const getCustomAudioInfo = () => invoke<CustomAudioInfo>('audio_get_custom_info');

/** Copy `srcPath` to the config dir for `cue`; returns the display name. */
export const setCustomAudio = (cue: string, srcPath: string) =>
  invoke<string>('audio_set_custom', { cue, srcPath });

/** Delete the custom file for `cue` and revert to the built-in sound. */
export const clearCustomAudio = (cue: string) => invoke<void>('audio_clear_custom', { cue });

/** Open a native file picker filtered to audio formats. Returns a path or null. */
export const openAudioFilePicker = (): Promise<string | null> =>
  dialogOpen({
    multiple: false,
    filters: [{ name: 'Audio', extensions: ['mp3', 'wav', 'ogg'] }],
  }) as Promise<string | null>;

// --- Diagnostic log commands ---

/** Open the application log directory in the OS file manager. */
export const openLogDir = () => invoke<void>('open_log_dir');

/** Return the resolved log directory path as a string. */
export const getLogDir = () => invoke<string>('get_log_dir');

/** Return the compile-time build version string (e.g. `1.0.0-dev.80+20b2d87`). */
export const appVersion = () => invoke<string>('app_version');

// --- Sessions commands ---

export const clearSessionHistory = () => invoke<void>('sessions_clear');

// --- Stats commands ---

/** Daily + weekly data + streak in one call (Today and This Week tabs). */
export const statsGetDetailed = () => invoke<DetailedStats>('stats_get_detailed');

/** Heatmap entries + lifetime totals (All Time tab). */
export const statsGetHeatmap = () => invoke<HeatmapStats>('stats_get_heatmap');

// --- Platform commands ---

export const accessibilityTrusted = () => invoke<boolean>('accessibility_trusted');

/** Returns true if the system tray is usable on this platform/install.
 *  On Linux this probes for libayatana-appindicator3 / libappindicator3 at
 *  runtime; on macOS and Windows it always returns true. */
export const traySupported = () => invoke<boolean>('tray_supported');

// --- Exercise commands ---

export const exerciseGetState = () => invoke<ExerciseState>('exercise_get_state');
export const exerciseStart = () => invoke<void>('exercise_start');
/** Log the running bout; restarts focus if its break is already over. */
export const exerciseStop = () => invoke<void>('exercise_stop');
export const exerciseDiscard = () => invoke<void>('exercise_discard');
export const exerciseSkip = () => invoke<void>('exercise_skip');

export const exerciseList = () => invoke<Exercise[]>('exercise_list');
export const exerciseAdd = (name: string) => invoke<void>('exercise_add', { name });
export const exerciseRename = (id: number, name: string) =>
  invoke<void>('exercise_rename', { id, name });
/** Set the weight used for an exercise; `null` removes it. */
export const exerciseSetWeight = (id: number, weightKg: number | null) =>
  invoke<void>('exercise_set_weight', { id, weightKg });
export const exerciseDelete = (id: number) => invoke<void>('exercise_delete', { id });
export const exerciseReorder = (ids: number[]) => invoke<void>('exercise_reorder', { ids });

/** Tally for the week containing `date`; the current week if omitted. */
export const exerciseWeek = (date: string | null = null) =>
  invoke<ExerciseWeek>('exercise_week', { date });
export const exerciseBouts = (exerciseId: number, date: string) =>
  invoke<ExerciseBout[]>('exercise_bouts', { exerciseId, date });
export const exerciseTotals = () => invoke<ExerciseTotal[]>('exercise_totals');
export const exerciseUpdateBout = (id: number, durationSecs: number) =>
  invoke<void>('exercise_update_bout', { id, durationSecs });
export const exerciseDeleteBout = (id: number) => invoke<void>('exercise_delete_bout', { id });

/** Newest entries and weekly totals, for one exercise or (`null`) all of them. */
export const exerciseHistory = (exerciseId: number | null, limit: number) =>
  invoke<ExerciseHistory>('exercise_history', { exerciseId, limit });
/** Change a log entry, or add one if `id` is null. */
export const exerciseSaveEntry = (id: number | null, entry: ExerciseEntryInput) =>
  invoke<void>('exercise_save_entry', { id, entry });

/** Move the exercise file (`null` = default folder). Resolves to 'exists', with
 *  nothing changed, if the folder already holds one and `useExisting` is false. */
export const exerciseChangeDir = (dir: string | null, useExisting = false) =>
  invoke<'done' | 'exists'>('exercise_change_dir', { dir, useExisting });
export const exerciseRetry = () => invoke<void>('exercise_retry');
export const exerciseOpenDir = () => invoke<void>('exercise_open_dir');

/** Open a native folder picker. Returns a path, or null if cancelled. */
export const openFolderPicker = (defaultPath: string): Promise<string | null> =>
  dialogOpen({ directory: true, multiple: false, defaultPath }) as Promise<string | null>;

// --- Event listeners ---

export const onExerciseChanged = (cb: (state: ExerciseState) => void): Promise<UnlistenFn> =>
  listen<ExerciseState>('exercise:changed', (e) => cb(e.payload));

export const onTimerStarted = (cb: () => void): Promise<UnlistenFn> =>
  listen('timer:started', () => cb());

export const onTimerTick = (
  cb: (payload: { elapsed_secs: number; total_secs: number }) => void
): Promise<UnlistenFn> =>
  listen<{ elapsed_secs: number; total_secs: number }>('timer:tick', (e) => cb(e.payload));

export const onTimerPaused = (
  cb: (payload: { elapsed_secs: number }) => void
): Promise<UnlistenFn> => listen<{ elapsed_secs: number }>('timer:paused', (e) => cb(e.payload));

export const onTimerResumed = (
  cb: (payload: { elapsed_secs: number }) => void
): Promise<UnlistenFn> => listen<{ elapsed_secs: number }>('timer:resumed', (e) => cb(e.payload));

export const onRoundChange = (cb: (state: TimerState) => void): Promise<UnlistenFn> =>
  listen<TimerState>('timer:round-change', (e) => cb(e.payload));

export const onTimerReset = (cb: (state: TimerState) => void): Promise<UnlistenFn> =>
  listen<TimerState>('timer:reset', (e) => cb(e.payload));

export const onSettingsChanged = (cb: (settings: Settings) => void): Promise<UnlistenFn> =>
  listen<Settings>('settings:changed', (e) => cb(e.payload));

export const onThemesChanged = (cb: (themes: Theme[]) => void): Promise<UnlistenFn> =>
  listen<Theme[]>('themes:changed', (e) => cb(e.payload));

export const onSessionsCleared = (cb: () => void): Promise<UnlistenFn> =>
  listen<void>('sessions:cleared', () => cb());
