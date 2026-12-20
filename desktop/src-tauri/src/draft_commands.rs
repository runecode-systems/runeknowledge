use runeknowledge::DraftStore;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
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

#[derive(Deserialize)]
pub(crate) struct CloseCheckpoint {
    session: String,
    path: String,
    revision: String,
    token: String,
    source: String,
}

#[derive(Default)]
struct CloseState {
    latest: u32,
    validating: bool,
    committed: bool,
    // Keep the locks through process exit once window destruction is queued.
    held: Vec<File>,
}

impl CloseState {
    fn begin(&mut self, attempt: u32) -> Result<(), &'static str> {
        if self.committed || attempt <= self.latest {
            return Err("close_expired");
        }
        self.latest = attempt;
        self.validating = true;
        Ok(())
    }

    fn cancel(&mut self, attempt: u32) -> bool {
        if self.committed || attempt < self.latest {
            return false;
        }
        // Also fence a command that has yet to arrive or start validation.
        self.latest = attempt;
        self.validating = false;
        true
    }

    fn commit(
        &mut self,
        attempt: u32,
        deadline: Instant,
        locks: Vec<File>,
        destroy: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if !self.validating || attempt != self.latest || Instant::now() >= deadline {
            return Err("close_expired");
        }
        self.validating = false;
        destroy()?;
        self.committed = true;
        self.held = locks;
        Ok(())
    }
}

static CLOSE: Mutex<CloseState> = Mutex::new(CloseState {
    latest: 0,
    validating: false,
    committed: false,
    held: Vec::new(),
});
pub(crate) static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub(crate) async fn cancel_draft_close(
    window: tauri::WebviewWindow,
    attempt: u32,
) -> Result<bool, &'static str> {
    if window.label() != "main" {
        return Err("draft_unavailable");
    }
    Ok(CLOSE
        .lock()
        .map_err(|_| "draft_unavailable")?
        .cancel(attempt))
}

#[tauri::command]
pub(crate) async fn close_with_drafts(
    window: tauri::WebviewWindow,
    attempt: u32,
    checkpoints: Vec<CloseCheckpoint>,
) -> Result<(), &'static str> {
    let deadline = Instant::now() + Duration::from_secs(8);
    tauri::async_runtime::spawn_blocking(move || {
        {
            let mut close = CLOSE.lock().map_err(|_| "draft_unavailable")?;
            if window.label() != "main"
                || attempt <= close.latest
                || !CLOSE_REQUESTED.swap(false, Ordering::AcqRel)
            {
                return Err("draft_unavailable");
            }
            close.begin(attempt)?;
        }
        // Validation can stall on I/O. Cancellation only shares the short
        // critical section that queues destruction, never the validation work.
        let locks = if checkpoints.is_empty() {
            Vec::new()
        } else {
            let app = window.app_handle();
            let store = store(app)?;
            let browser = app.state::<Browser<LocalFs>>();
            checkpoints
                .into_iter()
                .map(|check| {
                    if Instant::now() >= deadline {
                        return Err("close_expired");
                    }
                    browser.with_draft_snapshot(
                        &check.session,
                        &check.path,
                        &check.revision,
                        |snapshot| store.lock_checkpoint(snapshot, &check.token, &check.source),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        CLOSE
            .lock()
            .map_err(|_| "draft_unavailable")?
            .commit(attempt, deadline, locks, || {
                window.destroy().map_err(|_| "draft_unavailable")
            })
    })
    .await
    .map_err(|_| "draft_unavailable")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_close_cannot_start_late_or_destroy_after_validation() {
        let mut close = CloseState::default();
        assert!(close.cancel(1));
        assert!(close.begin(1).is_err());
        close.begin(2).unwrap();
        assert!(close.cancel(2));
        assert!(close.cancel(2));
        close.begin(3).unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        assert!(
            close
                .commit(2, deadline, vec![], || panic!("late destroy"))
                .is_err()
        );
        assert!(
            close
                .commit(3, Instant::now(), vec![], || panic!("expired destroy"))
                .is_err()
        );
        close.commit(3, deadline, vec![], || Ok(())).unwrap();
        assert!(!close.cancel(3));
        assert!(!close.cancel(4));
    }
}
