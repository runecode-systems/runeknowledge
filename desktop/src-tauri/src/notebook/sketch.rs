use super::*;

impl<F: NotebookFs> Browser<F> {
    pub(crate) fn publish_sketch(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        svg: &str,
    ) -> Result<String, &'static str> {
        self.with_sketch_snapshot(session, path, revision, |note| {
            note.publish_sketch(svg).map_err(sketch_error)
        })
    }

    pub(crate) fn read_sketch(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        asset: &str,
    ) -> Result<String, &'static str> {
        self.with_sketch_snapshot(session, path, revision, |note| {
            if !runeknowledge::is_sketch_asset_name(asset) {
                return Err("invalid_sketch");
            }
            if !has_saved_reference(note.source(), asset) {
                return Err("sketch_not_linked");
            }
            note.read_sketch(asset).map_err(sketch_error)
        })
    }

    fn with_sketch_snapshot<T>(
        &self,
        session: &str,
        path: &str,
        revision: &str,
        action: impl FnOnce(&EditableSource) -> Result<T, &'static str>,
    ) -> Result<T, &'static str> {
        let _operation = self.operation().map_err(crate::error_code)?;
        let active = self
            .state()
            .map_err(crate::error_code)?
            .active
            .clone()
            .filter(|active| active.session == session)
            .ok_or("inactive_session")?;
        self.check_identity(&active).map_err(crate::error_code)?;
        if active
            .paths
            .binary_search_by(|listed| listed.as_str().cmp(path))
            .is_err()
        {
            return Err("unlisted_path");
        }

        // Keep this revision current through the operation. Ordered readers
        // may capture concurrently but cannot replace the authorized snapshot.
        let state = self.state().map_err(crate::error_code)?;
        let snapshot = state
            .snapshots
            .get(path)
            .filter(|snapshot| {
                !snapshot.consumed && snapshot.revision == revision && snapshot.source.is_editable()
            })
            .ok_or("stale_sketch_snapshot")?;
        action(&snapshot.source)
    }
}

fn has_saved_reference(source: &str, asset: &str) -> bool {
    let reference = format!("![Sketch]({asset})");
    source.match_indices(&reference).any(|(start, _)| {
        let escapes = source.as_bytes()[..start]
            .iter()
            .rev()
            .take_while(|&&byte| byte == b'\\')
            .count();
        escapes % 2 == 0
    })
}

fn sketch_error(error: runeknowledge::Error) -> &'static str {
    use runeknowledge::Error::*;
    match error {
        Stale => "source_changed",
        Busy => "sketch_busy",
        Invalid(_) => "invalid_sketch",
        Io(error) if error.kind() == std::io::ErrorKind::AlreadyExists => "sketch_name_exists",
        Io(_) => "sketch_unavailable",
        Unknown(_) | CommittedDurabilityUnconfirmed(_) => "sketch_publication_uncertain",
    }
}

#[cfg(test)]
mod tests;
