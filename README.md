<img src="./static/app-icon.svg" width="96" height="96" alt="PomoGrit icon" />

# PomoGrit

A Pomodoro timer that gives you one short exercise for every break, times it, and keeps a permanent workout record.

PomoGrit is a fork of [Pomotroid](https://github.com/Splode/pomotroid) by Christopher Murphy. The timer, themes, tray icon, statistics and most settings come from there.

Concept and design decisions by Jan Dempewolf; code written with Claude Opus 5.6 in [Claude Code](https://claude.com/claude-code).

## Install

Download the file for your system from the [latest release](https://github.com/oblique-labs/pomogrit/releases/latest):

- **Windows 10/11 (64-bit):** run `PomoGrit_<version>_x64-setup.exe`. It is not signed, so Windows may show a warning: click "More info", then "Run anyway".
- **Ubuntu 22.04 or newer (64-bit Intel/AMD):** run `sudo apt install ./PomoGrit_<version>_amd64.deb` in the download folder.

## How it works

1. Focus for 25 minutes. When the bell rings, the 5-minute break begins and the next exercise is highlighted.
2. Press **Start** when you begin the exercise and **Stop** when you are back at your desk. The exercise and its duration are logged.
3. If the break is still running, it simply continues. If it is already over, focus restarts at the full 25 minutes.

You can start late: the exercise stays available after the break has ended.

| When you press Stop                                       | The Pomodoro timer                    |
| --------------------------------------------------------- | ------------------------------------- |
| The break is still running                                | Continues unchanged                   |
| The break is over                                         | Restarts focus from the top           |
| The _next_ break has already begun                        | Continues unchanged                   |
| Extra exercise during focus, after the due one was logged | Continues unchanged; it is logged too |

**Discard** cancels a running exercise without logging it. **Skip** moves on to the next one.

## Sequence

PomoGrit starts with three placeholders: Exercise One, Exercise Two and Exercise Three. Replace them with your own in **Settings → Exercises**, where you can rename, add, remove and reorder exercises. Removing an exercise keeps its history.

The sequence advances with every logged or skipped exercise, carries over from day to day, and restarts at number 1 every Monday.

## Weights

For exercises with a weight, enter it in kg next to the name in **Settings → Exercises**, for example 16. It is shown with the exercise and saved with every logged entry, so earlier entries keep the weight you used at the time.

## Weekly table

**Statistics → Exercises** shows tally marks per exercise and weekday, with a different color for each day. It starts empty every Monday; earlier weeks stay available with the arrows. Click the marks of a day to see, correct or delete individual entries.

The table can also be shown in the main window: **Settings → Exercises → Show in Main Window**.

## History

**Statistics → History** lists every logged exercise, newest first. Click **Edit** to change the exercise, date, time, weight or duration of an entry, **Delete** to remove it, or **Add entry** to log something you forgot. The graph above the list shows the exercise time of the last 12 weeks. Both can be limited to one exercise.

## Your data

The complete exercise history is one SQLite file, `pomogrit-exercises.db`. By default it is in the folder `PomoGrit` in your user directory. **Settings → Exercises → Storage location** moves it elsewhere. To back it up, copy the file.

| Table          | Contents                                                                                        |
| -------------- | ----------------------------------------------------------------------------------------------- |
| `exercises`    | `id`, `name`, `position`, `archived`, `weight_kg`                                               |
| `exercise_log` | `exercise_id`, `exercise_name`, `started_at` (Unix time, seconds), `duration_secs`, `weight_kg` |
| `state`        | position in the sequence                                                                        |

An exercise that is running when you quit PomoGrit is not logged.

## Other features

- Adjustable focus and break durations; optional long breaks (off by default), which include an exercise too
- 38 color themes plus [custom themes](./THEMES.md)
- Tray icon, desktop notifications, custom sounds, keyboard shortcuts, compact mode
- 8 languages
- Optional local WebSocket server that reports the timer state

## Build it yourself

Requires [Node.js](https://nodejs.org) 22+ and [Rust](https://rustup.rs). See [CONTRIBUTING.md](./CONTRIBUTING.md).

```bash
npm install
npm run tauri dev      # run in development mode
npm run tauri build    # build the installer
```

The Windows installer is created in `src-tauri/target/release/bundle/`. It is not signed, so Windows may show a warning on first launch. PomoGrit is developed and tested on Windows. The Ubuntu package has had a basic test on Ubuntu 22.04 and 24.04; macOS is untested.

## License

MIT. Copyright © Christopher Murphy (Pomotroid) and PomoGrit contributors. See [LICENSE](./LICENSE).
