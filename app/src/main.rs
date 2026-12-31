#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cad;
mod download;

use billableflow_core::backup::{self, Found, Outcome, Settings, Summary};
use billableflow_core::import::Plan;
use billableflow_core::report::{csv, Filter, Report};
use billableflow_core::cad::{cad_name, Reminder, Status, Watch, REMIND_AFTER_MS};
use billableflow_core::online::Offer;
use billableflow_core::store::{Change, Entry, Project, Store, WorkType};
use billableflow_core::timer::{Job, Timer};
use billableflow_core::update::{self, Update};
use chrono::{Duration, Local};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, State, WebviewWindow, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

type Res<T> = Result<T, String>;
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Inner {
    store: Result<Store, String>,
    records: PathBuf,
    settings: Settings,
    settings_file: PathBuf,
    backup_error: Option<String>,
    watch: Watch,
    reminder: Option<Reminder>,
    /// The small timer was moved, and its new place is not saved yet.
    moved: bool,
    /// When she was asked about closing with the timer on, until the page shows the question.
    close_asked: Option<i64>,
    /// She chose to close anyway.
    leaving: bool,
}
struct App(Mutex<Inner>);

impl App {
    fn get(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Inner {
    fn save_settings(&mut self) -> Res<()> {
        self.moved = false;
        self.settings.save(&self.settings_file).map_err(text)
    }
    fn store(&mut self) -> Res<&mut Store> {
        self.store.as_mut().map_err(|e| e.clone())
    }
    fn backup(&mut self, kind: &str) -> Res<Outcome> {
        let done = match &self.store {
            Ok(s) => s.backup(&self.settings, kind).map_err(text),
            Err(e) => Err(e.clone()),
        };
        self.backup_error = done.as_ref().err().cloned();
        let o = done?;
        self.settings.last_backup = Some(o.clone());
        self.save_settings()?;
        Ok(o)
    }
    /// Whether to ask before closing. Never blocks a page that has stopped answering:
    /// if the last question did not appear within two seconds, closing works.
    fn ask_before_closing(&mut self) -> bool {
        let t = now();
        let running = self.store().ok().and_then(|s| s.timer(t).ok().flatten()).is_some_and(|t| t.running);
        if self.leaving || !running || self.close_asked.is_some_and(|at| t - at > 2000) {
            return false;
        }
        self.close_asked.get_or_insert(t);
        true
    }
    /// True when there are changes that are not in a good backup yet.
    fn stale(&self) -> bool {
        let Ok(s) = &self.store else { return false };
        let rev = s.revision().unwrap_or(0);
        rev > 0 && self.settings.last_backup.as_ref().is_none_or(|b| b.revision != rev || b.second_error.is_some())
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn now() -> i64 {
    Local::now().timestamp_millis()
}

#[derive(Serialize)]
struct Everything {
    projects: Vec<Project>,
    entries: Vec<Entry>,
    timer: Option<Timer>,
    work_types: Vec<WorkType>,
    today: String,
}
#[derive(Serialize)]
struct BackupState {
    settings: Settings,
    error: Option<String>,
    google_drive: Option<PathBuf>,
    version: &'static str,
    starts_with_windows: bool,
}

#[tauri::command]
fn load(app: State<App>) -> Res<Everything> {
    let mut a = app.get();
    let s = a.store()?;
    Ok(Everything {
        projects: s.projects().map_err(text)?,
        entries: s.entries().map_err(text)?,
        timer: s.timer(now()).map_err(text)?,
        work_types: s.work_types().map_err(text)?,
        today: Local::now().format("%Y-%m-%d").to_string(),
    })
}
#[tauri::command]
fn timer(app: State<App>) -> Res<Option<Timer>> {
    app.get().store()?.timer(now()).map_err(text)
}
/// How long "Ask in 30 minutes" lasts.
const LATER_MS: i64 = 30 * 60 * 1000;

/// `from` is set when she chose to count time already worked.
#[tauri::command(async)]
fn timer_start(app: AppHandle, state: State<App>, job: Job, from: Option<i64>) -> Res<()> {
    let t = now();
    state.get().store()?.timer_start(job, from.unwrap_or(t), t).map_err(text)?;
    close_reminder(&app);
    Ok(())
}
#[tauri::command]
fn timer_edit(app: State<App>, job: Job) -> Res<()> {
    app.get().store()?.timer_edit(job).map_err(text)
}
#[tauri::command]
fn timer_action(window: WebviewWindow, app: State<App>, action: String) -> Res<Option<Entry>> {
    let done = act(&mut app.get(), &action)?;
    if window.label() != "main" {
        let _ = window.emit_to("main", "changed", ());
    }
    Ok(done)
}
fn act(a: &mut Inner, action: &str) -> Res<Option<Entry>> {
    let s = a.store()?;
    match action {
        "pause" => s.timer_pause(now()).map(|_| None),
        "resume" => s.timer_resume(now()).map(|_| None),
        "stop" => s.timer_stop(now()).map(Some),
        "discard" => s.timer_discard().map(|_| None),
        "count" => s.timer_gap(true, now()).map(|_| None),
        "skip" => s.timer_gap(false, now()).map(|_| None),
        _ => return Err("Unknown timer action".into()),
    }
    .map_err(text)
}
#[tauri::command]
fn save_project(app: State<App>, project: Project) -> Res<Project> {
    app.get().store()?.save_project(project).map_err(text)
}
#[tauri::command]
fn save_work_types(app: State<App>, list: Vec<WorkType>) -> Res<()> {
    app.get().store()?.save_work_types(&list).map_err(text)
}
#[tauri::command]
fn save_entry(app: State<App>, entry: Entry) -> Res<Entry> {
    app.get().store()?.save_entry(entry).map_err(text)
}
#[tauri::command]
fn delete_entry(app: State<App>, id: String) -> Res<()> {
    app.get().store()?.delete_entry(&id).map_err(text)
}
#[tauri::command]
fn undelete_entry(app: State<App>, id: String) -> Res<()> {
    app.get().store()?.undelete_entry(&id).map_err(text)
}
#[tauri::command]
fn set_billed(app: State<App>, ids: Vec<String>, billed: bool) -> Res<usize> {
    app.get().store()?.set_billed(&ids, billed).map_err(text)
}
#[tauri::command]
fn history(app: State<App>, id: String) -> Res<Vec<Change>> {
    app.get().store()?.history(&id).map_err(text)
}
#[tauri::command]
fn report(app: State<App>, filter: Filter) -> Res<Report> {
    app.get().store()?.report(&filter).map_err(text)
}
#[tauri::command]
fn save_csv(app: State<App>, filter: Filter, path: PathBuf) -> Res<()> {
    let r = app.get().store()?.report(&filter).map_err(text)?;
    std::fs::write(&path, csv(&r)).map_err(|e| format!("Could not save the file. If it is open in Excel, close it and try again. ({e})"))
}
#[tauri::command]
fn print(window: WebviewWindow) -> Res<()> {
    window.print().map_err(text)
}

#[tauri::command]
fn backup_state(app: State<App>) -> BackupState {
    let a = app.get();
    BackupState { settings: a.settings.clone(), error: a.backup_error.clone(), google_drive: google_drive(), version: VERSION, starts_with_windows: cad::starts_with_windows() }
}
#[tauri::command(async)]
fn backups(app: State<App>) -> Vec<Found> {
    let s = app.get().settings.clone();
    backup::list(&s)
}
#[tauri::command(async)]
fn backup_now(app: State<App>) -> Res<Outcome> {
    app.get().backup("manual")
}
#[tauri::command(async)]
fn preview(path: PathBuf) -> Res<Summary> {
    backup::preview(&path).map_err(text)
}
#[tauri::command(async)]
fn restore(app: State<App>, path: PathBuf) -> Res<()> {
    let mut a = app.get();
    let Inner { store, records, settings, .. } = &mut *a;
    match store {
        Ok(s) => {
            s.restore(settings, &path).map_err(text)?;
        }
        Err(_) => *store = Ok(backup::recover(records, &path).map_err(text)?),
    }
    Ok(())
}
/// Changes one setting. Switches use "on" and "off".
#[tauri::command(async)]
fn set_setting(app: State<App>, key: String, value: Option<String>) -> Res<()> {
    let mut a = app.get();
    let path = value.clone().filter(|v| !v.is_empty()).map(PathBuf::from);
    let s = &mut a.settings;
    match key.as_str() {
        "local" if path.is_some() && path != s.second_dir => s.local_dir = path.unwrap(),
        "second" if path.as_ref() != Some(&s.local_dir) => {
            s.second_dir = path;
            if let Some(b) = &mut s.last_backup {
                b.second_error = None;
            }
        }
        "local" | "second" => return Err("Choose two different folders for the backups.".into()),
        "updates" => s.update_dir = path,
        "online" => s.online_off = value.as_deref() == Some("off"),
        "reminder" => s.reminder_off = value.as_deref() == Some("off"),
        "add-cad" => {
            if let Some(v) = value.filter(|v| !s.cad_programs.contains(v)) {
                s.cad_programs.push(v);
            }
        }
        "remove-cad" => s.cad_programs.retain(|p| Some(p) != value.as_ref()),
        "startup" => cad::set_starts_with_windows(value.as_deref() == Some("on")).map_err(text)?,
        "name" => s.report_name = value.unwrap_or_default().trim().into(),
        _ => return Err("Unknown setting".into()),
    }
    a.save_settings()
}
#[tauri::command(async)]
fn open_programs(app: State<App>) -> Vec<String> {
    let added = app.get().settings.cad_programs.clone();
    cad::open_programs().into_iter().filter(|p| cad_name(p, &added).is_none()).collect()
}
#[tauri::command]
fn reminder(app: State<App>) -> Option<Reminder> {
    app.get().reminder.clone()
}
#[tauri::command]
fn reminder_status(app: State<App>) -> Status {
    app.get().watch.status(now())
}
#[tauri::command]
fn reminder_wake(app: State<App>) {
    app.get().watch.wake();
}
/// "later" is half an hour, "today" is until midnight, "resume" restarts a paused timer.
#[tauri::command(async)]
fn reminder_answer(app: AppHandle, state: State<App>, answer: String) -> Res<()> {
    {
        let mut a = state.get();
        let t = Local::now();
        match answer.as_str() {
            "resume" => a.store()?.timer_resume(now()).map_err(text)?,
            "today" => {
                let next = (t.date_naive() + Duration::days(1)).and_time(chrono::NaiveTime::MIN).and_local_timezone(Local);
                a.watch.quiet(next.earliest().unwrap_or(t + Duration::hours(12)).timestamp_millis());
            }
            _ => a.watch.snooze(now() + LATER_MS),
        }
    }
    close_reminder(&app);
    Ok(())
}
/// `describe` puts the cursor in the Work box, which must be filled in before saving.
#[tauri::command(async)]
fn show_main(app: AppHandle, describe: Option<bool>) {
    if describe == Some(true) {
        let _ = app.emit_to("main", "describe", ());
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The question about closing is on the screen.
#[tauri::command]
fn close_shown(app: State<App>) {
    app.get().close_asked = None;
}
#[tauri::command(async)]
fn close_answer(window: WebviewWindow, app: State<App>, minimize: bool) -> Res<()> {
    if minimize {
        return window.minimize().map_err(text);
    }
    app.get().leaving = true;
    window.close().map_err(text)
}

fn close_reminder(app: &AppHandle) {
    app.state::<App>().get().reminder = None;
    if let Some(w) = app.get_webview_window("reminder") {
        let _ = w.destroy();
    }
    let _ = app.emit_to("main", "changed", ());
}

/// A small window in the corner, above CAD. It never takes the keyboard, so a
/// command she is typing in CAD is not interrupted.
fn open_reminder(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window("reminder").is_some() {
        return app.emit_to("reminder", "changed", ()); // left unanswered: show the new start time
    }
    let (width, height) = (380.0, 300.0);
    let mut b = WebviewWindowBuilder::new(app, "reminder", WebviewUrl::App("reminder.html".into()))
        .title("BillableFlow reminder")
        .inner_size(width, height)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false);
    if let Some(m) = app.primary_monitor()? {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let right = (area.position.x as f64 + area.size.width as f64) / scale;
        let bottom = (area.position.y as f64 + area.size.height as f64) / scale;
        b = b.position(right - width - 16.0, bottom - height - 16.0);
    }
    let w = b.build()?;
    // On a second screen, open on the one she is working on.
    let at = app.cursor_position().and_then(|p| app.monitor_from_point(p.x, p.y));
    if let Ok(Some(m)) = at {
        if app.primary_monitor()?.is_none_or(|p| p.position() != m.position()) {
            w.set_position(corner(&m, width, height, false))?;
        }
    }
    Ok(())
}

/// The bottom or top right of a screen, clear of the taskbar.
fn corner(m: &Monitor, width: f64, height: f64, top: bool) -> PhysicalPosition<i32> {
    let (area, scale) = (m.work_area(), m.scale_factor());
    let gap = 16.0 * scale;
    let x = (area.position.x as f64 + area.size.width as f64) - width * scale - gap;
    let y = if top { area.position.y as f64 + gap } else { (area.position.y as f64 + area.size.height as f64) - height * scale - gap };
    PhysicalPosition::new(x as i32, y as i32)
}

/// Opens or closes the small timer. It stays above other programs unless she lets them cover it.
fn show_small_timer(app: &AppHandle, on: bool) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("small") {
        return if on { Ok(()) } else { w.destroy() };
    }
    if !on {
        return Ok(());
    }
    let under = app.state::<App>().get().settings.small_timer_under;
    let (width, height) = (300.0, 132.0);
    let w = WebviewWindowBuilder::new(app, "small", WebviewUrl::App("small.html".into()))
        .title("BillableFlow timer")
        .inner_size(width, height)
        .resizable(false)
        .maximizable(false)
        .minimizable(under)
        .always_on_top(!under)
        .skip_taskbar(!under)
        .visible(false)
        .build()?;
    color_title_bar(&w);
    // Back where she left it, unless that screen is gone.
    let left = app.state::<App>().get().settings.small_timer_at;
    let left = left.filter(|(x, y)| matches!(app.monitor_from_point(*x as f64 + 40.0, *y as f64 + 10.0), Ok(Some(_))));
    let at = match left {
        Some((x, y)) => Some(PhysicalPosition::new(x, y)),
        None => app.primary_monitor()?.map(|m| corner(&m, width + 16.0, height, true)),
    };
    if let Some(at) = at {
        w.set_position(at)?;
    }
    w.show()
}
/// When other windows can cover it, it gets a taskbar button so she can find it again.
#[tauri::command(async)]
fn small_timer_on_top(app: AppHandle, state: State<App>, on: bool) -> Res<()> {
    {
        let mut a = state.get();
        a.settings.small_timer_under = !on;
        a.save_settings()?;
    }
    if let Some(w) = app.get_webview_window("small") {
        w.set_always_on_top(on).and_then(|_| w.set_skip_taskbar(on)).and_then(|_| w.set_minimizable(!on)).map_err(text)?;
    }
    Ok(())
}
#[tauri::command(async)]
fn small_timer(app: AppHandle, state: State<App>, on: bool) -> Res<()> {
    {
        let mut a = state.get();
        a.settings.small_timer = on;
        a.save_settings()?;
    }
    show_small_timer(&app, on).map_err(text)
}

/// Looks at what she is doing, and says whether to open or close the reminder.
fn look(a: &mut Inner) -> (bool, bool) {
    let timing = match a.store() {
        Ok(s) => s.timer(now()).ok().flatten().is_some_and(|t| t.running),
        Err(_) => return (false, false),
    };
    let using = cad::in_use().and_then(|exe| cad_name(&exe, &a.settings.cad_programs));
    let using = using.filter(|_| !a.settings.reminder_off);
    let after = if cfg!(windows) { REMIND_AFTER_MS } else { 2000 };
    let found = a.watch.tick_after(now(), using.as_deref(), timing, after);
    let open = found.is_some();
    if open {
        a.reminder = found;
    }
    (open, a.reminder.is_some() && (timing || a.settings.reminder_off))
}

#[tauri::command(async)]
fn find_update(app: State<App>) -> Option<Update> {
    let dir = app.get().settings.update_dir.clone()?;
    update::find(&dir, VERSION)
}
#[tauri::command(async)]
fn check_update(path: PathBuf) -> Res<Update> {
    update::check(&path, VERSION).map_err(text)
}
/// Backs up, starts the setup program and closes so it can replace this one.
#[tauri::command(async)]
fn install_update(app: AppHandle, state: State<App>, path: PathBuf) -> Res<()> {
    let u = update::check(&path, VERSION).map_err(text)?;
    backup_for_update(&state)?;
    // Run a copy on this PC, so a synced folder cannot change or lock it midway.
    let copy = setup_file(&u.version);
    if copy != path {
        std::fs::copy(&path, &copy).map_err(text)?;
    }
    run_setup(&app, &copy)
}
fn setup_file(version: &str) -> PathBuf {
    std::env::temp_dir().join(format!("BillableFlow-Setup-{version}.exe"))
}
fn backup_for_update(state: &State<App>) -> Res<()> {
    let mut a = state.get();
    if let Ok(s) = a.store() {
        let _ = s.timer_heartbeat(now());
    }
    a.backup("before-update").map(|_| ())
}
fn run_setup(app: &AppHandle, copy: &Path) -> Res<()> {
    update::check(copy, VERSION).map_err(text)?;
    std::process::Command::new(copy).arg("/UPDATE").spawn().map_err(|e| format!("Windows would not start the update. ({e})"))?;
    app.exit(0);
    Ok(())
}
/// Asks the public update page whether there is a newer version. Sends nothing about her or her records.
#[tauri::command(async)]
fn check_online() -> Res<Option<Offer>> {
    let page = download::get(&download::page(), 64 * 1024)?;
    Offer::read(&page, &download::key(), VERSION).map_err(text)
}
/// Downloads the new version, proves it is genuine, backs up, then runs it.
#[tauri::command(async)]
fn install_online(app: AppHandle, state: State<App>) -> Res<()> {
    let Some(offer) = check_online()? else { return Err("This is already the newest version.".into()) };
    let file = download::get(&offer.url, offer.size)?;
    offer.matches(&file).map_err(text)?;
    backup_for_update(&state)?;
    let copy = setup_file(&offer.version);
    std::fs::write(&copy, &file).map_err(text)?;
    run_setup(&app, &copy)
}
#[tauri::command(async)]
fn import_html(app: State<App>, path: PathBuf, apply: bool) -> Res<Plan> {
    let json = std::fs::read(&path).map_err(text)?;
    let mut a = app.get();
    if apply {
        a.backup("before-import")?;
    }
    a.store()?.import_html(&json, apply).map_err(text)
}
/// Shows a Windows file or folder window. Returns nothing when cancelled.
#[tauri::command(async)]
fn pick(app: AppHandle, window: WebviewWindow, kind: String, name: Option<String>) -> Option<PathBuf> {
    let d = app.dialog().file().set_parent(&window);
    match kind.as_str() {
        "folder" => d.blocking_pick_folder(),
        "backup" => d.add_filter("BillableFlow backup", &["bfbackup"]).blocking_pick_file(),
        "update" => d.add_filter("BillableFlow update", &["exe"]).blocking_pick_file(),
        "html" => d.add_filter("File from the HTML version", &["csv", "json"]).blocking_pick_file(),
        _ => d.add_filter("CSV", &["csv"]).set_file_name(name.unwrap_or_default()).blocking_save_file(),
    }
    .and_then(|p| p.into_path().ok())
}

/// Google Drive for desktop shows up as a drive letter holding "My Drive".
fn google_drive() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    ('D'..='Z').map(|c| PathBuf::from(format!("{c}:\\My Drive"))).find(|p| p.is_dir()).map(|p| p.join("BillableFlow Backups"))
}

/// Matches the title bar to the page on Windows 11.
#[cfg(windows)]
fn color_title_bar(w: &WebviewWindow) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut std::ffi::c_void, attr: u32, value: *const u32, size: u32) -> i32;
    }
    if let Ok(h) = w.hwnd() {
        let (navy, white) = (0x003a_2416u32, 0x00ff_ffffu32); // 0x00BBGGRR
        unsafe {
            DwmSetWindowAttribute(h.0 as _, 35, &navy, 4);
            DwmSetWindowAttribute(h.0 as _, 36, &white, 4);
        }
    }
}
#[cfg(not(windows))]
fn color_title_bar(_: &WebviewWindow) {}

