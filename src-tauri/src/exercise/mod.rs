/// Exercise tracking: which exercise is next, the bout stopwatch, and the log.
///
/// `ExerciseManager` is registered as Tauri state. The running bout is held
/// here rather than in the webview, so it survives hiding the window.
pub mod commands;
pub mod store;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rusqlite::Connection;
use serde::Serialize;

use crate::timer::sequence::RoundType;
use store::{Exercise, DB_FILE_NAME};

/// Settings-table key holding a custom storage folder. Absent = default folder.
pub const DIR_SETTING_KEY: &str = "exercise_dir";

/// Everything the UI needs to draw the exercise panel.
/// Emitted as `exercise:changed` and returned by most exercise commands.
#[derive(Debug, Clone, Serialize)]
pub struct ExerciseState {
    /// Why the exercise file cannot be used, or `None` when all is well.
    pub error: Option<String>,
    pub dir: String,
    pub is_default_dir: bool,
    /// The running exercise, or the next one if no bout is running.
    pub exercise_id: Option<i64>,
    pub name: String,
    pub weight_kg: Option<f64>,
    /// 1-based position in the sequence; 0 if unknown.
    pub number: u32,
    pub total: u32,
    /// A break has begun and its exercise is still to be done.
    pub due: bool,
    pub running: bool,
    pub elapsed_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DirChange {
    Done,
    /// The chosen folder already holds an exercise file; nothing was changed.
    Exists,
}

struct Bout {
    exercise: Exercise,
    started_at: i64,
    clock: Instant,
    started_in_break: bool,
    /// Set by the first Stop, so a retry after a failed save logs the real time.
    stopped_secs: Option<u32>,
}

impl Bout {
    fn elapsed_secs(&self) -> u32 {
        self.stopped_secs
            .unwrap_or_else(|| self.clock.elapsed().as_secs() as u32)
    }
}

struct Inner {
    dir: PathBuf,
    conn: Result<Connection, String>,
    due: bool,
    bout: Option<Bout>,
}

pub struct ExerciseManager {
    default_dir: PathBuf,
    inner: Mutex<Inner>,
}

/// Decide whether finishing a bout restarts the focus period.
///
/// Only when a focus round is current, meaning the break is over, and the bout
/// belonged to a break. Extra bouts during focus never cost focus time.
fn restarts_focus(current_round: RoundType, due: bool, started_in_break: bool) -> bool {
    current_round == RoundType::Work && (due || started_in_break)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Open the file in `dir`. A missing file is only created in the default
/// folder: a missing custom folder usually means an unplugged drive, and
/// silently starting an empty history there would hide the real one.
fn open_dir(dir: &Path, is_default: bool) -> Result<Connection, String> {
    let path = dir.join(DB_FILE_NAME);
    let result = if is_default && !path.exists() {
        store::create(&path)
    } else {
        store::open_existing(&path)
    };
    match &result {
        Ok(_) => log::info!("[exercise] opened {}", path.display()),
        Err(e) => log::error!("[exercise] cannot open {}: {e}", path.display()),
    }
    result
}

impl ExerciseManager {
    pub fn new(default_dir: PathBuf, custom_dir: Option<PathBuf>) -> Arc<Self> {
        let dir = custom_dir.unwrap_or_else(|| default_dir.clone());
        let conn = open_dir(&dir, dir == default_dir);
        Arc::new(Self {
            default_dir,
            inner: Mutex::new(Inner { dir, conn, due: false, bout: None }),
        })
    }

    fn snapshot(&self, inner: &Inner) -> ExerciseState {
        let mut state = ExerciseState {
            error: None,
            dir: inner.dir.display().to_string(),
            is_default_dir: inner.dir == self.default_dir,
            exercise_id: None,
            name: String::new(),
            weight_kg: None,
            number: 0,
            total: 0,
            due: inner.due,
            running: false,
            elapsed_secs: 0,
        };
        let loaded = inner.conn.as_ref().map_err(Clone::clone).and_then(|conn| {
            Ok((store::list(conn)?, store::current(conn, unix_now())?))
        });
        match loaded {
            Ok((list, next)) => {
                state.total = list.len() as u32;
                state.exercise_id = Some(next.id);
                state.name = next.name;
                state.weight_kg = next.weight_kg;
                if let Some(bout) = &inner.bout {
                    state.exercise_id = Some(bout.exercise.id);
                    state.name = bout.exercise.name.clone();
                    state.weight_kg = bout.exercise.weight_kg;
                }
                if let Some(i) = list.iter().position(|e| Some(e.id) == state.exercise_id) {
                    state.number = i as u32 + 1;
                    // Pick up changes made while the bout is running.
                    state.name = list[i].name.clone();
                    state.weight_kg = list[i].weight_kg;
                }
            }
            Err(e) => {
                state.error = Some(e);
                if let Some(bout) = &inner.bout {
                    state.name = bout.exercise.name.clone();
                    state.weight_kg = bout.exercise.weight_kg;
                }
            }
        }
        if let Some(bout) = &inner.bout {
            state.running = true;
            state.elapsed_secs = bout.elapsed_secs();
        }
        state
    }

    pub fn state(&self) -> ExerciseState {
        self.snapshot(&self.inner.lock().unwrap())
    }

    /// Run a storage operation, or report why the file is unavailable.
    pub fn with_store<T>(
        &self,
        f: impl FnOnce(&Connection, i64) -> Result<T, String>,
    ) -> Result<T, String> {
        let inner = self.inner.lock().unwrap();
        f(inner.conn.as_ref().map_err(Clone::clone)?, unix_now())
    }

    /// Called when a break begins.
    pub fn mark_due(&self) {
        self.inner.lock().unwrap().due = true;
    }

    pub fn start(&self, current_round: RoundType) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.bout.is_some() {
            return Ok(());
        }
        let now = unix_now();
        let exercise = store::current(inner.conn.as_ref().map_err(Clone::clone)?, now)?;
        log::info!("[exercise] start '{}'", exercise.name);
        inner.bout = Some(Bout {
            exercise,
            started_at: now,
            clock: Instant::now(),
            started_in_break: current_round != RoundType::Work,
            stopped_secs: None,
        });
        Ok(())
    }

    /// Log the running bout. Returns whether focus must restart from the top.
    /// If saving fails the bout is kept, with its time frozen, for a retry.
    pub fn stop(&self, current_round: RoundType) -> Result<bool, String> {
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let Some(bout) = inner.bout.as_mut() else {
            return Ok(false);
        };
        let secs = bout.elapsed_secs();
        bout.stopped_secs = Some(secs);
        let conn = inner.conn.as_ref().map_err(Clone::clone)?;
        store::log_bout(conn, &bout.exercise, bout.started_at, secs, unix_now())?;
        log::info!("[exercise] logged '{}' {secs}s", bout.exercise.name);
        let restart = restarts_focus(current_round, inner.due, bout.started_in_break);
        inner.bout = None;
        inner.due = false;
        Ok(restart)
    }

    pub fn discard(&self) {
        self.inner.lock().unwrap().bout = None;
    }

    /// Move on without logging anything. Ignored while a bout is running.
    pub fn skip(&self) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.bout.is_some() {
            return Ok(());
        }
        let now = unix_now();
        let conn = inner.conn.as_ref().map_err(Clone::clone)?;
        store::advance_from(conn, store::current(conn, now)?.id, now)?;
        inner.due = false;
        Ok(())
    }

