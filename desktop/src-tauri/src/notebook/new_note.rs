use super::*;
use runeknowledge::NewNote;
use std::fs::File;
use std::io;

#[derive(Default)]
pub(super) struct CreateState {
    sequence: u64,
    intent: Option<(String, NewNote)>,
    uncertain: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Prepared {
    token: String,
    destination: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Created {
    session: String,
    pub(crate) path: String,
    paths: Vec<String>,
    #[serde(flatten)]
    pub(crate) note: NoteRead,
}

fn creation_error(error: runeknowledge::Error) -> &'static str {
    use runeknowledge::Error::*;
    match error {
        Invalid(_) => "incomplete_scope",
        Stale => "folder_changed",
        Busy => "folder_busy",
        Io(error) if error.kind() == io::ErrorKind::AlreadyExists => "name_exists",
        Io(_) => "cannot_create",
        Unknown(_) | CommittedDurabilityUnconfirmed(_) => "creation_uncertain",
    }
}

impl<F: NotebookFs<Identity = File>> Browser<F> {
    fn creation_notebook(&self, session: &str) -> Result<Arc<Notebook<File>>, &'static str> {
        let active = self
            .state()
            .map_err(crate::error_code)?
            .active
            .clone()
            .filter(|active| active.session == session)
            .ok_or("inactive_session")?;
        self.check_identity(&active).map_err(crate::error_code)?;
        if !active.complete {
            return Err("incomplete_scope");
        }
        if self.state().map_err(crate::error_code)?.create.uncertain {
            return Err("creation_uncertain");
        }
        Ok(active)
    }

