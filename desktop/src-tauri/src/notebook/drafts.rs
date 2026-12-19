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
        let state = self.state().map_err(crate::error_code)?;
        if !Self::is_active(&state, session) {
            return Err("inactive_session");
        }
        let snapshot = state
            .snapshots
            .get(path)
            .filter(|snapshot| !snapshot.consumed && snapshot.revision == revision)
            .map(|snapshot| Arc::clone(&snapshot.source))
            .ok_or("stale_draft_snapshot")?;
        drop(state);
        action(&snapshot).map_err(|error| match error {
            runeknowledge::Error::Stale => "draft_conflict",
            _ => "draft_unavailable",
        })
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
}
