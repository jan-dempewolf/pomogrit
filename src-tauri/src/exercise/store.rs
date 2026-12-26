/// SQLite storage for exercises and the permanent exercise log.
///
/// This lives in its own file (`pomogrit-exercises.db`), separate from the app
/// settings database, so the user can move it, back it up, or keep it in a
/// synced folder. For that reason it uses the default rollback journal rather
/// than WAL: outside a write there is always exactly one file on disk.
///
/// All calendar logic uses local time and weeks that start on Monday. A bout
/// belongs to the day on which it was started.
use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const DB_FILE_NAME: &str = "pomogrit-exercises.db";

/// Upper bound for a hand-edited duration (just under 24 hours).
const MAX_BOUT_SECS: u32 = 86_399;
const MAX_NAME_CHARS: usize = 60;
const MAX_WEIGHT_KG: f64 = 999.0;
const HISTORY_WEEKS: u32 = 12;

/// Placeholders for a new file; users enter their own exercises in Settings.
pub const DEFAULT_EXERCISES: &[&str] = &["Exercise One", "Exercise Two", "Exercise Three"];

const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
    CREATE TABLE exercises (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        name     TEXT NOT NULL,
        position INTEGER NOT NULL,
        archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN (0, 1)),
        weight_kg REAL
    );
    CREATE TABLE exercise_log (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        exercise_id   INTEGER NOT NULL REFERENCES exercises(id),
        exercise_name TEXT NOT NULL,
        started_at    INTEGER NOT NULL,
        duration_secs INTEGER NOT NULL CHECK(duration_secs > 0),
        weight_kg     REAL
    );
    CREATE INDEX idx_exercise_log_started_at ON exercise_log(started_at);
    CREATE TABLE state (
        key   TEXT PRIMARY KEY NOT NULL,
        value TEXT NOT NULL
    );
";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exercise {
    pub id: i64,
    pub name: String,
    /// Weight currently used, if any.
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct WeekRow {
    pub exercise_id: i64,
    pub name: String,
    /// True when the exercise was deleted but still has bouts in this week.
    pub archived: bool,
    /// Current week: the weight in use. Other weeks: the last one logged there.
    pub weight_kg: Option<f64>,
    /// Number of bouts per day, Monday first.
    pub counts: Vec<u32>,
}

#[derive(Debug, Serialize)]
pub struct ExerciseWeek {
    /// The seven local dates of the week ("YYYY-MM-DD"), Monday first.
    pub days: Vec<String>,
    pub today: String,
    pub is_current: bool,
    pub rows: Vec<WeekRow>,
}

#[derive(Debug, Serialize)]
pub struct Bout {
    pub id: i64,
    /// Local start time ("HH:MM").
    pub time: String,
    pub duration_secs: u32,
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ExerciseTotal {
    pub exercise_id: i64,
    pub name: String,
    pub count: u32,
    pub total_secs: i64,
}

/// One row of the history list.
#[derive(Debug, Serialize)]
pub struct LogEntry {
    pub id: i64,
    pub exercise_id: i64,
    pub name: String,
    /// Local start date ("YYYY-MM-DD") and time ("HH:MM").
    pub date: String,
    pub time: String,
    pub duration_secs: u32,
    /// Weight used at the time, which may differ from the current one.
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct History {
    /// Number of matching entries, which may exceed `entries.len()`.
    pub total: u32,
    pub entries: Vec<LogEntry>,
    /// The most recent weeks, oldest first, including weeks without exercise.
    pub weeks: Vec<WeekTotal>,
}

#[derive(Debug, Serialize)]
pub struct WeekTotal {
    pub monday: String,
    pub count: u32,
    pub total_secs: i64,
}

/// New values for a log entry, as entered by hand.
#[derive(Debug, Deserialize)]
pub struct EntryInput {
    pub exercise_id: i64,
    pub date: String,
    pub time: String,
    pub duration_secs: u32,
    pub weight_kg: Option<f64>,
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------
// Opening
// ---------------------------------------------------------------------------

/// Create a new database at `path` with the default exercises.
/// Fails if a file is already there.
pub fn create(path: &Path) -> Result<Connection, String> {
    if path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let conn = Connection::open(path).map_err(err)?;
    if let Err(e) = init(&conn, DEFAULT_EXERCISES) {
        drop(conn);
        // Nothing of value can be in a file that failed to initialise.
        let _ = std::fs::remove_file(path);
        return Err(err(e));
    }
    Ok(conn)
}

/// Open an existing database, verifying that it really is a PomoGrit file.
pub fn open_existing(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!("{} was not found", path.display()));
    }
    // No CREATE flag: never leave an empty database behind by accident.
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'
             AND name IN ('exercises', 'exercise_log', 'state')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if tables != 3 {
        return Err(format!("{} is not a PomoGrit exercise file", path.display()));
    }
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if version > SCHEMA_VERSION {
        return Err(format!(
            "{} was created by a newer version of PomoGrit",
            path.display()
        ));
    }
    conn.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
    add_weight_columns(&conn).map_err(err)?;
    Ok(conn)
}

/// Files from PomoGrit 1.0 have no weights. `user_version` stays the same on
/// purpose: 1.0 ignores the extra columns, so it can still use the file.
fn add_weight_columns(conn: &Connection) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for table in ["exercises", "exercise_log"] {
        let exists: bool = tx.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = 'weight_kg'",
            [table],
            |r| r.get(0),
        )?;
        if !exists {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN weight_kg REAL;"))?;
        }
    }
    tx.commit()
}