    /// Try again after the file was unavailable.
    pub fn retry(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.conn.is_err() {
            inner.conn = open_dir(&inner.dir, inner.dir == self.default_dir);
        }
    }

    pub fn dir(&self) -> PathBuf {
        self.inner.lock().unwrap().dir.clone()
    }

    /// Move the exercise file to `new_dir` (`None` = default folder).
    ///
    /// The old file is removed only after the copy is verified and `persist`
    /// has saved the new location. A file already in the target folder is
    /// never overwritten: it is either adopted (`use_existing`) or reported.
    /// When adopting, the previous file stays where it was.
    pub fn change_dir(
        &self,
        new_dir: Option<PathBuf>,
        use_existing: bool,
        persist: impl FnOnce(Option<&Path>) -> Result<(), String>,
    ) -> Result<DirChange, String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.bout.is_some() {
            return Err("bout_running".to_string());
        }
        let new_dir = new_dir.unwrap_or_else(|| self.default_dir.clone());
        if new_dir == inner.dir && inner.conn.is_ok() {
            return Ok(DirChange::Done);
        }
        let old_path = inner.dir.join(DB_FILE_NAME);
        let new_path = new_dir.join(DB_FILE_NAME);
        let custom = (new_dir != self.default_dir).then_some(new_dir.as_path());

