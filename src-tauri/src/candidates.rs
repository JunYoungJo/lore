use lore_core::candidate::{Batch, Candidate, Scope};
use lore_core::queue::Queue;
use lore_core::settings;
use lore_core::worker;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;

pub const WINDOW: &str = "candidates";
/// Written batches are kept for 30 days; this only bounds a list that a burst of batches made long.
const RESULTS_SHOWN: usize = 500;

/// What the candidates window shows: what waits for the user, and what became of what they approved.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub waiting: Vec<Candidate>,
    /// Approved batches that are being written or wait their turn.
    pub applying: Vec<Batch>,
    pub failed: Vec<Batch>,
    /// The batches written most recently, newest first.
    pub applied: Vec<Batch>,
    pub auto_approve: bool,
    pub auto_approve_days: u64,
    /// When automatic approval was turned on. Its days count from the later of this and the
    /// time a candidate entered the list.
    pub auto_approve_since: i64,
    pub now: i64,
}

fn error(value: impl std::fmt::Display) -> String {
    value.to_string()
}

fn changed(app: &AppHandle) {
    crate::tray::refresh_tooltip(app);
    let _ = app.emit("state-changed", ());
}

fn queue(state: &AppState) -> Result<Queue, String> {
    Queue::open(&state.paths.database()).map_err(error)
}

/// Tells an open candidates window to take the batch it was opened for.
const FOCUS_EVENT: &str = "candidates-focus";

// Must be async: building a webview from a synchronous command deadlocks on Windows (see `open_review`).
/// Open the window; with `batch`, on the Written tab with that batch shown. A window that is
/// built takes the batch when it loads; one already open is told to take it.
#[tauri::command]
pub async fn open_candidates(app: AppHandle, batch: Option<i64>) -> Result<(), String> {
    if let Some(id) = batch {
        app.state::<AppState>().focus_batch(id);
    }
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if batch.is_some() {
            let _ = window.emit(FOCUS_EVENT, ());
        }
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Candidates")
        .inner_size(1120.0, 760.0)
        .min_inner_size(820.0, 520.0)
        .center()
        .build()
        .map_err(error)?;
    crate::webview::harden(&window);
    Ok(())
}

#[tauri::command]
pub async fn get_candidates(app: AppHandle) -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let queue = queue(&state)?;
        queue.prune_written(worker::now()).map_err(error)?;
        let settings = state.settings();
        Ok(Snapshot {
            waiting: queue.waiting_candidates().map_err(error)?,
            applying: queue.open_batches().map_err(error)?,
            failed: queue.failed_batches().map_err(error)?,
            applied: queue.applied_batches(RESULTS_SHOWN).map_err(error)?,
            auto_approve: settings.auto_approve,
            auto_approve_days: settings.auto_approve_days,
            auto_approve_since: settings.auto_approve_since,
            now: worker::now(),
        })
    })
    .await
    .map_err(error)?
}

/// Change the sentence or the scope of a candidate that still waits.
#[tauri::command]
pub async fn edit_candidate(app: AppHandle, id: i64, text: Option<String>, scope: Option<Scope>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let edited = queue(&app.state::<AppState>())?.edit_candidate(id, text.as_deref(), scope).map_err(error)?;
        if edited {
            changed(&app);
        }
        Ok(edited)
    })
    .await
    .map_err(error)?
}

/// Approve candidates. The worker writes them into the notes, one project at a time.
#[tauri::command]
pub async fn approve_candidates(app: AppHandle, ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let batches = queue(&state)?.approve_candidates(&ids, false, worker::now()).map_err(error)?;
        state.wake();
        changed(&app);
        Ok(batches.len())
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub async fn discard_candidates(app: AppHandle, ids: Vec<i64>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let discarded = queue(&app.state::<AppState>())?.discard_candidates(&ids, worker::now()).map_err(error)?;
        changed(&app);
        Ok(discarded)
    })
    .await
    .map_err(error)?
}

/// Try a batch again that could not be written.
#[tauri::command]
pub async fn retry_apply(app: AppHandle, id: i64) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let retried = queue(&state)?.retry_batch(id, worker::now()).map_err(error)?;
        state.wake();
        changed(&app);
        Ok(retried)
    })
    .await
    .map_err(error)?
}

/// Give up a batch that could not be written: its candidates wait for the user again.
#[tauri::command]
pub async fn release_apply(app: AppHandle, id: i64) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let released = queue(&app.state::<AppState>())?.release_batch(id, worker::now()).map_err(error)?;
        changed(&app);
        Ok(released)
    })
    .await
    .map_err(error)?
}

/// The batch the window was last opened for, once.
#[tauri::command]
pub fn take_candidates_focus(state: State<'_, AppState>) -> Option<i64> {
    state.take_focus()
}

/// Forget the written batches now. Batches being written or that failed stay.
#[tauri::command]
pub async fn clear_written(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cleared = queue(&app.state::<AppState>())?.clear_written().map_err(error)?;
        changed(&app);
        Ok(cleared)
    })
    .await
    .map_err(error)?
}

#[tauri::command]
pub async fn set_auto_approve(app: AppHandle, enabled: bool, days: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut edited = state.settings();
        edited.set_auto_approve(enabled, days, worker::now());
        edited.validate().map_err(error)?;
        settings::save(&state.paths.settings(), &edited).map_err(error)?;
        state.replace_settings(edited);
        changed(&app);
        Ok(())
    })
    .await
    .map_err(error)?
}
