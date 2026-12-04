#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod chime;

use chrono::{Local, Utc};
use petling_engine::{Engine, NewTask, Settings, Snapshot};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
#[cfg(not(target_os = "linux"))]
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

type Reply<T> = Result<T, String>;

#[derive(Clone, Deserialize)]
struct Hit {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    ellipse: bool,
}

impl Hit {
    fn contains(&self, x: f64, y: f64) -> bool {
        let x = (x - self.x) / self.width;
        let y = (y - self.y) / self.height;
        if self.ellipse {
            (x - 0.5).powi(2) + (y - 0.5).powi(2) <= 0.25
        } else {
            (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y)
        }
    }
}

#[derive(Default)]
struct Presentation {
    insisting: bool,
    ids: HashSet<i64>,
    hidden_notified: HashSet<i64>,
    hits: Vec<Hit>,
    drag_offset: Option<(f64, f64)>,
}

struct Runtime {
    engine: Mutex<Engine>,
    presentation: Mutex<Presentation>,
    revision: AtomicU64,
    motion: AtomicU64,
    #[cfg(windows)]
    panel_open: Mutex<()>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| error.into_inner())
}

fn now() -> i64 {
    Utc::now().timestamp()
}

fn pet(app: &AppHandle) -> Reply<WebviewWindow> {
    app.get_webview_window("pet")
        .ok_or_else(|| "The pet window is unavailable.".into())
}

fn show_pet(app: &AppHandle) -> Reply<()> {
    let runtime = app.state::<Runtime>();
    let settings = lock(&runtime.engine).settings().map_err(str_error)?;
    let insisting = lock(&runtime.presentation).insisting;
    position(app, &settings, insisting)?;
    pet(app)?.show().map_err(str_error)?;
    apply_input(app);
    Ok(())
}

fn emit_error(app: &AppHandle, message: impl ToString) {
    let message = message.to_string();
    eprintln!("Petling: {message}");
    let _ = app.emit("pet:error", &message);
}

fn destination(
    app: &AppHandle,
    settings: &Settings,
    insisting: bool,
) -> Reply<Option<PhysicalPosition<i32>>> {
    let window = pet(app)?;
    let monitors = window.available_monitors().map_err(str_error)?;
    let preferred = settings.position.map(|[x, y]| PhysicalPosition::new(x, y));
    let current = window.current_monitor().ok().flatten();
    let monitor = preferred
        .and_then(|point| {
            monitors.iter().find(|monitor| {
                let origin = monitor.position();
                let size = monitor.size();
                point.x >= origin.x
                    && point.y >= origin.y
                    && point.x < origin.x + size.width as i32
                    && point.y < origin.y + size.height as i32
            })
        })
        .or(current.as_ref())
        .or(monitors.first());
    let Some(monitor) = monitor else {
        return Ok(None);
    };
    let work = monitor.work_area();
    let left = work.position.x;
    let top = work.position.y;
    let width = work.size.width as i32;
    let height = work.size.height as i32;
    let extent = (288.0 * monitor.scale_factor()).round() as i32;
    let max_x = left + (width - extent).max(0);
    let max_y = top + (height - extent).max(0);
    let point = if insisting && !settings.reduced_motion {
        PhysicalPosition::new(left + (width - extent).max(0) / 2, top + 12)
    } else {
        let point = preferred.unwrap_or_else(|| PhysicalPosition::new(max_x - 16, max_y - 16));
        PhysicalPosition::new(point.x.clamp(left, max_x), point.y.clamp(top, max_y))
    };
    Ok(Some(point))
}

fn position(app: &AppHandle, settings: &Settings, insisting: bool) -> Reply<()> {
    app.state::<Runtime>()
        .motion
        .fetch_add(1, Ordering::Relaxed);
    if let Some(point) = destination(app, settings, insisting)? {
        pet(app)?.set_position(point).map_err(str_error)?;
    }
    Ok(())
}

