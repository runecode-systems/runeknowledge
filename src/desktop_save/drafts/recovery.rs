use super::*;

/// Exact text from a verified current snapshot and a scoped retained operation.
pub struct RetainedComparison {
    pub current: String,
    pub retained: String,
    pub evidence: PublicationEvidence,
}

impl DraftStore {
    /// Hold the publication namespace through manual Save. The checkpoint
    /// database is independent and need not be readable to establish safety.
    /// An absent namespace must be created and locked to fence new publishers.
    #[doc(hidden)]
    pub fn save_manual(&self, note: &EditableSource, source: &str) -> Result<Option<Save>, Error> {
        self.save_manual_with(note, source, || {})
    }

    pub(super) fn save_manual_with(
        &self,
        note: &EditableSource,
        source: &str,
        mut during_inspection: impl FnMut(),
    ) -> Result<Option<Save>, Error> {
        let directory = match self.directory_for(note) {
            Ok(directory) => directory,
            Err(_) => return Ok(None),
        };
        let _store_lock = match DirectoryLock::acquire(&directory) {
            Ok(lock) => lock,
            Err(Error::Busy) => return Err(Error::Busy),
            Err(_) => return Ok(None),
        };
        let mut blocked = false;
        let result = note.save_validated(
            source,
            |_| Ok(()),
            || {
                let safety = binding_key(&note.binding, false).and_then(|key| {
                    self.require_manual_save_safety(
                        &note.binding,
                        &directory,
                        &key,
                        source != note.source(),
                        &mut during_inspection,
                    )
                });
                blocked = safety.is_err();
                safety
            },
        );
        if blocked { Ok(None) } else { result.map(Some) }
    }
}
