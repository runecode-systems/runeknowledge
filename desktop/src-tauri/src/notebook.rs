mod backlinks;
mod drafts;
pub(crate) mod new_note;
mod search;
mod sketch;

pub(crate) use backlinks::BacklinkReply;
use runeknowledge::{DraftStore, EditableSource};
pub(crate) use search::{SearchReply, SourceReply};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    PickerBusy,
    CannotOpen,
    NotebookChanged,
    InactiveSession,
    UnlistedPath,
    CannotRead,
    InvalidSearch,
    SearchExpired,
    SourceChanged,
    Internal,
}

pub(crate) trait FolderPicker {
    fn pick_folder(&self) -> Option<PathBuf>;
}

pub(crate) trait NotebookFs {
    type Identity;

    fn identify(&self, root: &Path) -> Result<Self::Identity, Error>;
    fn matches(&self, root: &Path, identity: &Self::Identity) -> bool;
    fn list(&self, root: &Path) -> Result<runeknowledge::Listing, Error>;
    fn read(&self, root: &Path, identity: &Self::Identity, path: &OsStr) -> Result<Vec<u8>, Error>;
    fn editable(
        &self,
        _root: &Path,
        _identity: &Self::Identity,
        _path: &str,
    ) -> Option<EditableSource> {
        None
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoteRead {
    pub content: String,
    pub revision: Option<String>,
    pub same_base: bool,
    #[serde(skip)]
    pub(crate) draft_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery: Option<crate::draft_commands::Recovery>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SaveOutcome {
    Committed,
    Unchanged,
    Busy,
    PrecommitFailure,
    PublicationPaused,
    Stale,
    Invalidated,
    Unknown,
    CommittedDurabilityUnconfirmed,
}

struct Snapshot {
    ticket: u64,
    revision: String,
    source: Arc<EditableSource>,
    consumed: bool,
}

#[derive(Debug)]
pub(crate) struct Selection {
    pub session: String,
    pub label: String,
    pub paths: Vec<String>,
    pub diagnostic_count: usize,
}

struct Notebook<I> {
    session: String,
    root: PathBuf,
    identity: I,
    paths: Vec<String>,
    complete: bool,
}

pub(crate) struct NoteRequest<I> {
    notebook: Arc<Notebook<I>>,
    ticket: u64,
    search_order: Option<u64>,
    path: String,
}

// Snapshot descriptors are expensive for deep paths. Evicted revisions fail
// closed and can be reread through the existing conflict flow.
const MAX_EDIT_SNAPSHOTS: usize = 32;

#[derive(Default)]
struct ReadSequence {
    order: u64,
    ticket: u64,
}

struct State<I> {
    generation: u64,
    revision: u64,
    reads: HashMap<String, ReadSequence>,
    search: search::SearchState,
    snapshots: HashMap<String, Snapshot>,
    saving: Option<String>,
    active: Option<Arc<Notebook<I>>>,
    create: new_note::CreateState,
}

pub(crate) struct Browser<F: NotebookFs> {
    fs: F,
    selection_or_save: Mutex<()>,
    search_worker: Mutex<()>,
    state: Mutex<State<F::Identity>>,
}

impl<F: NotebookFs> Browser<F> {
    pub(crate) fn new(fs: F) -> Self {
        Self {
            fs,
            selection_or_save: Mutex::new(()),
            search_worker: Mutex::new(()),
            state: Mutex::new(State {
                generation: 0,
                revision: 0,
                reads: HashMap::new(),
                search: search::SearchState::default(),
                snapshots: HashMap::new(),
                saving: None,
                active: None,
                create: new_note::CreateState::default(),
            }),
        }
    }

    pub(crate) fn choose(&self, picker: &impl FolderPicker) -> Result<Option<Selection>, Error> {
        let _operation = self.operation()?;
        let Some(root) = picker.pick_folder() else {
            return Ok(None);
        };

        // Revoke the old selection before inspecting any part of the new folder.
        let session = {
            let mut state = self.state()?;
            state.active = None;
            state.create = new_note::CreateState::default();
            state.snapshots.clear();
            state.search = search::SearchState::default();
            state.revision = 0;
            state.reads.clear();
            state.generation = state.generation.checked_add(1).ok_or(Error::Internal)?;
            state.generation.to_string()
        };
        let identity = self.fs.identify(&root)?;
        let listing = self.fs.list(&root);
        if !self.fs.matches(&root, &identity) {
            return Err(Error::NotebookChanged);
        }
        let listing = listing?;
        let selection = Selection {
            session: session.clone(),
            label: root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Filesystem root".to_owned()),
            paths: listing.paths.clone(),
            diagnostic_count: listing.diagnostics.len(),
        };
        // The picker guard serializes selections through publication.
        self.state()?.active = Some(Arc::new(Notebook {
            session,
            root,
            identity,
            paths: listing.paths,
            complete: selection.diagnostic_count == 0,
        }));
        Ok(Some(selection))
    }

    #[cfg(test)]
    fn read(&self, session: &str, path: &str) -> Result<String, Error> {
        self.read_note(session, path, None).map(|note| note.content)
    }

    #[cfg(test)]
    fn read_note(
        &self,
        session: &str,
        path: &str,
        recover: Option<&str>,
    ) -> Result<NoteRead, Error> {
        let order = self
            .state()?
            .reads
            .get(path)
            .map_or(1, |read| read.order + 1);
        self.read_ordered(session, path.to_owned(), order, recover)
    }

    pub(crate) fn read_ordered(
        &self,
        session: &str,
        path: String,
        order: u64,
        recover: Option<&str>,
    ) -> Result<NoteRead, Error> {
        // A recovery read must observe a settled save or supersede its revision
        // before a delayed save worker can authorize that revision.
        let _operation = recover.map(|_| self.operation()).transpose()?;
        self.finish_read(self.begin_read(session, path, order)?, recover)
    }

    fn begin_read(
        &self,
        session: &str,
        path: String,
        order: u64,
    ) -> Result<NoteRequest<F::Identity>, Error> {
        Self::begin_read_locked(&mut *self.state()?, session, path, order, None)
    }

    fn finish_read(
        &self,
        request: NoteRequest<F::Identity>,
        recover: Option<&str>,
    ) -> Result<NoteRead, Error> {
        self.finish_read_with(request, recover, |notebook, path| {
            let editable = if notebook.complete {
                self.fs.editable(&notebook.root, &notebook.identity, path)
            } else {
                None
            };
            let content = match &editable {
                Some(source) => source.source().to_owned(),
                None => String::from_utf8(self.fs.read(
                    &notebook.root,
                    &notebook.identity,
                    OsStr::new(path),
                )?)
                .map_err(|_| Error::CannotRead)?,
            };
            Ok((content, editable))
        })
    }

    fn begin_read_locked(
        state: &mut State<F::Identity>,
        session: &str,
        path: String,
        order: u64,
        search_order: Option<u64>,
    ) -> Result<NoteRequest<F::Identity>, Error> {
        let notebook = state
            .active
            .as_ref()
            .filter(|notebook| notebook.session == session)
            .cloned()
            .ok_or(Error::InactiveSession)?;
        if notebook
            .paths
            .binary_search_by(|listed| listed.as_str().cmp(&path))
            .is_err()
        {
            return Err(Error::UnlistedPath);
        }
        if state.saving.as_deref() == Some(&path) {
            return Err(Error::PickerBusy);
        }
        let read = state.reads.entry(path.clone()).or_default();
        if order <= read.order {
            return Err(Error::CannotRead);
        }
        state.revision = state.revision.checked_add(1).ok_or(Error::Internal)?;
        *read = ReadSequence {
            order,
            ticket: state.revision,
        };
        Ok(NoteRequest {
            notebook,
            ticket: state.revision,
            search_order,
            path,
        })
    }

    fn finish_read_with(
        &self,
        request: NoteRequest<F::Identity>,
        recover: Option<&str>,
        capture: impl FnOnce(
            &Notebook<F::Identity>,
            &str,
        ) -> Result<(String, Option<EditableSource>), Error>,
    ) -> Result<NoteRead, Error> {
        let NoteRequest {
            notebook,
            ticket,
            search_order,
            path,
        } = request;
        let path = path.as_str();
        let session = &notebook.session;
        self.check_identity(&notebook)?;
        if !Self::is_active(&*self.state()?, session) {
            return Err(Error::InactiveSession);
        }
        let capture = capture(&notebook, path);
        self.check_identity(&notebook)?;

        let mut state = self.state()?;
        if !Self::is_active(&state, session) {
            return Err(Error::InactiveSession);
        }
        if state
            .reads
            .get(path)
            .is_none_or(|read| read.ticket != ticket)
        {
            // A newer read or save has superseded this worker.
            return Err(Error::CannotRead);
        }
        if search_order.is_some_and(|order| order != state.search.order) {
            return Err(Error::SearchExpired);
        }
        let (content, editable) = capture?;
        Ok(Self::publish_note(
            &mut state, path, ticket, recover, content, editable,
        ))
    }

    fn publish_note(
        state: &mut State<F::Identity>,
        path: &str,
        ticket: u64,
        recover: Option<&str>,
        content: String,
        editable: Option<EditableSource>,
    ) -> NoteRead {
        let mut same_base = false;
        let mut revision = None;
        let draft_revision = editable.map(|source| {
            let previous = state.snapshots.remove(path);
            same_base = previous.is_some_and(|previous| {
                recover == Some(previous.revision.as_str()) && previous.source.same_base(&source)
            });
            let ticket_revision = ticket.to_string();
            if source.is_editable() {
                revision = Some(ticket_revision.clone());
            }
            if state.snapshots.len() + usize::from(state.saving.is_some()) >= MAX_EDIT_SNAPSHOTS
                && let Some(oldest) = state
                    .snapshots
                    .iter()
                    .min_by_key(|(_, prior)| prior.ticket)
                    .map(|(path, _)| path.clone())
            {
                state.snapshots.remove(&oldest);
            }
            state.snapshots.insert(
                path.to_owned(),
                Snapshot {
                    ticket,
                    revision: ticket_revision.clone(),
                    source: Arc::new(source),
                    consumed: false,
                },
            );
            ticket_revision
        });
        if draft_revision.is_none() {
            state.snapshots.remove(path);
        }
        NoteRead {
            content,
            revision,
            same_base,
            draft_revision,
            recovery: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn save(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        source: &str,
    ) -> SaveOutcome {
        self.save_using(session, path, revision, |snapshot| {
            snapshot.save(source).map(Some)
        })
    }

    pub(crate) fn save_guarded(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        source: &str,
        store: Option<&DraftStore>,
    ) -> SaveOutcome {
        self.save_using(session, path, revision, |snapshot| {
            store.map_or(Ok(None), |store| store.save_manual(snapshot, source))
        })
    }

    fn save_using(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        writer: impl FnOnce(
            &EditableSource,
        ) -> Result<Option<runeknowledge::Save>, runeknowledge::Error>,
    ) -> SaveOutcome {
        match self.operation() {
            Ok(_operation) => self
                .save_exclusive(session, path, revision, writer)
                .unwrap_or(SaveOutcome::Unknown),
            Err(Error::PickerBusy) => SaveOutcome::Busy,
            Err(_) => SaveOutcome::Unknown,
        }
    }

    fn save_exclusive(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        writer: impl FnOnce(
            &EditableSource,
        ) -> Result<Option<runeknowledge::Save>, runeknowledge::Error>,
    ) -> Result<SaveOutcome, Error> {
        use runeknowledge::{Error as WriterError, Save};

        let active = self
            .state()?
            .active
            .as_ref()
            .filter(|active| active.session == session)
            .cloned();
        let Some(active) = active else {
            return Ok(SaveOutcome::Invalidated);
        };
        if self.check_identity(&active).is_err() {
            return Ok(SaveOutcome::Invalidated);
        }
        // Reserve this path before releasing state for the filesystem write.
        // Other paths remain readable while the writer checks its binding.
        let mut state = self.state()?;
        if !Self::is_active(&state, session) {
            return Ok(SaveOutcome::Invalidated);
        }
        if !state.snapshots.get(path).is_some_and(|snapshot| {
            !snapshot.consumed && snapshot.revision == revision && snapshot.source.is_editable()
        }) {
            return Ok(SaveOutcome::Stale);
        }
        state.revision = state.revision.checked_add(1).ok_or(Error::Internal)?;
        let ticket = state.revision;
        state.reads.get_mut(path).unwrap().ticket = ticket;
        let mut snapshot = state.snapshots.remove(path).unwrap();
        state.saving = Some(path.to_owned());
        drop(state);
        let outcome = match writer(&snapshot.source) {
            Ok(None) => SaveOutcome::PublicationPaused,
            Ok(Some(Save::Committed)) => SaveOutcome::Committed,
            Ok(Some(Save::Unchanged)) => SaveOutcome::Unchanged,
            Err(WriterError::Busy) => SaveOutcome::Busy,
            Err(WriterError::Io(_)) => SaveOutcome::PrecommitFailure,
            Err(WriterError::Stale | WriterError::Invalid(_)) => SaveOutcome::Stale,
            Err(WriterError::Unknown(_)) => SaveOutcome::Unknown,
            Err(WriterError::CommittedDurabilityUnconfirmed(_)) => {
                SaveOutcome::CommittedDurabilityUnconfirmed
            }
        };
        // An unchanged save verified the original without replacing it, so
        // the displayed revision can authorize the next edit.
        snapshot.consumed = !matches!(
            outcome,
            SaveOutcome::Unchanged
                | SaveOutcome::Busy
                | SaveOutcome::PrecommitFailure
                | SaveOutcome::PublicationPaused
        );
        let mut state = self.state()?;
        state.saving = None;
        if !Self::is_active(&state, session) {
            return Ok(SaveOutcome::Invalidated);
        }
        if outcome == SaveOutcome::Stale && !self.fs.matches(&active.root, &active.identity) {
            state.active = None;
            state.create = new_note::CreateState::default();
            state.snapshots.clear();
            state.search = search::SearchState::default();
            return Ok(SaveOutcome::Invalidated);
        }
        snapshot.ticket = ticket;
        state.snapshots.insert(path.to_owned(), snapshot);
        Ok(outcome)
    }

    fn operation(&self) -> Result<MutexGuard<'_, ()>, Error> {
        self.selection_or_save
            .try_lock()
            .map_err(|error| match error {
                TryLockError::WouldBlock => Error::PickerBusy,
                TryLockError::Poisoned(_) => Error::Internal,
            })
    }

    fn state(&self) -> Result<MutexGuard<'_, State<F::Identity>>, Error> {
        self.state.lock().map_err(|_| Error::Internal)
    }

    fn is_active(state: &State<F::Identity>, session: &str) -> bool {
        state
            .active
            .as_ref()
            .is_some_and(|active| active.session == session)
    }

    fn check_identity(&self, notebook: &Notebook<F::Identity>) -> Result<(), Error> {
        if self.fs.matches(&notebook.root, &notebook.identity) {
            return Ok(());
        }
        let mut state = self.state()?;
        if Self::is_active(&state, &notebook.session) {
            state.active = None;
            state.create = new_note::CreateState::default();
            state.snapshots.clear();
            state.search = search::SearchState::default();
            state.revision = 0;
            state.reads.clear();
        }
        Err(Error::NotebookChanged)
    }
}

#[cfg(test)]
mod tests;
