use super::*;

impl<F: NotebookFs> Browser<F> {
    pub(crate) fn with_draft_snapshot<T>(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        action: impl FnOnce(&EditableSource) -> Result<T, runeknowledge::Error>,
    ) -> Result<T, &'static str> {
        // Pin an authorized snapshot without holding the browser state lock
        // across recovery I/O. Store tokens fence overlapping mutations.
        self.with_verified_snapshot(session, path, revision, |snapshot| {
            action(snapshot).map_err(|error| match error {
                runeknowledge::Error::Busy => "draft_busy",
                runeknowledge::Error::Stale => "draft_conflict",
                _ => "draft_unavailable",
            })
        })
    }

    pub(crate) fn with_verified_snapshot<T>(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        action: impl FnOnce(&EditableSource) -> Result<T, &'static str>,
    ) -> Result<T, &'static str> {
        let pin = || -> Result<_, &'static str> {
            let state = self.state().map_err(crate::error_code)?;
            let active = state
                .active
                .as_ref()
                .filter(|active| active.session == session)
                .ok_or("inactive_session")?;
            let snapshot = state
                .snapshots
                .get(path)
                .filter(|snapshot| !snapshot.consumed && snapshot.revision == revision)
                .ok_or("stale_draft_snapshot")?;
            if state
                .reads
                .get(path)
                .is_none_or(|read| read.ticket != snapshot.ticket)
            {
                return Err("stale_draft_snapshot");
            }
            Ok((Arc::clone(active), Arc::clone(&snapshot.source)))
        };
        let (active, snapshot) = pin()?;
        self.check_identity(&active).map_err(crate::error_code)?;
        let result = action(&snapshot);
        self.check_identity(&active).map_err(crate::error_code)?;
        let (_, latest) = pin()?;
        if !Arc::ptr_eq(&snapshot, &latest) {
            return Err("stale_draft_snapshot");
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_fs::LocalFs;
    use crate::notebook::tests::{Scratch, select};
    use runeknowledge::DraftStore;
    use std::fs;

    #[test]
    fn restart_uses_current_read_authorization_and_only_save_writes_markdown() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        let store = DraftStore::new(scratch.0.join("app-data"));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("A.md"), "original").unwrap();
        let first = Browser::new(LocalFs);
        let session = select(&first, &root).session;
        let read = first
            .read_ordered(&session, "A.md".into(), 1, None)
            .unwrap();
        let revision = read.revision.unwrap();
        let token = first
            .with_draft_snapshot(&session, "A.md", &revision, |note| {
                let empty = store.inspect(note)?;
                store.checkpoint(note, &empty.token, "unsaved")
            })
            .unwrap();
        assert_eq!(fs::read(root.join("A.md")).unwrap(), b"original");
        drop(first);

        let reopened = Browser::new(LocalFs);
        select(&reopened, &root);
        let current_session = select(&reopened, &root).session;
        reopened
            .read_ordered(&current_session, "A.md".into(), 1, None)
            .unwrap();
        let current = reopened
            .read_ordered(&current_session, "A.md".into(), 2, None)
            .unwrap();
        assert_eq!(
            reopened.with_draft_snapshot(&session, "A.md", &revision, |note| store
                .inspect(note)
                .map(|_| ())),
            Err("inactive_session")
        );
        assert_eq!(
            reopened.with_draft_snapshot(&current_session, "A.md", &revision, |note| store
                .inspect(note)
                .map(|_| ())),
            Err("stale_draft_snapshot")
        );
        let current_revision = current.revision.unwrap();
        let recovered = reopened
            .with_draft_snapshot(&current_session, "A.md", &current_revision, |note| {
                store.inspect(note)
            })
            .unwrap();
        assert_eq!(recovered.token, token);
        assert!(recovered.draft.unwrap().matches_base);
        assert_eq!(fs::read(root.join("A.md")).unwrap(), b"original");

        assert_eq!(
            reopened.save(&current_session, "A.md", &current_revision, "unsaved"),
            SaveOutcome::Committed
        );
        let reread = reopened
            .read_ordered(&current_session, "A.md".into(), 3, Some(&current_revision))
            .unwrap();
        assert_eq!(reread.content, "unsaved");
        reopened
            .with_draft_snapshot(
                &current_session,
                "A.md",
                &reread.revision.unwrap(),
                |note| store.discard(note, &token),
            )
            .unwrap();
    }

    #[test]
    fn stale_save_requires_fresh_read_and_preserves_another_writers_draft() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        let store = DraftStore::new(scratch.0.join("app-data"));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("A.md"), "original").unwrap();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &root).session;
        let revision = browser
            .read_ordered(&session, "A.md".into(), 1, None)
            .unwrap()
            .revision
            .unwrap();
        let token = browser
            .with_draft_snapshot(&session, "A.md", &revision, |note| {
                store.checkpoint(note, &store.inspect(note)?.token, "unsaved")
            })
            .unwrap();

        fs::write(root.join("A.md"), "changed on disk").unwrap();
        assert_eq!(
            browser.save(&session, "A.md", &revision, "unsaved"),
            SaveOutcome::Stale
        );
        assert_eq!(
            browser.with_draft_snapshot(&session, "A.md", &revision, |note| {
                store.discard(note, &token)
            }),
            Err("stale_draft_snapshot")
        );

        let reread = browser
            .read_ordered(&session, "A.md".into(), 2, Some(&revision))
            .unwrap();
        let fresh = reread.draft_revision.unwrap();
        let pinned = browser
            .with_draft_snapshot(&session, "A.md", &fresh, |note| {
                store.lock_checkpoint(note, &token, "unsaved")
            })
            .unwrap();
        assert_eq!(
            browser.with_draft_snapshot(&session, "A.md", &fresh, |note| {
                store.discard(note, &token)
            }),
            Err("draft_busy")
        );
        drop(pinned);

        let other = Browser::new(LocalFs);
        let other_session = select(&other, &root).session;
        let other_revision = other
            .read_ordered(&other_session, "A.md".into(), 1, None)
            .unwrap()
            .revision
            .unwrap();
        let newer_token = other
            .with_draft_snapshot(&other_session, "A.md", &other_revision, |note| {
                let absent = store.discard(note, &token)?;
                store.checkpoint(note, &absent, "newer draft")
            })
            .unwrap();
        let fresh = browser
            .read_ordered(&session, "A.md".into(), 3, None)
            .unwrap()
            .revision
            .unwrap();
        assert_eq!(
            browser.with_draft_snapshot(&session, "A.md", &fresh, |note| {
                store.discard(note, &token)
            }),
            Err("draft_conflict")
        );
        let saved = browser
            .with_draft_snapshot(&session, "A.md", &fresh, |note| store.inspect(note))
            .unwrap();
        assert_eq!(saved.token, newer_token);
        assert_eq!(saved.draft.unwrap().source, "newer draft");
        assert_eq!(fs::read(root.join("A.md")).unwrap(), b"changed on disk");
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;
    use crate::local_fs::LocalFs;
    use crate::notebook::tests::{Scratch, select};
    use std::fs;

    #[test]
    fn ipc_save_path_requires_publication_namespace_but_not_draft_database() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        fs::create_dir(&root).unwrap();
        let path = "A.md";
        fs::write(root.join(path), "original").unwrap();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &root).session;
        let revision = browser
            .read_ordered(&session, path.into(), 1, None)
            .unwrap()
            .revision
            .unwrap();
        assert_eq!(
            browser.save_guarded(&session, path, &revision, "new", None),
            SaveOutcome::PublicationPaused
        );
        assert_eq!(fs::read(root.join(path)).unwrap(), b"original");

        let directory = scratch.0.join("store");
        let store = DraftStore::new(directory.clone());
        browser
            .with_draft_snapshot(&session, path, &revision, |note| store.inspect(note))
            .unwrap();
        fs::create_dir(directory.join("drafts")).unwrap();
        assert_eq!(
            browser.save_guarded(&session, path, &revision, "new", Some(&store)),
            SaveOutcome::Committed
        );
        assert_eq!(fs::read(root.join(path)).unwrap(), b"new");
    }

    #[test]
    fn probe_keeps_revision_and_detects_same_bytes_on_a_new_inode() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        fs::create_dir(&root).unwrap();
        let path = "A.md";
        fs::write(root.join(path), "original").unwrap();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &root).session;
        let revision = browser
            .read_ordered(&session, path.into(), 1, None)
            .unwrap()
            .revision
            .unwrap();
        let probe = || {
            browser.with_draft_snapshot(&session, path, &revision, |note| {
                let latest = note.reread_for_recovery()?;
                Ok((note.same_base(&latest), latest.source().to_owned()))
            })
        };
        assert_eq!(probe(), Ok((true, "original".into())));
        fs::write(root.join("replacement"), "original").unwrap();
        fs::rename(root.join("replacement"), root.join(path)).unwrap();
        assert_eq!(probe(), Ok((false, "original".into())));
        let store = DraftStore::new(scratch.0.join("store"));
        assert_eq!(
            browser.save_guarded(&session, path, &revision, "new", Some(&store)),
            SaveOutcome::Stale
        );
        assert_eq!(fs::read(root.join(path)).unwrap(), b"original");
    }
    #[test]
    fn newer_ordered_read_fences_late_recovery_result() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        fs::create_dir(&root).unwrap();
        let path = "A.md";
        fs::write(root.join(path), "first").unwrap();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &root).session;
        let revision = browser
            .read_ordered(&session, path.into(), 1, None)
            .unwrap()
            .revision
            .unwrap();
        assert_eq!(
            browser.with_verified_snapshot(&session, path, &revision, |snapshot| {
                browser
                    .read_ordered(&session, path.into(), 2, None)
                    .unwrap();
                Ok(snapshot.source().to_owned())
            }),
            Err("stale_draft_snapshot")
        );
    }
}
