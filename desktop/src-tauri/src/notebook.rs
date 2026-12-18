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
    fn read(&self, root: &Path, path: &OsStr) -> Result<Vec<u8>, Error>;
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
}

struct State<I> {
    generation: u64,
    active: Option<Arc<Notebook<I>>>,
}

pub(crate) struct Browser<F: NotebookFs> {
    fs: F,
    picker: Mutex<()>,
    state: Mutex<State<F::Identity>>,
}

impl<F: NotebookFs> Browser<F> {
    pub(crate) fn new(fs: F) -> Self {
        Self {
            fs,
            picker: Mutex::new(()),
            state: Mutex::new(State {
                generation: 0,
                active: None,
            }),
        }
    }

    pub(crate) fn choose(&self, picker: &impl FolderPicker) -> Result<Option<Selection>, Error> {
        let _picker_guard = self.picker.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => Error::PickerBusy,
            TryLockError::Poisoned(_) => Error::Internal,
        })?;
        let Some(root) = picker.pick_folder() else {
            return Ok(None);
        };

        // Revoke the old selection before inspecting any part of the new folder.
        let session = {
            let mut state = self.state()?;
            state.active = None;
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
        }));
        Ok(Some(selection))
    }

    pub(crate) fn read(&self, session: &str, path: &str) -> Result<String, Error> {
        let notebook = self.active(session)?;
        if notebook
            .paths
            .binary_search_by(|listed| listed.as_str().cmp(path))
            .is_err()
        {
            return Err(Error::UnlistedPath);
        }

        self.check_identity(&notebook)?;
        self.active(session)?;
        let bytes = self.fs.read(&notebook.root, OsStr::new(path));
        self.check_identity(&notebook)?;
        let content =
            bytes.and_then(|bytes| String::from_utf8(bytes).map_err(|_| Error::CannotRead));
        // An older worker may finish after a new folder has superseded it.
        self.active(session)?;
        content
    }

    fn state(&self) -> Result<MutexGuard<'_, State<F::Identity>>, Error> {
        self.state.lock().map_err(|_| Error::Internal)
    }

    fn active(&self, session: &str) -> Result<Arc<Notebook<F::Identity>>, Error> {
        self.state()?
            .active
            .as_ref()
            .filter(|notebook| notebook.session == session)
            .cloned()
            .ok_or(Error::InactiveSession)
    }

    fn check_identity(&self, notebook: &Notebook<F::Identity>) -> Result<(), Error> {
        if self.fs.matches(&notebook.root, &notebook.identity) {
            return Ok(());
        }
        let mut state = self.state()?;
        if state
            .active
            .as_ref()
            .is_some_and(|active| active.session == notebook.session)
        {
            state.active = None;
        }
        Err(Error::NotebookChanged)
    }
}

#[cfg(test)]
mod tests;
