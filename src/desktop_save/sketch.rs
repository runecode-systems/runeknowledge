//! Validated sketch assets beside an existing, unchanged note.

mod platform;
pub(super) use platform::opened_path;
mod svg;

use super::*;

impl EditableSource {
    /// Publish a canonical Ink SVG beside this verified note, using a generated filename.
    pub fn publish_sketch(&self, svg: &str) -> Result<String, Error> {
        validate_svg(svg)?;
        let asset = platform::generated_asset()?;
        self.publish_sketch_as(svg, &asset, File::sync_all)?;
        Ok(asset)
    }

    /// Read a generated-name Ink SVG beside this verified note.
    pub fn read_sketch(&self, asset: &str) -> Result<String, Error> {
        let name = asset_name(asset)?;
        self.check_sketch_base()?;
        let (file, generation, bytes) = self.snapshot_sketch(&name)?;
        let svg = String::from_utf8(bytes).map_err(|_| Error::Invalid("invalid sketch SVG"))?;
        validate_svg(&svg)?;
        self.check_sketch_base()?;
        self.check_sketch_entry(&name, &file, &generation)?;
        Ok(svg)
    }

    fn publish_sketch_as(
        &self,
        svg: &str,
        asset: &str,
        sync_directory: impl FnOnce(&File) -> io::Result<()>,
    ) -> Result<(), Error> {
        let name = asset_name(asset)?;
        let binding = &self.binding;
        let root = open_child(&binding.root.directory, c".", Access::Read)?;
        let _lock = DirectoryLock::acquire(&root)?;
        self.check_sketch_base()?;
        let parent = binding.parent();
        let target = Child::At(parent, name.clone(), binding);
        let mut staged = Staged::create(&binding.root.root, &target)?;
        staged.file.write_all(svg.as_bytes())?;
        let staged_generation = staged.file.metadata()?;
        staged.file.sync_all()?;
        self.check_sketch_base()?;
        let Child::At(_, stage_name, _) = &staged.path else {
            unreachable!("sketch staging uses the pinned parent");
        };
        let (_, current, bytes) = self.snapshot_sketch(stage_name)?;
        if !same_generation(&staged_generation, &current) || bytes != svg.as_bytes() {
            return Err(Error::Stale);
        }
        platform::publish_exclusive(parent, stage_name, &name).map_err(rename_error)?;
        staged.renamed = true;
        sync_directory(parent).map_err(Error::CommittedDurabilityUnconfirmed)?;

        // External changes may race publication. Keep the published entry on
        // any post-publication failure so it remains available for recovery.
        let verify = || {
            let (file, generation, bytes) = self.snapshot_sketch(&name)?;
            if !same_identity(&staged.file.metadata()?, &generation) || bytes != svg.as_bytes() {
                return Err(Error::Stale);
            }
            self.check_sketch_base()?;
            self.check_sketch_entry(&name, &file, &generation)
        };
        verify().map_err(|error| Error::Unknown(io::Error::other(error)))
    }

    fn check_sketch_base(&self) -> Result<(), Error> {
        let binding = &self.binding;
        let expected_len = self.source.len();
        let mut remaining = expected_len;
        let (file, current, bytes) = binding
            .snapshot(Some((&mut remaining, expected_len, "note length changed")))
            .map_err(|error| match error {
                Error::Invalid(_) => Error::Stale,
                error => error,
            })?;
        if !same_generation(&self.generation, &current) || bytes != self.source.as_bytes() {
            return Err(Error::Stale);
        }
        // Compare the whole relative lineage, including its spelling on
        // volumes where the old spelling could resolve to the same inode.
        let mut expected = platform::opened_path(&binding.root.directory)?;
        for (name, _) in &binding.ancestors {
            expected.push(OsStr::from_bytes(name.to_bytes()));
        }
        expected.push(OsStr::from_bytes(binding.name.to_bytes()));
        if platform::opened_path(&file)? != expected
            || !same_generation(&current, &file.metadata()?)
            || !owns_child(binding.parent(), &binding.name, &current)
        {
            return Err(Error::Stale);
        }
        binding.check()
    }

    fn snapshot_sketch(&self, name: &CStr) -> Result<(File, Metadata, Vec<u8>), Error> {
        let binding = &self.binding;
        binding.check()?;
        let file = open_child(binding.parent(), name, Access::Read)?;
        self.check_sketch_spelling(name, &file)?;
        let mut remaining = svg::MAX_BYTES;
        snapshot_opened(
            binding.parent(),
            name,
            file,
            Some((&mut remaining, svg::MAX_BYTES, "sketch exceeds byte limit")),
        )
    }

    fn check_sketch_entry(
        &self,
        name: &CStr,
        file: &File,
        expected: &Metadata,
    ) -> Result<(), Error> {
        self.check_sketch_spelling(name, file)?;
        if !same_generation(expected, &file.metadata()?)
            || !owns_child(self.binding.parent(), name, expected)
        {
            return Err(Error::Stale);
        }
        self.binding.check()
    }

    fn check_sketch_spelling(&self, name: &CStr, file: &File) -> Result<(), Error> {
        let parent = platform::opened_path(self.binding.parent())?;
        if platform::opened_path(file)? != parent.join(OsStr::from_bytes(name.to_bytes())) {
            return Err(Error::Stale);
        }
        Ok(())
    }
}

fn validate_svg(source: &str) -> Result<(), Error> {
    if !svg::valid(source) {
        return Err(Error::Invalid("invalid sketch SVG"));
    }
    Ok(())
}

/// Check the generated sketch filename grammar without accessing the filesystem.
pub fn is_sketch_asset_name(asset: &str) -> bool {
    asset
        .strip_prefix("rkn-sketch-")
        .and_then(|name| name.strip_suffix(".svg"))
        .is_some_and(|id| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
}

fn asset_name(asset: &str) -> Result<CString, Error> {
    if !is_sketch_asset_name(asset) {
        return Err(Error::Invalid("invalid sketch asset name"));
    }
    Ok(CString::new(asset).expect("validated ASCII filename"))
}

#[cfg(test)]
mod tests;