/// Create the schema and seed the given exercises.
fn init(conn: &Connection, names: &[&str]) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(SCHEMA)?;
    for (i, name) in names.iter().enumerate() {
        tx.execute(
            "INSERT INTO exercises (name, position) VALUES (?1, ?2)",
            params![name, i as i64 + 1],
        )?;
    }
    tx.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
    tx.commit()
}

/// Copy the database file and verify the copy before returning it opened.
/// The caller must make sure nothing writes to `from` meanwhile.
pub fn copy_verified(source: &Connection, from: &Path, to: &Path) -> Result<Connection, String> {
    if to.exists() {
        return Err(format!("{} already exists", to.display()));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let verify = || -> Result<Connection, String> {
        std::fs::copy(from, to).map_err(|e| e.to_string())?;
        let copy = open_existing(to)?;
        let check: String = copy
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(err)?;
        let count = |c: &Connection| -> Result<i64, String> {
            c.query_row("SELECT COUNT(*) FROM exercise_log", [], |r| r.get(0))
                .map_err(err)
        };
        if check != "ok" || count(source)? != count(&copy)? {
            return Err("the copied exercise file could not be verified".to_string());
        }
        Ok(copy)
    };
    verify().inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

// ---------------------------------------------------------------------------
// Exercise list
// ---------------------------------------------------------------------------

/// Active exercises in sequence order.
pub fn list(conn: &Connection) -> Result<Vec<Exercise>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, weight_kg FROM exercises WHERE archived = 0 ORDER BY position, id")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok(Exercise { id: r.get(0)?, name: r.get(1)?, weight_kg: r.get(2)? }))
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

/// Trim and validate a name. `own_id` is the exercise being renamed, if any.
fn check_name(conn: &Connection, name: &str, own_id: Option<i64>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("empty_name".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("name_too_long".to_string());
    }
    let lower = name.to_lowercase();
    if list(conn)?
        .iter()
        .any(|e| Some(e.id) != own_id && e.name.to_lowercase() == lower)
    {
        return Err("duplicate_name".to_string());
    }
    Ok(name.to_string())
}

/// Append an exercise to the sequence. Re-adding a deleted exercise restores
/// it, so its earlier history continues under the same entry.
pub fn add(conn: &Connection, name: &str) -> Result<(), String> {
    let name = check_name(conn, name, None)?;
    let lower = name.to_lowercase();
    let archived: Vec<Exercise> = {
        let mut stmt = conn
            .prepare("SELECT id, name, weight_kg FROM exercises WHERE archived = 1 ORDER BY id DESC")
            .map_err(err)?;
        let rows = stmt
            .query_map([], |r| Ok(Exercise { id: r.get(0)?, name: r.get(1)?, weight_kg: r.get(2)? }))
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)?
    };
    let position: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM exercises WHERE archived = 0",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    match archived.iter().find(|e| e.name.to_lowercase() == lower) {
        Some(old) => conn.execute(
            "UPDATE exercises SET archived = 0, name = ?1, position = ?2 WHERE id = ?3",
            params![name, position, old.id],
        ),
        None => conn.execute(
            "INSERT INTO exercises (name, position) VALUES (?1, ?2)",
            params![name, position],
        ),
    }
    .map_err(err)?;
    Ok(())
}

pub fn rename(conn: &Connection, id: i64, name: &str) -> Result<(), String> {
    let name = check_name(conn, name, Some(id))?;
    conn.execute("UPDATE exercises SET name = ?1 WHERE id = ?2", params![name, id])
        .map_err(err)?;
    Ok(())
}

/// Validate a weight. Zero means the same as no weight.
fn check_weight(weight_kg: Option<f64>) -> Result<Option<f64>, String> {
    match weight_kg {
        Some(w) if !(0.0..=MAX_WEIGHT_KG).contains(&w) => Err("invalid_weight".to_string()),
        Some(w) => Ok(Some((w * 100.0).round() / 100.0).filter(|w| *w > 0.0)),
        None => Ok(None),
    }
}