fn travel(app: &AppHandle, settings: &Settings, insisting: bool, visible: bool) -> Reply<()> {
    if settings.reduced_motion || !visible {
        return position(app, settings, insisting);
    }
    let Some(target) = destination(app, settings, insisting)? else {
        return Ok(());
    };
    let window = pet(app)?;
    let from = window.outer_position().map_err(str_error)?;
    let revision = app
        .state::<Runtime>()
        .motion
        .fetch_add(1, Ordering::Relaxed)
        + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        for frame in 1..=24 {
            std::thread::sleep(Duration::from_millis(16));
            if app.state::<Runtime>().motion.load(Ordering::Relaxed) != revision {
                break;
            }
            let eased = 1.0 - (1.0 - f64::from(frame) / 24.0).powi(3);
            let lerp = |start: i32, end: i32| {
                (f64::from(start) + (f64::from(end) - f64::from(start)) * eased).round() as i32
            };
            let next = PhysicalPosition::new(lerp(from.x, target.x), lerp(from.y, target.y));
            if let Err(error) = window.set_position(next) {
                emit_error(&app, error);
                break;
            }
        }
    });
    Ok(())
}

fn str_error(error: impl ToString) -> String {
    error.to_string()
}

fn idle() -> bool {
    user_idle::UserIdle::get_time().is_ok_and(|value| value.as_seconds() >= 300)
}

fn update(
    app: &AppHandle,
    mutation: impl FnOnce(&mut Engine, i64) -> Reply<()>,
) -> Reply<Snapshot> {
    let runtime = app.state::<Runtime>();
    let mut engine = lock(&runtime.engine);
    let at = now();
    mutation(&mut engine, at)?;
    let snapshot = engine.tick(at, &Local, idle()).map_err(str_error)?;
    runtime.revision.fetch_add(1, Ordering::Relaxed);
    drop(engine);
    publish(app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn preview_chime(window: WebviewWindow) -> Reply<()> {
    play_chime(&window)
}

fn play_chime(window: &WebviewWindow) -> Reply<()> {
    #[cfg(windows)]
    {
        let _ = window;
        chime::play()
    }
    #[cfg(not(windows))]
    {
        window
            .emit_to(window.label(), "pet:chime", ())
            .map_err(str_error)
    }
}

fn publish(app: &AppHandle, snapshot: &Snapshot) {
    let Ok(window) = pet(app) else { return };
    let runtime = app.state::<Runtime>();
    let mut state = lock(&runtime.presentation);
    let visible = window.is_visible().unwrap_or(false);
    let ids: HashSet<_> = snapshot.reminders.iter().map(|item| item.id).collect();
    state.hidden_notified.retain(|id| ids.contains(id));
    for item in &snapshot.reminders {
        if !state.ids.contains(&item.id) {
            let _ = app.emit("reminder:due", item);
            if visible && snapshot.settings.sound {
                if let Err(error) = play_chime(&window) {
                    eprintln!("Petling audio: {error}");
                }
            }
        }
        if !visible && !state.hidden_notified.contains(&item.id) {
            match app
                .notification()
                .builder()
                .title("Petling")
                .body(&item.title)
                .show()
            {
                Ok(()) => {
                    state.hidden_notified.insert(item.id);
                }
                Err(error) => emit_error(app, error),
            }
        }
    }
    state.ids = ids;
    let insisting = snapshot
        .reminders
        .first()
        .is_some_and(|item| item.escalation_level == 2)
        && !snapshot.settings.reduced_motion;
    if insisting != state.insisting {
        state.insisting = insisting;
        if state.drag_offset.is_none() {
            if let Err(error) = travel(app, &snapshot.settings, insisting, visible) {
                emit_error(app, error);
            }
        }
    }
    let mood = match snapshot.reminders.first().map(|item| item.escalation_level) {
        Some(1) => "nudge",
        Some(2) => "insist",
        _ if snapshot.settings.paused => "sleepy",
        _ => "idle",
    };
    let _ = app.emit(
        "pet:state",
        serde_json::json!({"state": mood, "mood": mood}),
    );
    let _ = app.emit("pet:snapshot", snapshot);
}

#[tauri::command]
fn snapshot(runtime: State<'_, Runtime>) -> Reply<Snapshot> {
    lock(&runtime.engine)
        .snapshot(now(), &Local)
        .map_err(str_error)
}

#[tauri::command]
fn create_task(app: AppHandle, payload: NewTask) -> Reply<Snapshot> {
    update(&app, |engine, at| {
        engine
            .create(payload, at, &Local)
            .map(|_| ())
            .map_err(str_error)
    })
}

fn act(app: AppHandle, id: i64, action: &str, minutes: Option<i64>) -> Reply<Snapshot> {
    let result = update(&app, |engine, at| {
        engine
            .act(id, action, minutes, at, &Local)
            .map_err(str_error)
    })?;
    let _ = app.emit(
        "reminder:changed",
        serde_json::json!({"id": id, "status": action}),
    );
    if action == "done" {
        let _ = app.emit(
            "pet:state",
            serde_json::json!({"state":"celebrate","mood":"happy"}),
        );
    }
    Ok(result)
}

#[tauri::command]
fn complete(app: AppHandle, id: i64) -> Reply<Snapshot> {
    act(app, id, "done", None)
}

#[tauri::command]
fn snooze(app: AppHandle, id: i64, minutes: i64) -> Reply<Snapshot> {
    act(app, id, "snoozed", Some(minutes))
}

#[tauri::command]
fn dismiss(app: AppHandle, id: i64) -> Reply<Snapshot> {
    act(app, id, "dismissed", None)
}

#[tauri::command]
fn delete_one_off(app: AppHandle, id: i64) -> Reply<Snapshot> {
    let result = update(&app, |engine, at| {
        engine.delete_one_off(id, at).map_err(str_error)
    })?;
    let _ = app.emit(
        "reminder:changed",
        serde_json::json!({"id": id, "status": "deleted"}),
    );
    Ok(result)
}

#[tauri::command]
fn stop_recurring(app: AppHandle, id: i64) -> Reply<Snapshot> {
    let result = update(&app, |engine, at| {
        engine.stop_recurring(id, at).map_err(str_error)
    })?;
    let _ = app.emit(
        "reminder:changed",
        serde_json::json!({"id": id, "status": "stopped"}),
    );
    Ok(result)
}

#[cfg(target_os = "linux")]
fn set_autostart(app: &AppHandle, enabled: bool) -> Reply<()> {
    let directory = app
        .path()
        .config_dir()
        .map_err(str_error)?
        .join("autostart");
    let entry = directory.join("local.petling.companion.desktop");
    if !enabled {
        return match std::fs::remove_file(entry) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        };
    }
    let executable = std::env::var_os("APPIMAGE").map_or_else(
        || std::env::current_exe().map_err(str_error),
        |path| Ok(std::path::PathBuf::from(path)),
    )?;
    let path = executable
        .to_str()
        .ok_or("The Petling executable path is not valid UTF-8.")?;
    if path.contains(['\n', '\r']) {
        return Err("The Petling executable path contains a line break.".into());
    }
    // The desktop entry parser unescapes string values before parsing the Exec argument.
    let command = path
        .replace('\\', r"\\\\")
        .replace('"', r#"\\""#)
        .replace('`', r"\\`")
        .replace('$', r"\\$")
        .replace('%', "%%");
    let content = format!("[Desktop Entry]\nType=Application\nName=Petling\nExec=\"{command}\"\nTerminal=false\nStartupNotify=false\n");
    std::fs::create_dir_all(&directory).map_err(str_error)?;
    let temporary = directory.join(".local.petling.companion.desktop.tmp");
    std::fs::write(&temporary, content).map_err(str_error)?;
    std::fs::rename(temporary, entry).map_err(str_error)
}

#[cfg(not(target_os = "linux"))]
fn set_autostart(app: &AppHandle, enabled: bool) -> Reply<()> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable()
    } else {
        manager.disable()
    }
    .map_err(str_error)
}