    pub(crate) fn prepare_new_note(
        &self,
        session: &str,
        folder: &str,
    ) -> Result<Prepared, &'static str> {
        let _operation = self.operation().map_err(crate::error_code)?;
        let active = self.creation_notebook(session)?;
        let prefix = format!("{folder}/");
        if !folder.is_empty() && !active.paths.iter().any(|path| path.starts_with(&prefix)) {
            return Err("unlisted_path");
        }
        let destination = active.root.join(folder);
        let destination = destination
            .to_str()
            .filter(|path| !path.chars().any(char::is_control))
            .ok_or("cannot_create")?
            .to_owned();
        let binding =
            NewNote::prepare(&active.root, &active.identity, folder).map_err(creation_error)?;
        let mut state = self.state().map_err(crate::error_code)?;
        if !Self::is_active(&state, session) {
            return Err("inactive_session");
        }
        let create = &mut state.create;
        create.sequence = create.sequence.checked_add(1).ok_or("internal")?;
        let token = create.sequence.to_string();
        create.intent = Some((token.clone(), binding));
        Ok(Prepared { token, destination })
    }

    pub(crate) fn cancel_new_note(&self, session: &str, token: &str) -> Result<(), &'static str> {
        let mut state = self.state().map_err(crate::error_code)?;
        if Self::is_active(&state, session)
            && state
                .create
                .intent
                .as_ref()
                .is_some_and(|(current, _)| current == token)
        {
            state.create.intent = None;
        }
        Ok(())
    }

    pub(crate) fn create_new_note(
        &self,
        session: &str,
        token: &str,
        name: &str,
        order: u64,
    ) -> Result<Created, &'static str> {
        let _operation = self.operation().map_err(crate::error_code)?;
        let active = self.creation_notebook(session)?;
        let mut state = self.state().map_err(crate::error_code)?;
        if !Self::is_active(&state, session) {
            return Err("inactive_session");
        }
        if state
            .create
            .intent
            .as_ref()
            .is_none_or(|(current, _)| current != token)
        {
            return Err("expired_intent");
        }
        NewNote::filename(name).map_err(|_| "invalid_name")?;
        if order == 0 || state.revision == u64::MAX {
            return Err("cannot_create");
        }
        let (_, binding) = state.create.intent.take().ok_or("expired_intent")?;
        let identity = active.identity.try_clone().map_err(|_| "cannot_create")?;
        drop(state);
        let (path, source) = binding.create(name, &active.paths).map_err(|error| {
            let code = creation_error(error);
            if code == "creation_uncertain"
                && let Ok(mut state) = self.state()
            {
                state.create.uncertain = true;
            }
            code
        })?;
        self.check_identity(&active)
            .map_err(|_| "creation_uncertain")?;
        let mut state = self.state().map_err(|_| "creation_uncertain")?;
        if !Self::is_active(&state, session) {
            return Err("creation_uncertain");
        }
        let mut paths = active.paths.clone();
        if let Err(index) = paths.binary_search(&path) {
            paths.insert(index, path.clone());
        }
        state.active = Some(Arc::new(Notebook {
            session: session.to_owned(),
            root: active.root.clone(),
            identity,
            paths: paths.clone(),
            complete: true,
        }));
        state.search.results = None;
        let request = Self::begin_read_locked(&mut state, session, path.clone(), order, None)
            .map_err(|_| "creation_uncertain")?;
        let note = Self::publish_note(
            &mut state,
            &path,
            request.ticket,
            None,
            String::new(),
            Some(source),
        );
        Ok(Created {
            session: session.to_owned(),
            path,
            paths,
            note,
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
    fn nested_new_note_recovers_a_draft_without_writing_markdown() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        let store = DraftStore::new(scratch.0.join("app-data"));
        fs::create_dir_all(root.join("Field")).unwrap();
        fs::write(root.join("Field/Index.md"), "# Field notes\n").unwrap();

        let browser = Browser::new(LocalFs);
        let session = select(&browser, &root).session;
        let intent = browser.prepare_new_note(&session, "Field").unwrap();
        let created = browser
            .create_new_note(&session, &intent.token, "Trip", 1)
            .unwrap();
        assert_eq!(created.path, "Field/Trip.md");
        assert_eq!(created.note.content, "");
        assert_eq!(created.note.revision, created.note.draft_revision);
        let markdown = root.join(&created.path);
        assert!(fs::read(&markdown).unwrap().is_empty());

        let source = "# Trip\nUnfinished field notes.\n";
        let token = browser
            .with_draft_snapshot(
                &session,
                &created.path,
                created.note.draft_revision.as_deref().unwrap(),
                |note| {
                    let current = store.inspect(note)?;
                    assert!(current.draft.is_none());
                    store.checkpoint(note, &current.token, source)
                },
            )
            .unwrap();
        assert!(fs::read(&markdown).unwrap().is_empty());
        drop(browser);

        let reopened = Browser::new(LocalFs);
        let session = select(&reopened, &root).session;
        let read = reopened
            .read_ordered(&session, created.path.clone(), 1, None)
            .unwrap();
        assert_eq!(read.content, "");
        let current = reopened
            .with_draft_snapshot(
                &session,
                &created.path,
                read.draft_revision.as_deref().unwrap(),
                |note| store.inspect(note),
            )
            .unwrap();
        assert_eq!(current.token, token);
        let recovered = current.draft.unwrap();
        assert!(recovered.matches_base);
        assert_eq!(recovered.original, "");
        assert_eq!(recovered.source, source);
        assert!(fs::read(&markdown).unwrap().is_empty());
    }

    #[test]
    fn intents_are_session_bound_one_use_and_refresh_the_active_scope() {
        let scratch = Scratch::new();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &scratch.0).session;
        let old = browser.prepare_new_note(&session, "").unwrap();
        let intent = browser.prepare_new_note(&session, "").unwrap();
        browser.cancel_new_note(&session, &old.token).unwrap();
        assert_eq!(
            browser
                .create_new_note(&session, &old.token, "Old", 1)
                .unwrap_err(),
            "expired_intent"
        );
        assert_eq!(
            browser
                .create_new_note("wrong", &intent.token, "Wrong", 1)
                .unwrap_err(),
            "inactive_session"
        );
        assert_eq!(
            browser
                .create_new_note(&session, &intent.token, "..", 1)
                .unwrap_err(),
            "invalid_name"
        );
        let created = browser
            .create_new_note(&session, &intent.token, "Trip notes", 1)
            .unwrap();
        assert_eq!(created.paths, ["Trip notes.md"]);
        assert_eq!(created.note.content, "");
        assert_eq!(
            browser
                .create_new_note(&session, &intent.token, "Extra", 2)
                .unwrap_err(),
            "expired_intent"
        );
        assert_eq!(
            browser.save(
                &session,
                &created.path,
                created.note.revision.as_deref().unwrap(),
                "fictional"
            ),
            SaveOutcome::Committed
        );
        browser.search(&session, 1, "Trip").unwrap();
        browser.show_source(&session, 1, 0, 2).unwrap();
        let intent = browser.prepare_new_note(&session, "").unwrap();
        browser.cancel_new_note(&session, &intent.token).unwrap();
        assert_eq!(
            browser
                .create_new_note(&session, &intent.token, "Cancelled", 2)
                .unwrap_err(),
            "expired_intent"
        );
        let intent = browser.prepare_new_note(&session, "").unwrap();
        assert_ne!(select(&browser, &scratch.0).session, session);
        assert_eq!(
            browser
                .create_new_note(&session, &intent.token, "Stale", 2)
                .unwrap_err(),
            "inactive_session"
        );
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    }

    #[test]
    fn nested_creation_preserves_another_notes_revision_and_rejects_partial_scope() {
        let scratch = Scratch::new();
        let folder = scratch.0.join("Field");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("Draft.md"), "original").unwrap();
        let browser = Browser::new(LocalFs);
        let session = select(&browser, &scratch.0).session;
        let prior = browser.read_note(&session, "Field/Draft.md", None).unwrap();
        let intent = browser.prepare_new_note(&session, "Field").unwrap();
        let created = browser
            .create_new_note(&session, &intent.token, "Trip", 2)
            .unwrap();
        assert_eq!(created.paths, ["Field/Draft.md", "Field/Trip.md"]);
        assert_eq!(
            browser.save(
                &session,
                "Field/Draft.md",
                prior.revision.as_deref().unwrap(),
                "draft"
            ),
            SaveOutcome::Committed,
        );
        std::os::unix::fs::symlink(&folder, scratch.0.join("Alias")).unwrap();
        let session = select(&browser, &scratch.0).session;
        assert_eq!(
            browser.prepare_new_note(&session, "Field").unwrap_err(),
            "incomplete_scope"
        );
    }
}
