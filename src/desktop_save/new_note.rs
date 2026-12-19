use super::*;

/// One authorization to create an empty note in a pinned Notebook folder.
pub struct NewNote {
    binding: NotePath,
    folder: String,
}

impl NewNote {
    /// An empty relative folder denotes the Notebook root.
    pub fn prepare(root: &Path, directory: &File, folder: &str) -> Result<Self, Error> {
        Ok(Self {
            binding: NotePath::in_folder(root, directory, folder, "")?,
            folder: folder.to_owned(),
        })
    }

    pub fn filename(name: &str) -> Result<String, Error> {
        let stem = name.strip_suffix(".md").unwrap_or(name);
        let valid = !stem.is_empty()
            && stem.len() <= 252
            && stem.trim() == stem
            && !stem.ends_with('.')
            && !stem.to_ascii_lowercase().ends_with(".md")
            && !stem
                .chars()
                .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c));
        let base = stem.split('.').next().unwrap_or_default();
        let upper = base.trim_end_matches(' ').to_ascii_uppercase();
        let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || upper
                .strip_prefix("COM")
                .or_else(|| upper.strip_prefix("LPT"))
                .is_some_and(|digit| {
                    matches!(digit.as_bytes(), [b'0'..=b'9']) || matches!(digit, "¹" | "²" | "³")
                });
        if !valid || reserved {
            return Err(Error::Invalid("expected a portable Markdown name"));
        }
        Ok(format!("{stem}.md"))
    }

    pub fn create(
        self,
        name: &str,
        expected_paths: &[String],
    ) -> Result<(String, EditableSource), Error> {
        self.create_with(name, expected_paths, |file, parent| {
            file.sync_all().and_then(|()| parent.sync_all())
        })
    }

    fn create_with(
        mut self,
        name: &str,
        expected_paths: &[String],
        sync: impl FnOnce(&File, &File) -> io::Result<()>,
    ) -> Result<(String, EditableSource), Error> {
        let name = Self::filename(name)?;
        self.binding.name = CString::new(name.as_str()).expect("validated filename");
        let path = if self.folder.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", self.folder)
        };
        let root = open_child(&self.binding.root.directory, c".", Access::Read)?;
        let _lock = DirectoryLock::acquire(&root)?;
        self.binding.check()?;
        // ponytail: reuse the complete Notebook scan under the writer lock.
        // A maintained listing would be needed if large Notebooks make this slow.
        let listing = list(&self.binding.root.root)?;
        if !listing.diagnostics.is_empty() {
            return Err(Error::Invalid("incomplete Notebook"));
        }
        self.check_collision(&name, false)?;
        let uppercase = path.to_uppercase();
        let lowercase = path.to_lowercase();
        if expected_paths
            .iter()
            .any(|expected| matches_alias(expected, &uppercase, &lowercase))
        {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
        }
        if listing.paths != expected_paths {
            return Err(Error::Stale);
        }
        self.binding.check()?;
        let parent = self.binding.parent();
        let file = open_child(parent, &self.binding.name, Access::Create).map_err(rename_error)?;
        sync(&file, parent).map_err(Error::CommittedDurabilityUnconfirmed)?;

        // Publication uses the pinned descriptor. A concurrent external move
        // or replacement can still make the result uncertain after creation.
        let verify = || {
            let mut remaining = 0;
            self.check_collision(&name, true)?;
            let (opened, metadata, bytes) =
                self.binding
                    .snapshot(Some((&mut remaining, 0, "new note is no longer empty")))?;
            if !same_identity(&file.metadata()?, &metadata) || !bytes.is_empty() {
                return Err(Error::Stale);
            }
            Ok((opened, metadata))
        };
        let (original, generation) =
            verify().map_err(|error| Error::Unknown(io::Error::other(error)))?;
        Ok((
            path,
            EditableSource {
                binding: self.binding,
                _original: original,
                generation,
                source: String::new(),
            },
        ))
    }

    fn check_collision(&self, name: &str, created: bool) -> Result<(), Error> {
        self.binding.check()?;
        // Recheck directory identity around the ambient scan. Exclusive
        // descriptor-relative creation still arbitrates filesystem aliases.
        let directory = self.binding.root.root.join(&self.folder);
        let uppercase = name.to_uppercase();
        let lowercase = name.to_lowercase();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let filename = entry.file_name();
            let filename = filename
                .to_str()
                .ok_or(Error::Invalid("incomplete folder"))?;
            if (!created || filename != name) && matches_alias(filename, &uppercase, &lowercase) {
                return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
            }
        }
        self.binding.check()
    }
}