        if new_path.exists() {
            if !use_existing {
                return Ok(DirChange::Exists);
            }
            let conn = store::open_existing(&new_path)?;
            persist(custom)?;
            inner.conn = Ok(conn);
        } else {
            let (conn, moved) = match &inner.conn {
                Ok(old) => (store::copy_verified(old, &old_path, &new_path)?, true),
                Err(_) => (store::create(&new_path)?, false),
            };
            if let Err(e) = persist(custom) {
                drop(conn);
                let _ = std::fs::remove_file(&new_path);
                return Err(e);
            }
            // Assigning drops the old connection, which releases the old file.
            inner.conn = Ok(conn);
            if moved {
                if let Err(e) = std::fs::remove_file(&old_path) {
                    log::warn!("[exercise] could not remove {}: {e}", old_path.display());
                }
            }
        }
        log::info!("[exercise] storage folder is now {}", new_dir.display());
        inner.dir = new_dir;
        Ok(DirChange::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    use RoundType::{LongBreak, ShortBreak, Work};

    /// Temporary folder that is removed when the test ends.
    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("pomogrit-mgr-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn join(&self, s: &str) -> PathBuf {
            self.0.join(s)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn manager(t: &TempDir) -> Arc<ExerciseManager> {
        ExerciseManager::new(t.join("default"), None)
    }

    fn logged(m: &ExerciseManager) -> u32 {
        m.with_store(|c, _| store::totals(c))
            .unwrap()
            .iter()
            .map(|t| t.count)
            .sum()
    }

    #[test]
    fn stop_during_the_break_leaves_the_timer_alone() {
        let t = TempDir::new();
        let m = manager(&t);
        for brk in [ShortBreak, LongBreak] {
            m.mark_due();
            m.start(brk).unwrap();
            assert!(!m.stop(brk).unwrap());
        }
        assert_eq!(logged(&m), 2);
    }

    #[test]
    fn stop_after_the_break_restarts_focus() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(ShortBreak).unwrap();
        assert!(m.stop(Work).unwrap());
    }

    #[test]
    fn starting_late_also_restarts_focus() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(Work).unwrap();
        assert!(m.stop(Work).unwrap());
    }

