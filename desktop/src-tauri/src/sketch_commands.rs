use crate::{local_fs::LocalFs, notebook::Browser};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub(crate) struct PublishedSketch {
    asset: String,
}

#[derive(Serialize)]
pub(crate) struct ReadSketch {
    svg: String,
}

#[tauri::command]
pub(crate) async fn publish_sketch(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
    svg: String,
) -> Result<PublishedSketch, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .publish_sketch(&session, &path, &revision, &svg)
            .map(|asset| PublishedSketch { asset })
    })
    .await
    .map_err(|_| "sketch_publication_uncertain")?
}

#[tauri::command]
pub(crate) async fn read_sketch(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
    asset: String,
) -> Result<ReadSketch, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Browser<LocalFs>>()
            .read_sketch(&session, &path, &revision, &asset)
            .map(|svg| ReadSketch { svg })
    })
    .await
    .map_err(|_| "internal")?
}