fn apply_settings(app: &AppHandle, values: Map<String, Value>) -> Reply<Snapshot> {
    let snapshot = update(app, |engine, _| {
        let old = engine.settings().map_err(str_error)?;
        let mut current = serde_json::to_value(&old).map_err(str_error)?;
        let object = current.as_object_mut().ok_or("Invalid settings.")?;
        object.extend(values);
        let settings: Settings = serde_json::from_value(current).map_err(str_error)?;
        if settings.autostart != old.autostart {
            set_autostart(app, settings.autostart)
                .map_err(|error| format!("Could not update launch on login: {error}"))?;
            if let Err(error) = engine.save_settings(&settings) {
                let _ = set_autostart(app, old.autostart);
                return Err(error.to_string());
            }
            return Ok(());
        }
        engine.save_settings(&settings).map_err(str_error)
    })?;
    let _ = app.emit("settings:changed", &snapshot.settings);
    Ok(snapshot)
}

#[tauri::command]
fn save_settings(app: AppHandle, mut values: Map<String, Value>) -> Reply<Snapshot> {
    values.remove("position");
    apply_settings(&app, values)
}

#[tauri::command]
fn set_quiet_hours(app: AppHandle, range: [Option<u16>; 2]) -> Reply<Snapshot> {
    apply_settings(
        &app,
        Map::from_iter([
            ("quietStart".into(), serde_json::json!(range[0])),
            ("quietEnd".into(), serde_json::json!(range[1])),
        ]),
    )
}