    #[test]
    fn stop_in_the_following_break_leaves_the_timer_alone() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(Work).unwrap();
        m.mark_due();
        assert!(!m.stop(ShortBreak).unwrap());
    }

    #[test]
    fn extra_bout_during_focus_does_not_restart() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(ShortBreak).unwrap();
        m.stop(ShortBreak).unwrap();
        m.start(Work).unwrap();
        assert!(!m.stop(Work).unwrap());
        assert_eq!(logged(&m), 2);
    }

    #[test]
    fn second_bout_begun_in_the_break_still_restarts_if_it_overruns() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(ShortBreak).unwrap();
        m.stop(ShortBreak).unwrap();
        m.start(ShortBreak).unwrap();
        assert!(m.stop(Work).unwrap());
    }

    #[test]
    fn discard_and_skip_log_nothing() {
        let t = TempDir::new();
        let m = manager(&t);
        m.mark_due();
        m.start(ShortBreak).unwrap();
        m.discard();
        let s = m.state();
        assert!(!s.running && s.due && s.number == 1);
        m.skip().unwrap();
        let s = m.state();
        assert!(!s.due && s.number == 2);
        assert_eq!(logged(&m), 0);
        // Stop without a running bout is harmless.
        assert!(!m.stop(Work).unwrap());
    }

    #[test]
    fn position_and_log_survive_a_restart() {
        let t = TempDir::new();
        {
            let m = manager(&t);
            m.start(ShortBreak).unwrap();
            m.stop(ShortBreak).unwrap();
        }
        let m = manager(&t);
        assert_eq!(m.state().number, 2);
        assert_eq!(logged(&m), 1);
    }

    #[test]
    fn changing_folder_moves_the_file() {
        let t = TempDir::new();
        let m = manager(&t);
        m.start(ShortBreak).unwrap();
        m.stop(ShortBreak).unwrap();
        let mut saved = None;
        let r = m.change_dir(Some(t.join("new")), false, |d| {
            saved = d.map(Path::to_path_buf);
            Ok(())
        });
        assert_eq!(r.unwrap(), DirChange::Done);
        assert_eq!(saved, Some(t.join("new")));
        assert_eq!(logged(&m), 1);
        assert!(t.join("new").join(DB_FILE_NAME).exists());
        assert!(!t.join("default").join(DB_FILE_NAME).exists());
        // Back to the default folder clears the custom setting.
        m.change_dir(None, false, |d| {
            assert!(d.is_none());
            Ok(())
        })
        .unwrap();
        assert!(m.state().is_default_dir);
        assert_eq!(logged(&m), 1);
    }

    #[test]
    fn existing_file_is_reported_then_adopted_but_never_overwritten() {
        let t = TempDir::new();
        {
            let other = ExerciseManager::new(t.join("other"), None);
            for _ in 0..3 {
                other.start(ShortBreak).unwrap();
                other.stop(ShortBreak).unwrap();
            }
        }
        let m = manager(&t);
        let r = m.change_dir(Some(t.join("other")), false, |_| panic!("must not persist"));
        assert_eq!(r.unwrap(), DirChange::Exists);
        assert_eq!(logged(&m), 0);
        m.change_dir(Some(t.join("other")), true, |_| Ok(())).unwrap();
        assert_eq!(logged(&m), 3);
        assert!(t.join("default").join(DB_FILE_NAME).exists(), "previous file must be kept");
    }

    #[test]
    fn failed_persist_keeps_the_old_file_in_use() {
        let t = TempDir::new();
        let m = manager(&t);
        let r = m.change_dir(Some(t.join("new")), false, |_| Err("disk full".into()));
        assert!(r.is_err());
        assert!(m.state().is_default_dir && m.state().error.is_none());
        assert!(!t.join("new").join(DB_FILE_NAME).exists());
    }

    #[test]
    fn missing_custom_folder_is_reported_not_recreated() {
        let t = TempDir::new();
        let gone = t.join("usb");
        let m = ExerciseManager::new(t.join("default"), Some(gone.clone()));
        assert!(m.state().error.is_some());
        assert!(m.start(ShortBreak).is_err());
        assert!(!gone.exists());
        // Plugging the drive back in and retrying recovers.
        drop(store::create(&gone.join(DB_FILE_NAME)).unwrap());
        m.retry();
        assert!(m.state().error.is_none());
    }

    #[test]
    fn folder_cannot_change_during_a_bout() {
        let t = TempDir::new();
        let m = manager(&t);
        m.start(ShortBreak).unwrap();
        assert_eq!(
            m.change_dir(Some(t.join("new")), false, |_| Ok(())).unwrap_err(),
            "bout_running"
        );
    }
}
