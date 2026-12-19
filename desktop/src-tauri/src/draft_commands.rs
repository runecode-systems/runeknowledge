use runeknowledge::DraftStore;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{Browser, LocalFs, NoteRead};

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum Recovery {
    Unavailable,
    Ready {
        revision: String,
        token: String,
        draft: Option<Draft>,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Draft {
    original: String,
    source: String,
    matches_base: bool,
}

fn store(app: &AppHandle) -> Result<DraftStore, &'static str> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "draft_unavailable")?;
    Ok(DraftStore::new(path.join("draft-recovery")))
}

pub(crate) fn inspect(app: &AppHandle, session: &str, path: &str, note: &mut NoteRead) {
    let Some(revision) = note.draft_revision.take() else {
        return;
    };
    let recovery = store(app).and_then(|store| {
        app.state::<Browser<LocalFs>>()
            .with_draft_snapshot(session, path, &revision, |snapshot| store.inspect(snapshot))
    });
    note.recovery = Some(match recovery {
        Ok(version) => Recovery::Ready {
            revision,
            token: version.token,
            draft: version.draft.map(|draft| Draft {
                original: draft.original,
                source: draft.source,
                matches_base: draft.matches_base,
            }),
        },
        Err(_) => Recovery::Unavailable,
    });
}

#[tauri::command]
pub(crate) async fn update_draft(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
    token: String,
    source: Option<String>,
) -> Result<String, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = store(&app)?;
        app.state::<Browser<LocalFs>>().with_draft_snapshot(
            &session,
            &path,
            &revision,
            |snapshot| match source {
                Some(source) => store.checkpoint(snapshot, &token, &source),
                None => store.discard(snapshot, &token),
            },
        )
    })
    .await
    .map_err(|_| "draft_unavailable")?
}