fn open(app: &AppHandle) -> Result<Inner, Box<dyn std::error::Error>> {
    let test_dir = std::env::var_os("BILLABLEFLOW_DATA").map(PathBuf::from);
    let dir = match &test_dir {
        Some(d) => d.clone(),
        None => app.path().app_local_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    let docs = test_dir.or_else(|| app.path().document_dir().ok()).unwrap_or_else(|| dir.clone());
    let settings_file = dir.join("settings.json");
    let first_run = !settings_file.exists();
    let mut settings = Settings::load(&settings_file, docs.join("BillableFlow Backups"));
    if first_run {
        settings.second_dir = google_drive();
        settings.update_dir = settings.second_dir.as_ref().map(|d| d.with_file_name("BillableFlow Updates"));
        settings.save(&settings_file)?;
    }
    let records = dir.join("records.db");
    let store = Store::open(Path::new(&records)).map_err(text);
    Ok(Inner { store, records, settings, settings_file, backup_error: None, watch: Watch::default(), reminder: None, moved: false, close_asked: None, leaving: false })
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            load, timer, timer_start, timer_edit, timer_action, save_project, save_work_types,
            open_programs, reminder, reminder_answer, reminder_status, reminder_wake, small_timer, small_timer_on_top, close_shown, close_answer, show_main, save_entry, delete_entry, undelete_entry,
            set_billed, history, report, save_csv, print, backup_state, backups, backup_now, preview, restore,
            set_setting, find_update, check_update, install_update, check_online, install_online, import_html, pick
        ])
        .setup(|app| {
            let inner = open(app.handle())?;
            app.manage(App(Mutex::new(inner)));
            // The window opens only after the records are ready to answer it.
            let config = app.config().app.windows[0].clone();
            let w = WebviewWindowBuilder::from_config(app.handle(), &config)?.build()?;
            color_title_bar(&w);
            if std::env::args().any(|a| a == "--minimized") {
                let _ = w.minimize();
            }
            if app.state::<App>().get().settings.small_timer {
                let _ = show_small_timer(app.handle(), true);
            }
            // Runs apart from the window, so a hidden or minimized window cannot slow it.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut last_try = None;
                loop {
                    let (open, close) = {
                        let app = handle.state::<App>();
                        let mut a = app.get();
                        if let Ok(s) = a.store() {
                            let _ = s.timer_heartbeat(now());
                        }
                        let t = Local::now();
                        let due = last_try.is_none_or(|l| t - l > Duration::hours(1));
                        if due && a.stale() {
                            last_try = Some(t);
                            let _ = a.backup("auto");
                        }
                        if a.moved {
                            let _ = a.save_settings();
                        }
                        look(&mut a)
                    };
                    if open {
                        if open_reminder(&handle).is_err() {
                            handle.state::<App>().get().watch.snooze(0); // try again
                        }
                    } else if close {
                        close_reminder(&handle);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(if cfg!(windows) { 15 } else { 1 }));
                }
            });
            Ok(())
        })
        .on_window_event(|w, event| {
            match (w.label(), event) {
                ("main", _) => {}
                // Closed from the keyboard, without an answer.
                ("reminder", WindowEvent::CloseRequested { .. }) => {
                    let app = w.state::<App>();
                    let mut a = app.get();
                    a.reminder = None;
                    a.watch.snooze(now() + LATER_MS);
                }
                ("small", WindowEvent::CloseRequested { .. }) => {
                    let app = w.state::<App>();
                    let mut a = app.get();
                    a.settings.small_timer = false;
                    let _ = a.save_settings();
                    drop(a);
                    let _ = w.emit_to("main", "changed", ());
                }
                ("small", WindowEvent::Moved(p)) => {
                    let app = w.state::<App>();
                    let mut a = app.get();
                    let at = Some((p.x, p.y));
                    // Windows parks a minimized window far off the screen.
                    let shown = w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && p.x > -30_000;
                    if shown && a.settings.small_timer_at != at {
                        a.settings.small_timer_at = at;
                        a.moved = true;
                    }
                }
                _ => {}
            }
            if w.label() != "main" {
                return;
            }
            if let WindowEvent::Destroyed = event {
                w.app_handle().exit(0); // the reminder must not keep the program running
            }
            // Windows shutting down and updates do not come through here, so they never wait for an answer.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = w.state::<App>();
                let mut a = app.get();
                if a.ask_before_closing() {
                    api.prevent_close();
                    drop(a);
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                    let _ = w.emit_to("main", "closing", ());
                    return;
                }
                if let Ok(s) = a.store() {
                    let _ = s.timer_heartbeat(now());
                }
                if a.moved {
                    let _ = a.save_settings();
                }
                if a.stale() {
                    let _ = a.backup("auto");
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("BillableFlow could not start");
}