#[tauri::command]
fn pause_reminders(app: AppHandle, paused: bool) -> Reply<Snapshot> {
    apply_settings(
        &app,
        Map::from_iter([("paused".into(), Value::Bool(paused))]),
    )
}

#[tauri::command]
fn set_pet_position(app: AppHandle, x: i32, y: i32) -> Reply<()> {
    let runtime = app.state::<Runtime>();
    let engine = lock(&runtime.engine);
    let mut settings = engine.settings().map_err(str_error)?;
    settings.position = Some([x, y]);
    engine.save_settings(&settings).map_err(str_error)?;
    let insisting = lock(&runtime.presentation).insisting;
    position(&app, &settings, insisting)
}

#[tauri::command]
fn hit_regions(app: AppHandle, window: WebviewWindow, regions: Vec<Hit>) -> Reply<()> {
    if window.label() != "pet" {
        return Err("Only the pet can set its input regions.".into());
    }
    let hits: Vec<_> = regions
        .into_iter()
        .take(12)
        .filter(|hit| {
            [hit.x, hit.y, hit.width, hit.height]
                .iter()
                .all(|value| value.is_finite())
                && hit.width > 0.0
                && hit.height > 0.0
        })
        .collect();
    lock(&app.state::<Runtime>().presentation).hits = hits;
    apply_input(&app);
    Ok(())
}

#[cfg(target_os = "linux")]
fn shape_input(window: &WebviewWindow, hits: &[Hit]) -> bool {
    use gtk::prelude::WidgetExt;
    let Ok(gtk_window) = window.gtk_window() else {
        return false;
    };
    let Some(surface) = gtk_window.window() else {
        return false;
    };
    let region = gtk::cairo::Region::create();
    for hit in hits {
        for y in (hit.y.floor() as i32).max(0)..((hit.y + hit.height).ceil() as i32).min(288) {
            let start = (hit.x.floor() as i32).max(0);
            let end = ((hit.x + hit.width).ceil() as i32).min(288);
            let inside = |x: i32| hit.contains(x as f64 + 0.5, y as f64 + 0.5);
            if let (Some(first), Some(last)) = (
                (start..end).find(|&x| inside(x)),
                (start..end).rfind(|&x| inside(x)),
            ) {
                let _ = region.union_rectangle(&gtk::cairo::RectangleInt::new(
                    first,
                    y,
                    last - first + 1,
                    1,
                ));
            }
        }
    }
    surface.input_shape_combine_region(&region, 0, 0);
    true
}

fn apply_input(app: &AppHandle) {
    let Ok(window) = pet(app) else { return };
    let runtime = app.state::<Runtime>();
    let (hits, dragging) = {
        let state = lock(&runtime.presentation);
        (state.hits.clone(), state.drag_offset.is_some())
    };
    let _ = app.run_on_main_thread(move || {
        if dragging {
            let _ = window.set_ignore_cursor_events(false);
            return;
        }
        #[cfg(target_os = "linux")]
        if shape_input(&window, &hits) {
            return;
        }
        if let (Ok(cursor), Ok(origin), Ok(scale)) = (
            window.cursor_position(),
            window.inner_position(),
            window.scale_factor(),
        ) {
            let x = (cursor.x - f64::from(origin.x)) / scale;
            let y = (cursor.y - f64::from(origin.y)) / scale;
            let _ = window.set_ignore_cursor_events(!hits.iter().any(|hit| hit.contains(x, y)));
        }
    });
}

#[tauri::command]
fn drag_start(app: AppHandle, delta_x: f64, delta_y: f64) -> Reply<bool> {
    let window = pet(&app)?;
    let runtime = app.state::<Runtime>();
    let mut state = lock(&runtime.presentation);
    if state.insisting {
        return Ok(false);
    }
    let cursor = window.cursor_position().map_err(str_error)?;
    let origin = window.outer_position().map_err(str_error)?;
    let scale = window.scale_factor().map_err(str_error)?;
    runtime.motion.fetch_add(1, Ordering::Relaxed);
    state.drag_offset = Some((
        cursor.x - delta_x * scale - f64::from(origin.x),
        cursor.y - delta_y * scale - f64::from(origin.y),
    ));
    drop(state);
    apply_input(&app);
    Ok(true)
}

