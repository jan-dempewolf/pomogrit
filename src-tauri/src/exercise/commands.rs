/// Tauri commands for exercise tracking.
///
/// Every command that changes something emits `exercise:changed` with the new
/// `ExerciseState`, so all windows stay in sync.
use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use super::store::{self, Bout, EntryInput, Exercise, ExerciseTotal, ExerciseWeek, History};
use super::{DirChange, ExerciseManager, ExerciseState, DIR_SETTING_KEY};
use crate::db::DbState;
use crate::settings;
use crate::timer::TimerController;

type Exercises<'a> = State<'a, Arc<ExerciseManager>>;

/// Broadcast the current exercise state to all windows.
pub fn emit_changed(app: &AppHandle) {
    if let Some(m) = app.try_state::<Arc<ExerciseManager>>() {
        let _ = app.emit("exercise:changed", m.state());
    }
}

/// Emit after a command, whether it succeeded or not, then pass its result on.
fn done<T>(app: &AppHandle, result: Result<T, String>) -> Result<T, String> {
    if let Err(e) = &result {
        log::warn!("[exercise] {e}");
    }
    emit_changed(app);
    result
}

#[tauri::command]
pub fn exercise_get_state(ex: Exercises) -> ExerciseState {
    ex.state()
}

#[tauri::command]
pub fn exercise_start(
    ex: Exercises,
    timer: State<'_, TimerController>,
    app: AppHandle,
) -> Result<(), String> {
    done(&app, ex.start(timer.current_round()))
}

/// Log the bout. If its break is already over, focus restarts from the top.
#[tauri::command]
pub fn exercise_stop(
    ex: Exercises,
    timer: State<'_, TimerController>,
    app: AppHandle,
) -> Result<(), String> {
    let restart = done(&app, ex.stop(timer.current_round()))?;
    if restart {
        timer.restart_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn exercise_discard(ex: Exercises, app: AppHandle) {
    ex.discard();
    emit_changed(&app);
}

#[tauri::command]
pub fn exercise_skip(ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.skip())
}

#[tauri::command]
pub fn exercise_list(ex: Exercises) -> Result<Vec<Exercise>, String> {
    ex.with_store(|c, _| store::list(c))
}

#[tauri::command]
pub fn exercise_add(name: String, ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::add(c, &name)))
}

#[tauri::command]
pub fn exercise_rename(id: i64, name: String, ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::rename(c, id, &name)))
}

/// Set or (`None`) remove the weight used for an exercise.
#[tauri::command]
pub fn exercise_set_weight(
    id: i64,
    weight_kg: Option<f64>,
    ex: Exercises,
    app: AppHandle,
) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::set_weight(c, id, weight_kg)))
}

#[tauri::command]
pub fn exercise_delete(id: i64, ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.with_store(|c, now| store::delete(c, id, now)))
}

#[tauri::command]
pub fn exercise_reorder(ids: Vec<i64>, ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::reorder(c, &ids)))
}

/// Weekly tally for the week containing `date`; the current week if omitted.
#[tauri::command]
pub fn exercise_week(date: Option<String>, ex: Exercises) -> Result<ExerciseWeek, String> {
    ex.with_store(|c, now| store::week(c, date.as_deref(), now))
}

#[tauri::command]
pub fn exercise_bouts(exercise_id: i64, date: String, ex: Exercises) -> Result<Vec<Bout>, String> {
    ex.with_store(|c, _| store::bouts(c, exercise_id, &date))
}

#[tauri::command]
pub fn exercise_totals(ex: Exercises) -> Result<Vec<ExerciseTotal>, String> {
    ex.with_store(|c, _| store::totals(c))
}

#[tauri::command]
pub fn exercise_update_bout(
    id: i64,
    duration_secs: u32,
    ex: Exercises,
    app: AppHandle,
) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::update_bout(c, id, duration_secs)))
}

#[tauri::command]
pub fn exercise_delete_bout(id: i64, ex: Exercises, app: AppHandle) -> Result<(), String> {
    done(&app, ex.with_store(|c, _| store::delete_bout(c, id)))
}

/// Newest entries and weekly totals, for one exercise or (`None`) all of them.
#[tauri::command]
pub fn exercise_history(
    exercise_id: Option<i64>,
    limit: u32,
    ex: Exercises,
) -> Result<History, String> {
    ex.with_store(|c, now| store::history(c, exercise_id, limit, now))
}

/// Change a log entry, or add one if `id` is `None`.
#[tauri::command]
pub fn exercise_save_entry(
    id: Option<i64>,
    entry: EntryInput,
    ex: Exercises,
    app: AppHandle,
) -> Result<(), String> {
    done(&app, ex.with_store(|c, now| store::save_entry(c, id, &entry, now)))
}

/// Move the exercise file to another folder (`None` = default folder).
#[tauri::command]
pub fn exercise_change_dir(
    dir: Option<String>,
    use_existing: bool,
    ex: Exercises,
    db: State<'_, DbState>,
    app: AppHandle,
) -> Result<DirChange, String> {
    let result = ex.change_dir(dir.map(PathBuf::from), use_existing, |custom| {
        let conn = db.lock().map_err(|e| e.to_string())?;
        match custom {
            Some(path) => {
                let path = path.to_str().ok_or("unsupported folder name")?;
                settings::save_setting(&conn, DIR_SETTING_KEY, path)
            }
            None => settings::delete_setting(&conn, DIR_SETTING_KEY),
        }
        .map_err(|e| e.to_string())
    });
    done(&app, result)
}

/// Try to open the exercise file again after it was unavailable.
#[tauri::command]
pub fn exercise_retry(ex: Exercises, app: AppHandle) {
    ex.retry();
    emit_changed(&app);
}

/// Open the storage folder in the OS file manager.
#[tauri::command]
pub fn exercise_open_dir(ex: Exercises) -> Result<(), String> {
    tauri_plugin_opener::open_path(ex.dir(), None::<&str>).map_err(|e| e.to_string())
}