fn matches_alias(spelling: &str, uppercase: &str, lowercase: &str) -> bool {
    let spelling = spelling.trim_end_matches(['.', ' ']);
    spelling.to_uppercase() == uppercase || spelling.to_lowercase() == lowercase
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use std::os::unix::fs::symlink;

    #[test]
    fn validates_portable_names() {
        for name in [
            "",
            " ",
            ".",
            "..",
            ".md",
            "../Escape",
            "sub\\Escape",
            "Note.md.md",
            "Note.MD",
            "Note.Md.md",
            "NUL.md",
            "aux.notes.md",
            "lPt9",
            "COM0",
            "com¹.notes",
            " Note",
            "Note .md",
            "Note\u{2003}",
            "Note.",
            "x\n.md",
            "x\u{85}",
            "x:stream",
        ] {
            assert!(NewNote::filename(name).is_err(), "{name:?}");
        }
        assert_eq!(
            NewNote::filename("Field notes 2.md").unwrap(),
            "Field notes 2.md"
        );
        assert_eq!(
            NewNote::filename("Field notes 2").unwrap(),
            "Field notes 2.md"
        );
        assert_eq!(NewNote::filename("種").unwrap(), "種.md");
        assert_eq!(NewNote::filename("種  1.2.md").unwrap(), "種  1.2.md");
        assert!(NewNote::filename(&"種".repeat(84)).is_ok());
        assert!(NewNote::filename(&"種".repeat(85)).is_err());
    }

    #[test]
    fn prepare_does_not_write_and_create_rejects_case_alias_and_symlink() {
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let prepare = || NewNote::prepare(root, &directory, "").unwrap();
        let intent = prepare();
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        let (path, source) = intent.create("種 STRASSE 1.2", &[]).unwrap();
        assert_eq!(path, "種 STRASSE 1.2.md");
        assert_eq!(fs::read(root.join(&path)).unwrap(), b"");
        assert_eq!(source.save("Fictional draft").unwrap(), Save::Committed);
        let paths = [path];
        assert!(
            matches!(prepare().create("種 Straße 1.2", &paths), Err(Error::Io(e))
            if e.kind() == io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read(root.join(&paths[0])).unwrap(), b"Fictional draft");
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert!(
            matches!(prepare().create("Ébauche", &["ébauche.md".to_owned()]), Err(Error::Io(e))
            if e.kind() == io::ErrorKind::AlreadyExists)
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        symlink(root.join("missing"), root.join("Link.md")).unwrap();
        assert!(matches!(
            prepare().create("Link", &paths),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn sync_failure_does_not_return_an_editable_revision() {
        let fixture = Fixture::new();
        let root = &fixture.root;
        let directory = File::open(root).unwrap();
        let intent = NewNote::prepare(root, &directory, "").unwrap();
        let result = intent.create_with("Field", &[], |_, _| Err(io::Error::other("sync")));
        assert!(matches!(
            result,
            Err(Error::CommittedDurabilityUnconfirmed(_))
        ));
        assert_eq!(fs::read(root.join("Field.md")).unwrap(), b"");
    }

    #[test]
    fn rejects_replaced_folder_and_changed_listing() {
        let fixture = Fixture::new();
        let root = &fixture.root;
        let folder = root.join("Field");
        fs::create_dir(&folder).unwrap();
        let directory = File::open(root).unwrap();
        assert!(NewNote::prepare(root, &directory, "Field/..").is_err());
        let intent = NewNote::prepare(root, &directory, "Field").unwrap();
        let moved = root.join("Moved");
        fs::rename(&folder, &moved).unwrap();
        fs::create_dir(&folder).unwrap();
        assert!(matches!(intent.create("New", &[]), Err(Error::Stale)));
        assert!(!moved.join("New.md").exists());
        assert!(!folder.join("New.md").exists());

        let intent = NewNote::prepare(root, &directory, "Field").unwrap();
        fs::write(folder.join("External.md"), "external change").unwrap();
        assert!(matches!(intent.create("New", &[]), Err(Error::Stale)));
        assert!(!folder.join("New.md").exists());
        symlink(&folder, root.join("Alias")).unwrap();
        assert!(NewNote::prepare(root, &directory, "Alias").is_err());
    }
}