#[tauri::command]
fn drag_move(app: AppHandle) -> Reply<()> {
    let window = pet(&app)?;
    let offset = lock(&app.state::<Runtime>().presentation).drag_offset;
    if let Some((x, y)) = offset {
        let cursor = window.cursor_position().map_err(str_error)?;
        window
            .set_position(PhysicalPosition::new(
                (cursor.x - x).round() as i32,
                (cursor.y - y).round() as i32,
            ))
            .map_err(str_error)?;
    }
    Ok(())
}

#[tauri::command]
fn drag_end(app: AppHandle) -> Reply<()> {
    let runtime = app.state::<Runtime>();
    let dragging = lock(&runtime.presentation).drag_offset.take().is_some();
    apply_input(&app);
    if dragging {
        let point = pet(&app)?.outer_position().map_err(str_error)?;
        set_pet_position(app, point.x, point.y)?;
    }
    Ok(())
}

#[cfg_attr(windows, tauri::command(async))]
#[cfg_attr(not(windows), tauri::command)]
fn open_window(app: AppHandle, label: String) -> Reply<()> {
    #[cfg(windows)]
    let runtime = app.state::<Runtime>();
    #[cfg(windows)]
    let _guard = lock(&runtime.panel_open);

    let (title, width, height) = match label.as_str() {
        "quickadd" => ("Quick add · Petling", 360.0, 430.0),
        "settings" => ("Preferences · Petling", 390.0, 620.0),
        _ => return Err("Unknown Petling window.".into()),
    };
    let quick = label == "quickadd";
    let windows_preferences = cfg!(windows) && !quick;
    let window = if let Some(window) = app.get_webview_window(&label) {
        window
    } else {
        WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(width, height)
            .min_inner_size(320.0, 320.0)
            .focused(quick || windows_preferences)
            .visible(false)
            .skip_taskbar(!windows_preferences)
            .resizable(true)
            .always_on_top(quick || windows_preferences)
            .build()
            .map_err(str_error)?
    };
    #[cfg(target_os = "linux")]
    if !quick {
        use gtk::prelude::GtkWindowExt;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.set_focus_on_map(false);
        }
    }
    if quick {
        if let Ok(pet) = pet(&app) {
            if let (Ok(point), Ok(Some(monitor))) = (pet.outer_position(), pet.current_monitor()) {
                let work = monitor.work_area();
                let scale = monitor.scale_factor();
                let width = (width * scale).round() as i32;
                let height = (height * scale).round() as i32;
                let x = (point.x - width - 8).clamp(
                    work.position.x,
                    work.position.x + (work.size.width as i32 - width).max(0),
                );
                let y = point.y.clamp(
                    work.position.y,
                    work.position.y + (work.size.height as i32 - height - 32).max(0),
                );
                let _ = window.set_position(PhysicalPosition::new(x, y));
            }
        }
    }
    if windows_preferences {
        window.center().map_err(str_error)?;
    }
    window.show().map_err(str_error)?;
    if windows_preferences {
        window.unminimize().map_err(str_error)?;
        window.set_focus().map_err(str_error)?;
    }
    if quick {
        std::thread::spawn(move || {
            // Some window managers map the window after the show request returns.
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(25));
                if window.is_visible().unwrap_or(false) {
                    let _ = window.set_focus();
                    let _ = window.emit("quickadd:focus", ());
                    break;
                }
            }
        });
    }
    Ok(())
}

fn queue_open_window(app: &AppHandle, label: &'static str) -> Reply<()> {
    let owned = app.clone();
    let open = move || {
        if let Err(error) = open_window(owned.clone(), label.into()) {
            emit_error(&owned, error);
        }
    };
    // WebView2 can deadlock when a new webview is built inside a UI callback.
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(open);
        Ok(())
    }
    #[cfg(not(windows))]
    app.run_on_main_thread(open).map_err(str_error)
}

