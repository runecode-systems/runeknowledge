use runeknowledge::{DraftStore, PublicationEvidence};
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
    Unavailable {
        #[serde(rename = "publicationSafe")]
        publication_safe: bool,
        revision: String,
        operations: Vec<Operation>,
    },
    Paused {
        revision: String,
        operations: Vec<Operation>,
    },
    Ready {
        revision: String,
        token: String,
        draft: Option<Draft>,
        operations: Vec<Operation>,
    },
}

#[derive(Debug, Serialize)]
pub(crate) struct Operation {
    id: usize,
    evidence: &'static str,
}

fn evidence_label(evidence: PublicationEvidence) -> &'static str {
    match evidence {
        PublicationEvidence::Prepared => "prepared",
        PublicationEvidence::Exchanged => "exchanged",
        PublicationEvidence::Superseded => "superseded",
        PublicationEvidence::Ambiguous => "ambiguous",
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Draft {
    original: String,
    source: String,
    matches_base: bool,
}

pub(crate) fn store(app: &AppHandle) -> Result<DraftStore, &'static str> {
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "draft_unavailable")?;
    Ok(DraftStore::new(path.join("draft-recovery")))
}

pub(crate) fn inspect(
    app: &AppHandle,
    session: &str,
    path: &str,
    note: &mut NoteRead,
) -> Result<(), &'static str> {
    let Some(revision) = note.draft_revision.take() else {
        return Ok(());
    };
    let store = store(app);
    // Inspect the draft first, then recheck publication evidence even when the
    // database (or its separate mutation/validation path) is unreadable.
    note.recovery = Some(app.state::<Browser<LocalFs>>().with_verified_snapshot(
        session,
        path,
        &revision,
        |snapshot| {
            let unavailable = |publication_safe, operations| Recovery::Unavailable {
                publication_safe,
                revision: revision.clone(),
                operations,
            };
            let Ok(store) = &store else {
                return Ok(unavailable(false, vec![]));
            };
            let (inspection, version) = match store.inspect_recovery(snapshot) {
                Ok(result) => result,
                Err(runeknowledge::Error::Stale) => return Err("source_changed"),
                Err(_) => return Ok(unavailable(false, vec![])),
            };
            let ambiguous = inspection
                .scoped
                .iter()
                .any(|(_, evidence)| *evidence == PublicationEvidence::Ambiguous);
            let operations = inspection
                .scoped
                .into_iter()
                .map(|(id, evidence)| Operation {
                    id,
                    evidence: evidence_label(evidence),
                })
                .collect();
            if ambiguous {
                return Ok(Recovery::Paused {
                    revision: revision.clone(),
                    operations,
                });
            }
            Ok(match version {
                Some(version) => Recovery::Ready {
                    revision: revision.clone(),
                    token: version.token,
                    draft: version.draft.map(|draft| Draft {
                        original: draft.original,
                        source: draft.source,
                        matches_base: draft.matches_base,
                    }),
                    operations,
                },
                None => unavailable(true, operations),
            })
        },
    )?);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Probe {
    session: String,
    path: String,
    revision: String,
    same_base: bool,
    current: Option<String>,
}

#[tauri::command]
pub(crate) async fn probe_note(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
) -> Result<Probe, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let (same_base, current) = app.state::<Browser<LocalFs>>().with_verified_snapshot(
            &session,
            &path,
            &revision,
            |snapshot| {
                let current = snapshot
                    .reread_for_recovery()
                    .map_err(|_| "source_changed")?;
                let same_base = snapshot.same_base(&current);
                Ok((same_base, (!same_base).then(|| current.source().to_owned())))
            },
        )?;
        Ok(Probe {
            session,
            path,
            revision,
            same_base,
            current,
        })
    })
    .await
    .map_err(|_| "draft_unavailable")?
}

#[derive(Serialize)]
pub(crate) struct Comparison {
    session: String,
    path: String,
    revision: String,
    operation: usize,
    evidence: &'static str,
    current: String,
    retained: String,
}

#[tauri::command]
pub(crate) async fn read_recovery_version(
    app: AppHandle,
    session: String,
    path: String,
    revision: String,
    operation: usize,
) -> Result<Comparison, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = store(&app)?;
        let version = app.state::<Browser<LocalFs>>().with_draft_snapshot(
            &session,
            &path,
            &revision,
            |snapshot| store.compare_retained(snapshot, operation),
        )?;
        Ok(Comparison {
            session,
            path,
            revision,
            operation,
            evidence: evidence_label(version.evidence),
            current: version.current,
            retained: version.retained,
        })
    })
    .await
    .map_err(|_| "draft_unavailable")?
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