/// Set the weight for future bouts. Logged bouts keep theirs.
pub fn set_weight(conn: &Connection, id: i64, weight_kg: Option<f64>) -> Result<(), String> {
    conn.execute(
        "UPDATE exercises SET weight_kg = ?1 WHERE id = ?2",
        params![check_weight(weight_kg)?, id],
    )
    .map_err(err)?;
    Ok(())
}

/// Remove an exercise from the sequence. Its logged bouts are kept.
pub fn delete(conn: &Connection, id: i64, now: i64) -> Result<(), String> {
    let active = list(conn)?;
    if !active.iter().any(|e| e.id == id) {
        return Ok(());
    }
    if active.len() == 1 {
        return Err("last_exercise".to_string());
    }
    let tx = conn.unchecked_transaction().map_err(err)?;
    // Hand the turn to the following exercise before this one disappears.
    if current(&tx, now)?.id == id {
        advance_from(&tx, id, now)?;
    }
    tx.execute("UPDATE exercises SET archived = 1 WHERE id = ?1", [id])
        .map_err(err)?;
    tx.commit().map_err(err)
}

/// Apply a new order. `ids` must contain every active exercise exactly once.
pub fn reorder(conn: &Connection, ids: &[i64]) -> Result<(), String> {
    let mut have: Vec<i64> = list(conn)?.iter().map(|e| e.id).collect();
    let mut want = ids.to_vec();
    have.sort_unstable();
    want.sort_unstable();
    if have != want {
        return Err("the exercise list has changed; please try again".to_string());
    }
    let tx = conn.unchecked_transaction().map_err(err)?;
    for (i, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE exercises SET position = ?1 WHERE id = ?2",
            params![i as i64 + 1, id],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}

// ---------------------------------------------------------------------------
// Sequence position
// ---------------------------------------------------------------------------

fn get_state(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row("SELECT value FROM state WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .map_err(err)
}

fn set_state(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(err)?;
    Ok(())
}

/// Local date of the Monday of the week containing `now` (unix seconds).
pub fn monday_of(conn: &Connection, now: i64) -> Result<String, String> {
    conn.query_row(
        "SELECT date(?1, 'unixepoch', 'localtime', 'weekday 0', '-6 days')",
        [now],
        |r| r.get(0),
    )
    .map_err(err)
}

/// The exercise that is up next. In a new week this is always the first one.
pub fn current(conn: &Connection, now: i64) -> Result<Exercise, String> {
    let active = list(conn)?;
    let first = active.first().ok_or("there are no exercises")?;
    if get_state(conn, "week")?.as_deref() != Some(&monday_of(conn, now)?) {
        return Ok(first.clone());
    }
    let next: Option<i64> = get_state(conn, "next_exercise_id")?.and_then(|v| v.parse().ok());
    Ok(active
        .iter()
        .find(|e| Some(e.id) == next)
        .unwrap_or(first)
        .clone())
}

/// Move the turn to the exercise that follows `id`, wrapping at the end.
pub fn advance_from(conn: &Connection, id: i64, now: i64) -> Result<(), String> {
    let position: i64 = conn
        .query_row("SELECT position FROM exercises WHERE id = ?1", [id], |r| r.get(0))
        .map_err(err)?;
    let next: i64 = conn
        .query_row(
            "SELECT id FROM exercises WHERE archived = 0 AND id != ?2
             ORDER BY position <= ?1, position, id LIMIT 1",
            params![position, id],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?
        .unwrap_or(id);
    set_state(conn, "next_exercise_id", &next.to_string())?;
    set_state(conn, "week", &monday_of(conn, now)?)
}

// ---------------------------------------------------------------------------
// Log
// ---------------------------------------------------------------------------

/// Record a finished bout and move on to the next exercise, atomically.
pub fn log_bout(
    conn: &Connection,
    exercise: &Exercise,
    started_at: i64,
    duration_secs: u32,
    now: i64,
) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(err)?;
    tx.execute(
        // Name and weight as they are now, in case they were changed meanwhile.
        "INSERT INTO exercise_log (exercise_id, exercise_name, started_at, duration_secs, weight_kg)
         SELECT id, name, ?2, ?3, weight_kg FROM exercises WHERE id = ?1",
        params![exercise.id, started_at, duration_secs.max(1)],
    )
    .map_err(err)?;
    // A bout that ran past midnight into Monday belongs to the old week; the
    // new week still starts at the first exercise.
    if monday_of(&tx, started_at)? == monday_of(&tx, now)? {
        advance_from(&tx, exercise.id, now)?;
    }
    tx.commit().map_err(err)
}

pub fn update_bout(conn: &Connection, id: i64, duration_secs: u32) -> Result<(), String> {
    if !(1..=MAX_BOUT_SECS).contains(&duration_secs) {
        return Err("invalid duration".to_string());
    }
    conn.execute(
        "UPDATE exercise_log SET duration_secs = ?1 WHERE id = ?2",
        params![duration_secs, id],
    )
    .map_err(err)?;
    Ok(())
}

pub fn delete_bout(conn: &Connection, id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM exercise_log WHERE id = ?1", [id])
        .map_err(err)?;
    Ok(())
}

/// The newest `limit` entries and weekly totals, optionally for one exercise.
pub fn history(
    conn: &Connection,
    exercise_id: Option<i64>,
    limit: u32,
    now: i64,
) -> Result<History, String> {
    let total = conn
        .query_row(
            "SELECT COUNT(*) FROM exercise_log WHERE ?1 IS NULL OR exercise_id = ?1",
            [exercise_id],
            |r| r.get(0),
        )
        .map_err(err)?;
    let mut stmt = conn
        .prepare(
            "SELECT l.id, l.exercise_id, e.name,
                    date(l.started_at, 'unixepoch', 'localtime'),
                    strftime('%H:%M', l.started_at, 'unixepoch', 'localtime'),
                    l.duration_secs, l.weight_kg
             FROM exercise_log l JOIN exercises e ON e.id = l.exercise_id
             WHERE ?1 IS NULL OR l.exercise_id = ?1
             ORDER BY l.started_at DESC, l.id DESC LIMIT ?2",
        )
        .map_err(err)?;
    let entries = stmt
        .query_map(params![exercise_id, limit], |r| {
            Ok(LogEntry {
                id: r.get(0)?,
                exercise_id: r.get(1)?,
                name: r.get(2)?,
                date: r.get(3)?,
                time: r.get(4)?,
                duration_secs: r.get(5)?,
                weight_kg: r.get(6)?,
            })
        })
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;

    let mut stmt = conn
        .prepare(
            "WITH RECURSIVE w(i, monday) AS (
                 SELECT ?3 - 1, date(?2, 'unixepoch', 'localtime', 'weekday 0', '-6 days')
                 UNION ALL SELECT i - 1, date(monday, '-7 days') FROM w WHERE i > 0
             )
             SELECT w.monday, COUNT(l.id), COALESCE(SUM(l.duration_secs), 0)
             FROM w LEFT JOIN exercise_log l
               ON date(l.started_at, 'unixepoch', 'localtime')
                  BETWEEN w.monday AND date(w.monday, '+6 days')
              AND (?1 IS NULL OR l.exercise_id = ?1)
             GROUP BY w.monday ORDER BY w.monday",
        )
        .map_err(err)?;
    let weeks = stmt
        .query_map(params![exercise_id, now, HISTORY_WEEKS], |r| {
            Ok(WeekTotal { monday: r.get(0)?, count: r.get(1)?, total_secs: r.get(2)? })
        })
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    Ok(History { total, entries, weeks })
}

/// Change entry `id`, or add a new one if `None`. Never moves the sequence.
pub fn save_entry(
    conn: &Connection,
    id: Option<i64>,
    input: &EntryInput,
    now: i64,
) -> Result<(), String> {
    if !(1..=MAX_BOUT_SECS).contains(&input.duration_secs) {
        return Err("invalid_duration".to_string());
    }
    let weight_kg = check_weight(input.weight_kg)?;
    let name: String = conn
        .query_row("SELECT name FROM exercises WHERE id = ?1", [input.exercise_id], |r| r.get(0))
        .map_err(err)?;
    let local = format!("{} {}", input.date, input.time);
    // Keep the exact second (and side of a clock change) if the time is unchanged.
    let unchanged: Option<i64> = conn
        .query_row(
            "SELECT started_at FROM exercise_log WHERE id = ?1
             AND strftime('%Y-%m-%d %H:%M', started_at, 'unixepoch', 'localtime') = ?2",
            params![id, local],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let started_at = match unchanged {
        Some(t) => t,
        None => conn
            .query_row("SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)", [&local], |r| {
                r.get::<_, Option<i64>>(0)
            })
            .map_err(err)?
            .ok_or("invalid_time")?,
    };
    if started_at > now {
        return Err("future_time".to_string());
    }
    let changed = match id {
        Some(id) => conn.execute(
            "UPDATE exercise_log SET exercise_id = ?1, exercise_name = ?2,
             started_at = ?3, duration_secs = ?4, weight_kg = ?5 WHERE id = ?6",
            params![input.exercise_id, name, started_at, input.duration_secs, weight_kg, id],
        ),
        None => conn.execute(
            "INSERT INTO exercise_log
             (exercise_id, exercise_name, started_at, duration_secs, weight_kg)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![input.exercise_id, name, started_at, input.duration_secs, weight_kg],
        ),
    }
    .map_err(err)?;
    if changed == 0 {
        return Err("this entry no longer exists".to_string());
    }
    Ok(())
}

/// Tally for the week containing `date`, or the current week if `None`.
pub fn week(conn: &Connection, date: Option<&str>, now: i64) -> Result<ExerciseWeek, String> {
    let this_monday = monday_of(conn, now)?;
    let monday = match date {
        None => this_monday.clone(),
        Some(d) => conn
            .query_row("SELECT date(?1, 'weekday 0', '-6 days')", [d], |r| {
                r.get::<_, Option<String>>(0)
            })
            .map_err(err)?
            .ok_or("invalid date")?,
    };
    let days: Vec<String> = (0..7)
        .map(|i| {
            conn.query_row("SELECT date(?1, ?2)", params![monday, format!("+{i} days")], |r| r.get(0))
                .map_err(err)
        })
        .collect::<Result<_, String>>()?;
    let today: String = conn
        .query_row("SELECT date(?1, 'unixepoch', 'localtime')", [now], |r| r.get(0))
        .map_err(err)?;

    let mut counts: HashMap<i64, Vec<u32>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT exercise_id, date(started_at, 'unixepoch', 'localtime') AS day, COUNT(*)
                 FROM exercise_log WHERE day BETWEEN ?1 AND ?2 GROUP BY exercise_id, day",
            )
            .map_err(err)?;
        let rows = stmt
            .query_map(params![days[0], days[6]], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, u32>(2)?))
            })
            .map_err(err)?;
        for row in rows {
            let (id, day, n) = row.map_err(err)?;
            if let Some(i) = days.iter().position(|d| *d == day) {
                counts.entry(id).or_insert_with(|| vec![0; 7])[i] = n;
            }
        }
    }

    // SQLite takes weight_kg from the row that has the maximum.
    let mut stmt = conn
        .prepare(
            "SELECT exercise_id, weight_kg, MAX(started_at) FROM exercise_log
             WHERE date(started_at, 'unixepoch', 'localtime') BETWEEN ?1 AND ?2
             GROUP BY exercise_id",
        )
        .map_err(err)?;
    let logged: HashMap<i64, Option<f64>> = stmt
        .query_map(params![days[0], days[6]], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;

    let is_current = monday == this_monday;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, archived, weight_kg FROM exercises ORDER BY archived, position, id",
        )
        .map_err(err)?;
    let all: Vec<(i64, String, bool, Option<f64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    let rows = all
        .into_iter()
        .filter(|(id, _, archived, _)| !archived || counts.contains_key(id))
        .map(|(exercise_id, name, archived, weight_kg)| WeekRow {
            exercise_id,
            name,
            archived,
            weight_kg: if is_current && !archived {
                weight_kg
            } else {
                logged.get(&exercise_id).copied().flatten()
            },
            counts: counts.get(&exercise_id).cloned().unwrap_or_else(|| vec![0; 7]),
        })
        .collect();

    Ok(ExerciseWeek { is_current, days, today, rows })
}

