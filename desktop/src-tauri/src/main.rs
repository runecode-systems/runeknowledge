use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, webview::NewWindowResponse};

mod draft_commands;
#[cfg(target_os = "linux")]
mod linux_sketch_pen;
mod local_fs;
#[cfg(target_os = "macos")]
mod macos_history_menu;
#[cfg(target_os = "macos")]
mod macos_quit;
mod notebook;
mod sketch_commands;

use local_fs::LocalFs;
use notebook::{
    BacklinkReply, Browser, Error, FolderPicker, NoteRead, SaveOutcome, SearchReply, Selection,
    SourceReply,
};

struct NativePicker;

impl FolderPicker for NativePicker {
    fn pick_folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Choose Notebook")
            .pick_folder()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NotebookResponse {
    session: String,
    label: String,
    paths: Vec<String>,
    diagnostic_count: usize,
}

impl From<Selection> for NotebookResponse {
    fn from(selection: Selection) -> Self {
        Self {
            session: selection.session,
            label: selection.label,
            paths: selection.paths,
            diagnostic_count: selection.diagnostic_count,
        }
    }
}

#[derive(Serialize)]
struct NoteResponse {
    session: String,
    path: String,
    #[serde(flatten)]
    note: NoteRead,
}

fn error_code(error: Error) -> &'static str {
    match error {
        Error::PickerBusy => "picker_busy",
        Error::CannotOpen => "cannot_open",
        Error::NotebookChanged => "notebook_changed",
        Error::InactiveSession => "inactive_session",
        Error::UnlistedPath => "unlisted_path",
        Error::CannotRead => "cannot_read",
        Error::InvalidSearch => "invalid_search",
        Error::SearchExpired => "search_expired",
        Error::SourceChanged => "source_changed",
        Error::Internal => "internal",
    }
}

#[tauri::command]
async fn choose_notebook(app: AppHandle) -> Result<Option<NotebookResponse>, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .choose(&NativePicker)
            .map(|selection| selection.map(NotebookResponse::from))
            .map_err(error_code)
    })
    .await
    .map_err(|_| error_code(Error::Internal))?
}

#[tauri::command]
async fn read_note(
    app: AppHandle,
    session: String,
    path: String,
    order: u64,
    recover: Option<String>,
) -> Result<NoteResponse, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut note = app
            .state::<Browser<LocalFs>>()
            .read_ordered(&session, path.clone(), order, recover.as_deref())
            .map_err(error_code)?;
        draft_commands::inspect(&app, &session, &path, &mut note)?;
        Ok(NoteResponse {
            session,
            path,
            note,
        })
    })
    .await
    .map_err(|_| error_code(Error::Internal))?
}

#[tauri::command]
async fn search_notebook(
    app: AppHandle,
    session: String,
    order: u64,
    phrase: String,
) -> Result<SearchReply, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .search(&session, order, &phrase)
            .map_err(error_code)
    })
    .await
    .map_err(|_| error_code(Error::Internal))?
}

#[tauri::command]
async fn show_source(
    app: AppHandle,
    session: String,
    generation: u64,
    ordinal: usize,
    order: u64,
) -> Result<SourceReply, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut reply = app
            .state::<Browser<LocalFs>>()
            .show_source(&session, generation, ordinal, order)
            .map_err(error_code)?;
        draft_commands::inspect(&app, &session, &reply.path, &mut reply.note)?;
        Ok(reply)
    })
    .await
    .map_err(|_| error_code(Error::Internal))?
}

#[tauri::command]
async fn note_backlinks(
    app: AppHandle,
    session: String,
    path: String,
) -> Result<BacklinkReply, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .backlinks(&session, &path)
            .map_err(error_code)
    })
    .await
    .map_err(|_| error_code(Error::Internal))?
}

#[derive(Serialize)]
struct SaveResponse {
    session: String,
    path: String,
    revision: String,
    outcome: SaveOutcome,
}

#[tauri::command]
async fn save_note(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
    source: String,
) -> Result<SaveResponse, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = draft_commands::store(&app).ok();
        let outcome = app.state::<Browser<LocalFs>>().save_guarded(
            &session,
            &path,
            &revision,
            &source,
            store.as_ref(),
        );
        SaveResponse {
            session,
            path,
            revision,
            outcome,
        }
    })
    .await
    .map_err(|_| error_code(Error::Internal))
}

#[tauri::command]
async fn prepare_new_note(
    app: AppHandle,
    session: String,
    folder: String,
) -> Result<notebook::new_note::Prepared, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .prepare_new_note(&session, &folder)
    })
    .await
    .map_err(|_| "internal")?
}

#[tauri::command]
fn cancel_new_note(app: AppHandle, session: String, token: String) -> Result<(), &'static str> {
    app.state::<Browser<LocalFs>>()
        .cancel_new_note(&session, &token)
}

#[tauri::command]
async fn create_new_note(
    app: AppHandle,
    session: String,
    token: String,
    name: String,
    order: u64,
) -> Result<notebook::new_note::Created, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut reply = app
            .state::<Browser<LocalFs>>()
            .create_new_note(&session, &token, &name, order)?;
        draft_commands::inspect(&app, &session, &reply.path, &mut reply.note)
            .map_err(|_| "creation_uncertain")?;
        Ok(reply)
    })
    .await
    .map_err(|_| "creation_uncertain")?
}

fn main() {
    tauri::Builder::default()
        .manage(Browser::new(LocalFs))
        .invoke_handler(tauri::generate_handler![
            choose_notebook,
            read_note,
            search_notebook,
            show_source,
            save_note,
            note_backlinks,
            prepare_new_note,
            cancel_new_note,
            create_new_note,
            draft_commands::update_draft,
            draft_commands::probe_note,
            draft_commands::read_recovery_version,
            draft_commands::close_with_drafts,
            draft_commands::cancel_draft_close,
            sketch_commands::publish_sketch,
            sketch_commands::read_sketch,
            #[cfg(target_os = "linux")]
            linux_sketch_pen::set_sketch_pen,
            #[cfg(target_os = "macos")]
            macos_history_menu::set_markdown_history_menu
        ])
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                draft_commands::CLOSE_REQUESTED.store(true, std::sync::atomic::Ordering::Release);
            }
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Err(error) = macos_history_menu::install(app.handle()) {
                eprintln!("Could not install Markdown Edit menu history: {error}");
            }
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("RuneKnowledge")
                .inner_size(1040.0, 680.0)
                .min_inner_size(550.0, 370.0)
                .devtools(false)
                .on_navigation(|url| {
                    matches!(
                        url.as_str(),
                        "tauri://localhost/" | "tauri://localhost/index.html"
                    )
                })
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()?;
            #[cfg(target_os = "macos")]
            macos_quit::install(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run RuneKnowledge desktop");
}