#[tauri::command]
fn hide_window(window: WebviewWindow) -> Reply<()> {
    if window.label() == "pet" {
        window.hide()
    } else {
        window.destroy()
    }
    .map_err(str_error)
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Reply<String> {
    if app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|config| config.get("pubkey"))
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Err("This build has no update server configured.".into());
    }
    let updater = app.updater().map_err(str_error)?;
    let Some(update) = updater.check().await.map_err(str_error)? else {
        return Ok("Petling is up to date.".into());
    };
    let version = update.version.clone();
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(str_error)?;
    Ok(format!(
        "Petling {version} installed. Quit and reopen to finish updating."
    ))
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "linux"))]
    let builder = builder.plugin(tauri_plugin_autostart::Builder::new().build());
    let result = builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let app = app.clone();
            let owned = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Err(error) = show_pet(&owned) {
                    emit_error(&owned, error);
                }
            });
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        if let Err(error) = queue_open_window(app, "quickadd") {
                            emit_error(app, error);
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            snapshot,
            preview_chime,
            create_task,
            complete,
            snooze,
            dismiss,
            delete_one_off,
            stop_recurring,
            save_settings,
            set_quiet_hours,
            pause_reminders,
            set_pet_position,
            hit_regions,
            drag_start,
            drag_move,
            drag_end,
            open_window,
            hide_window,
            check_update
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let directory = app.path().app_data_dir()?;
            std::fs::create_dir_all(&directory)?;
            let engine = Engine::open(directory.join("reminders.sqlite3"))?;
            let settings = engine.settings()?;
            app.manage(Runtime {
                engine: Mutex::new(engine),
                presentation: Mutex::default(),
                revision: AtomicU64::new(0),
                motion: AtomicU64::new(0),
                #[cfg(windows)]
                panel_open: Mutex::default(),
            });
            let window =
                WebviewWindowBuilder::new(app, "pet", WebviewUrl::App("index.html".into()))
                    .title("Petling")
                    .inner_size(288.0, 288.0)
                    .transparent(true)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .shadow(false)
                    .focused(false)
                    .focusable(false)
                    .visible(false)
                    .build()?;
            let tray_items = [
                ("show", "Show Petling"),
                ("hide", "Hide Petling"),
                ("add", "Quick add"),
                ("pause", "Pause / resume reminders"),
                ("settings", "Preferences"),
                ("quit", "Quit Petling"),
            ]
            .into_iter()
            .map(|(id, title)| MenuItem::with_id(app, id, title, true, None::<&str>))
            .collect::<Result<Vec<_>, _>>()?;
            let references = tray_items
                .iter()
                .map(|item| item as &dyn tauri::menu::IsMenuItem<_>)
                .collect::<Vec<_>>();
            let menu = Menu::with_items(app, &references)?;
            TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Petling")
                .icon(
                    app.default_window_icon()
                        .ok_or("Missing Petling icon.")?
                        .clone(),
                )
                .on_menu_event(|app, event| {
                    let result = match event.id().as_ref() {
                        "show" => show_pet(app),
                        "hide" => pet(app).and_then(|window| window.hide().map_err(str_error)),
                        "add" => queue_open_window(app, "quickadd"),
                        "settings" => queue_open_window(app, "settings"),
                        "pause" => {
                            let paused =
                                snapshot(app.state()).map(|snapshot| !snapshot.settings.paused);
                            paused
                                .and_then(|paused| pause_reminders(app.clone(), paused).map(|_| ()))
                        }
                        "quit" => {
                            app.exit(0);
                            Ok(())
                        }
                        _ => Ok(()),
                    };
                    if let Err(error) = result {
                        emit_error(app, error);
                    }
                })
                .build(app)?;
            position(app.handle(), &settings, false).map_err(std::io::Error::other)?;
            window.show()?;
            apply_input(app.handle());
            if let Err(error) = app.global_shortcut().register("Alt+Space") {
                emit_error(
                    app.handle(),
                    format!("Alt+Space is unavailable. Use Quick add in the tray. {error}"),
                );
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                let tick_started = Utc::now().timestamp_millis();
                let runtime = handle.state::<Runtime>();
                let result = {
                    let mut engine = lock(&runtime.engine);
                    engine.tick(now(), &Local, idle()).map(|snapshot| {
                        let revision = runtime.revision.fetch_add(1, Ordering::Relaxed) + 1;
                        (snapshot, revision)
                    })
                };
                match result {
                    Ok((snapshot, revision)) => {
                        let app = handle.clone();
                        let _ = handle.run_on_main_thread(move || {
                            if revision == app.state::<Runtime>().revision.load(Ordering::Relaxed) {
                                publish(&app, &snapshot);
                            }
                        });
                    }
                    Err(error) => emit_error(&handle, error),
                }
                let next_second = (tick_started.div_euclid(1_000) + 1) * 1_000;
                let wait_ms = (next_second - Utc::now().timestamp_millis()).clamp(1, 1_000);
                std::thread::sleep(Duration::from_millis(wait_ms as u64));
            });
            #[cfg(not(target_os = "linux"))]
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    apply_input(&handle);
                    std::thread::sleep(Duration::from_millis(32));
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "pet" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("Petling could not start: {error}");
        std::process::exit(1);
    }
}