/// Individual bouts of one exercise on one local date.
pub fn bouts(conn: &Connection, exercise_id: i64, date: &str) -> Result<Vec<Bout>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, strftime('%H:%M', started_at, 'unixepoch', 'localtime'), duration_secs, weight_kg
             FROM exercise_log
             WHERE exercise_id = ?1 AND date(started_at, 'unixepoch', 'localtime') = ?2
             ORDER BY started_at, id",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map(params![exercise_id, date], |r| {
            Ok(Bout {
                id: r.get(0)?,
                time: r.get(1)?,
                duration_secs: r.get(2)?,
                weight_kg: r.get(3)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

/// All-time count and duration per exercise that has ever been done.
pub fn totals(conn: &Connection) -> Result<Vec<ExerciseTotal>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.name, COUNT(*), SUM(l.duration_secs)
             FROM exercise_log l JOIN exercises e ON e.id = l.exercise_id
             GROUP BY e.id ORDER BY e.archived, e.position, e.id",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ExerciseTotal {
                exercise_id: r.get(0)?,
                name: r.get(1)?,
                count: r.get(2)?,
                total_secs: r.get(3)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const SEVEN: &[&str] = &["One", "Two", "Three", "Four", "Five", "Six", "Seven"];

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init(&conn, SEVEN).unwrap();
        conn
    }

    /// Unix timestamp of a local wall-clock time, in any timezone.
    fn at(conn: &Connection, local: &str) -> i64 {
        conn.query_row("SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)", [local], |r| r.get(0))
            .unwrap()
    }

    fn do_current(conn: &Connection, now: i64, secs: u32) -> String {
        let ex = current(conn, now).unwrap();
        log_bout(conn, &ex, now, secs, now + secs as i64).unwrap();
        ex.name
    }

    fn input(exercise_id: i64, date: &str, time: &str, duration_secs: u32) -> EntryInput {
        EntryInput {
            exercise_id,
            date: date.into(),
            time: time.into(),
            duration_secs,
            weight_kg: None,
        }
    }

    #[test]
    fn weight_is_logged_with_each_bout_and_kept_when_it_changes() {
        let conn = setup();
        let now = at(&conn, "2026-12-23 10:00:00");
        set_weight(&conn, 1, Some(12.5)).unwrap();
        do_current(&conn, now, 60);
        set_weight(&conn, 1, Some(16.0)).unwrap();
        assert_eq!(list(&conn).unwrap()[0].weight_kg, Some(16.0));
        assert_eq!(bouts(&conn, 1, "2026-12-23").unwrap()[0].weight_kg, Some(12.5));
        do_current(&conn, now + 100, 60);

        let h = history(&conn, None, 10, now + 200).unwrap();
        assert_eq!((h.entries[0].weight_kg, h.entries[1].weight_kg), (None, Some(12.5)));
        let heavier = EntryInput { weight_kg: Some(20.0), ..input(1, "2026-12-23", "10:00", 60) };
        save_entry(&conn, Some(h.entries[1].id), &heavier, now + 200).unwrap();
        assert_eq!(history(&conn, Some(1), 10, now).unwrap().entries[0].weight_kg, Some(20.0));
        assert_eq!(list(&conn).unwrap()[0].weight_kg, Some(16.0));

        // This week shows the weight in use; a past week the last one logged.
        assert_eq!(week(&conn, None, now + 200).unwrap().rows[0].weight_kg, Some(16.0));
        let next_week = now + 7 * 86_400;
        let past = week(&conn, Some("2026-12-23"), next_week).unwrap();
        assert_eq!((past.rows[0].weight_kg, past.rows[1].weight_kg), (Some(20.0), None));

        set_weight(&conn, 1, Some(0.0)).unwrap();
        assert_eq!(list(&conn).unwrap()[0].weight_kg, None);
        for bad in [-1.0, 1000.0, f64::NAN] {
            assert_eq!(set_weight(&conn, 1, Some(bad)).unwrap_err(), "invalid_weight");
        }
    }

    #[test]
    fn files_from_version_1_0_gain_weights_and_keep_their_data() {
        let dir = std::env::temp_dir().join(format!("pomogrit-v1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(DB_FILE_NAME);
        let old = create(&path).unwrap();
        let names: Vec<String> = list(&old).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, DEFAULT_EXERCISES);
        do_current(&old, at(&old, "2026-12-23 10:00:00"), 98);
        old.execute_batch(
            "ALTER TABLE exercises DROP COLUMN weight_kg;
             ALTER TABLE exercise_log DROP COLUMN weight_kg;",
        )
        .unwrap();
        drop(old);

        for _ in 0..2 {
            let conn = open_existing(&path).unwrap();
            let b = &bouts(&conn, 1, "2026-12-23").unwrap()[0];
            assert_eq!((b.duration_secs, b.weight_kg), (98, None));
            set_weight(&conn, 1, Some(8.0)).unwrap();
            // Statements of version 1.0 still work.
            conn.execute(
                "INSERT INTO exercise_log (exercise_id, exercise_name, started_at, duration_secs)
                 VALUES (2, 'Exercise Two', 0, 5)",
                [],
            )
            .unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn entries_can_be_added_and_edited_without_moving_the_sequence() {
        let conn = setup();
        let now = at(&conn, "2026-12-23 18:00:00");
        do_current(&conn, at(&conn, "2026-12-23 10:15:42"), 60);
        save_entry(&conn, None, &input(3, "2026-12-14", "09:30", 75), now).unwrap();

        let h = history(&conn, None, 100, now).unwrap();
        assert_eq!(h.total, 2);
        let e = &h.entries[0];
        assert_eq!((e.name.as_str(), e.date.as_str(), e.time.as_str()), ("One", "2026-12-23", "10:15"));
        assert_eq!((h.entries[1].name.as_str(), h.entries[1].duration_secs), ("Three", 75));

        // Same minute: the original second survives.
        save_entry(&conn, Some(e.id), &input(2, "2026-12-23", "10:15", 98), now).unwrap();
        let row: (i64, String, i64, u32) = conn
            .query_row(
                "SELECT exercise_id, exercise_name, started_at, duration_secs FROM exercise_log WHERE id = ?1",
                [e.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row, (2, "Two".into(), at(&conn, "2026-12-23 10:15:42"), 98));

        save_entry(&conn, Some(e.id), &input(2, "2026-12-22", "08:05", 98), now).unwrap();
        let h = history(&conn, Some(2), 100, now).unwrap();
        assert_eq!((h.total, h.entries[0].date.as_str(), h.entries[0].time.as_str()), (1, "2026-12-22", "08:05"));
        assert_eq!(current(&conn, now).unwrap().name, "Two");
    }

    #[test]
    fn invalid_entries_are_refused() {
        let conn = setup();
        let now = at(&conn, "2026-12-23 18:00:00");
        let save = |id, i: EntryInput| save_entry(&conn, id, &i, now).unwrap_err();
        assert_eq!(save(None, input(1, "2026-12-23", "18:01", 60)), "future_time");
        assert_eq!(save(None, input(1, "", "", 60)), "invalid_time");
        assert_eq!(save(None, input(1, "2026-12-23", "25:00", 60)), "invalid_time");
        assert_eq!(save(None, input(1, "2026-12-23", "10:00", 0)), "invalid_duration");
        assert!(!save(None, input(99, "2026-12-23", "10:00", 60)).is_empty());
        assert!(save(Some(5), input(1, "2026-12-23", "10:00", 60)).contains("no longer"));
        assert_eq!(history(&conn, None, 100, now).unwrap().total, 0);
    }

    #[test]
    fn history_limits_rows_and_sums_twelve_weeks() {
        let conn = setup();
        let now = at(&conn, "2026-12-23 18:00:00");
        for (id, date) in [(1, "2026-12-21"), (1, "2026-12-20"), (2, "2026-12-14"), (1, "2026-10-05"), (1, "2026-10-04")] {
            save_entry(&conn, None, &input(id, date, "00:00", 60), now).unwrap();
        }
        let h = history(&conn, None, 2, now).unwrap();
        assert_eq!((h.total, h.entries.len(), h.weeks.len()), (5, 2, 12));
        assert_eq!((h.weeks[0].monday.as_str(), h.weeks[0].count), ("2026-10-05", 1));
        assert_eq!((h.weeks[10].count, h.weeks[10].total_secs), (2, 120));
        assert_eq!((h.weeks[11].monday.as_str(), h.weeks[11].count), ("2026-12-21", 1));
        assert_eq!(history(&conn, Some(1), 100, now).unwrap().weeks[10].count, 1);
    }

    #[test]
    fn sequence_runs_in_order_and_wraps() {
        let conn = setup();
        let now = at(&conn, "2026-12-22 10:00:00");
        let done: Vec<String> = (0..8).map(|i| do_current(&conn, now + i * 1800, 60)).collect();
        assert_eq!(&done[..7], SEVEN);
        assert_eq!(done[7], "One");
    }

    #[test]
    fn sequence_carries_over_days_but_restarts_on_monday() {
        let conn = setup();
        do_current(&conn, at(&conn, "2026-12-24 10:00:00"), 60);
        // Friday and Sunday continue; Monday starts over.
        assert_eq!(current(&conn, at(&conn, "2026-12-25 10:00:00")).unwrap().name, "Two");
        assert_eq!(current(&conn, at(&conn, "2026-12-27 23:59:59")).unwrap().name, "Two");
        let monday = at(&conn, "2026-12-28 00:00:00");
        assert_eq!(current(&conn, monday).unwrap().name, "One");
        do_current(&conn, monday, 60);
        assert_eq!(current(&conn, monday + 90).unwrap().name, "Two");
    }

    #[test]
    fn monday_uses_whichever_exercise_is_first() {
        let conn = setup();
        let mut ids: Vec<i64> = list(&conn).unwrap().iter().map(|e| e.id).collect();
        ids.reverse();
        reorder(&conn, &ids).unwrap();
        assert_eq!(current(&conn, at(&conn, "2026-12-28 09:00:00")).unwrap().name, "Seven");
    }

    #[test]
    fn bout_crossing_into_monday_keeps_new_week_at_first_exercise() {
        let conn = setup();
        let start = at(&conn, "2026-12-27 23:59:30");
        let ex = current(&conn, start).unwrap();
        log_bout(&conn, &ex, start, 90, start + 90).unwrap();
        assert_eq!(current(&conn, start + 90).unwrap().name, "One");
        // Counted on Sunday of the old week.
        let w = week(&conn, Some("2026-12-27"), start + 90).unwrap();
        assert_eq!(w.rows[0].counts, vec![0, 0, 0, 0, 0, 0, 1]);
        assert!(!w.is_current);
    }

    #[test]
    fn week_tally_counts_per_day_and_starts_empty_on_monday() {
        let conn = setup();
        let mon = at(&conn, "2026-12-21 09:00:00");
        let tue = at(&conn, "2026-12-22 09:00:00");
        for i in 0..12 {
            do_current(&conn, mon + i * 1800, 60);
        }
        for i in 0..18 {
            do_current(&conn, tue + i * 1800, 60);
        }
        let w = week(&conn, None, tue).unwrap();
        assert_eq!(w.days[0], "2026-12-21");
        assert_eq!(w.days[6], "2026-12-27");
        assert_eq!(w.today, "2026-12-22");
        assert!(w.is_current);
        let sum = |d: usize| w.rows.iter().map(|r| r.counts[d]).sum::<u32>();
        assert_eq!((sum(0), sum(1), sum(2)), (12, 18, 0));
        assert_eq!(w.rows[0].counts[0], 2);
        assert_eq!(w.rows[6].counts[0], 1);

        let next = week(&conn, None, at(&conn, "2026-12-28 09:00:00")).unwrap();
        assert!(next.rows.iter().all(|r| r.counts.iter().all(|c| *c == 0)));
        // The record itself is kept.
        assert_eq!(totals(&conn).unwrap().iter().map(|t| t.count).sum::<u32>(), 30);
    }

    #[test]
    fn bouts_can_be_listed_corrected_and_deleted() {
        let conn = setup();
        let now = at(&conn, "2026-12-22 10:32:00");
        do_current(&conn, now, 98);
        let id = current(&conn, at(&conn, "2026-12-28 09:00:00")).unwrap().id;
        let b = bouts(&conn, id, "2026-12-22").unwrap();
        assert_eq!((b[0].time.as_str(), b[0].duration_secs), ("10:32", 98));
        update_bout(&conn, b[0].id, 45).unwrap();
        assert_eq!(bouts(&conn, id, "2026-12-22").unwrap()[0].duration_secs, 45);
        assert!(update_bout(&conn, b[0].id, 0).is_err());
        delete_bout(&conn, b[0].id).unwrap();
        assert!(bouts(&conn, id, "2026-12-22").unwrap().is_empty());
    }

    #[test]
    fn rename_and_delete_keep_history() {
        let conn = setup();
        let now = at(&conn, "2026-12-22 10:00:00");
        do_current(&conn, now, 60);
        let id = list(&conn).unwrap()[0].id;
        rename(&conn, id, "  Star jumps ").unwrap();
        assert_eq!(week(&conn, None, now).unwrap().rows[0].name, "Star jumps");

        delete(&conn, id, now).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 6);
        let w = week(&conn, None, now).unwrap();
        let last = w.rows.last().unwrap();
        assert!(last.archived && last.name == "Star jumps" && last.counts[1] == 1);

        // Adding it again continues the same history.
        add(&conn, "star jumps").unwrap();
        assert_eq!(list(&conn).unwrap().last().unwrap().id, id);
    }

    #[test]
    fn deleting_the_current_exercise_passes_the_turn_on() {
        let conn = setup();
        let now = at(&conn, "2026-12-22 10:00:00");
        do_current(&conn, now, 60);
        let cur = current(&conn, now).unwrap();
        assert_eq!(cur.name, "Two");
        delete(&conn, cur.id, now).unwrap();
        assert_eq!(current(&conn, now).unwrap().name, "Three");
    }

    #[test]
    fn names_are_validated_and_one_exercise_must_remain() {
        let conn = setup();
        assert_eq!(add(&conn, "   ").unwrap_err(), "empty_name");
        assert_eq!(add(&conn, "SIX").unwrap_err(), "duplicate_name");
        assert_eq!(add(&conn, &"x".repeat(61)).unwrap_err(), "name_too_long");
        let ids: Vec<i64> = list(&conn).unwrap().iter().map(|e| e.id).collect();
        for id in &ids[1..] {
            delete(&conn, *id, 0).unwrap();
        }
        assert_eq!(delete(&conn, ids[0], 0).unwrap_err(), "last_exercise");
        // A single exercise simply repeats.
        advance_from(&conn, ids[0], 0).unwrap();
        assert_eq!(current(&conn, 0).unwrap().id, ids[0]);
    }

    #[test]
    fn reorder_rejects_a_stale_list() {
        let conn = setup();
        assert!(reorder(&conn, &[1, 2, 3]).is_err());
    }

    #[test]
    fn foreign_files_are_rejected_untouched() {
        let dir = std::env::temp_dir().join(format!("pomogrit-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(DB_FILE_NAME);
        std::fs::write(&path, b"not a database").unwrap();
        assert!(open_existing(&path).is_err());
        assert!(create(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"not a database");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
