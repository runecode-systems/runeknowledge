use super::*;
use runeknowledge::{ListedMatch, ListedSearch};
use std::fs::File;

#[derive(Default)]
pub(super) struct SearchState {
    pub(super) order: u64,
    pub(super) results: Option<ListedSearch>,
}

#[derive(Serialize)]
pub(crate) struct SearchRow {
    path: String,
    #[serde(flatten)]
    matched: SearchMatch,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SearchMatch {
    Body { line: usize, excerpt: String },
    Filename,
    Folder,
}

#[derive(Serialize)]
pub(crate) struct SearchReply {
    session: String,
    generation: u64,
    hits: Vec<SearchRow>,
    incomplete: bool,
    truncated: bool,
}

#[derive(Serialize)]
pub(crate) struct SourceReply {
    session: String,
    generation: u64,
    ordinal: usize,
    pub(crate) path: String,
    line: Option<usize>,
    #[serde(flatten)]
    pub(crate) note: NoteRead,
}

impl<F: NotebookFs<Identity = File>> Browser<F> {
    pub(crate) fn search(
        &self,
        session: &str,
        order: u64,
        phrase: &str,
    ) -> Result<SearchReply, Error> {
        let notebook = self.begin_search(session, order)?;
        // Only one scanner holds its input and snapshot budget at a time.
        let _worker = self.search_worker.lock().map_err(|_| Error::Internal)?;
        Self::check_search(&*self.state()?, session, order)?;
        self.check_identity(&notebook)?;
        let results = runeknowledge::search_listed(
            &notebook.root,
            &notebook.identity,
            &notebook.paths,
            phrase,
        );
        self.check_identity(&notebook)?;
        self.publish_search(
            &notebook,
            order,
            results.map_err(|error| match error {
                runeknowledge::Error::Invalid(_) => Error::InvalidSearch,
                _ => Error::CannotRead,
            })?,
        )
    }

    fn begin_search(&self, session: &str, order: u64) -> Result<Arc<Notebook<File>>, Error> {
        let mut state = self.state()?;
        let notebook = state
            .active
            .as_ref()
            .filter(|notebook| notebook.session == session)
            .cloned()
            .ok_or(Error::InactiveSession)?;
        if order <= state.search.order {
            return Err(Error::SearchExpired);
        }
        state.search = SearchState {
            order,
            results: None,
        };
        Ok(notebook)
    }

    fn check_search(state: &State<File>, session: &str, order: u64) -> Result<(), Error> {
        if !Self::is_active(state, session) {
            return Err(Error::InactiveSession);
        }
        if order != state.search.order {
            return Err(Error::SearchExpired);
        }
        Ok(())
    }

    fn publish_search(
        &self,
        notebook: &Notebook<File>,
        order: u64,
        results: ListedSearch,
    ) -> Result<SearchReply, Error> {
        let mut state = self.state()?;
        Self::check_search(&state, &notebook.session, order)?;
        if !state
            .active
            .as_deref()
            .is_some_and(|active| std::ptr::eq(active, notebook))
        {
            return Err(Error::SearchExpired);
        }
        let reply = SearchReply {
            session: notebook.session.clone(),
            generation: order,
            hits: results
                .hits
                .iter()
                .map(|hit| SearchRow {
                    path: hit.path.clone(),
                    matched: match &hit.matched {
                        ListedMatch::Body { line, excerpt } => SearchMatch::Body {
                            line: *line,
                            excerpt: excerpt.clone(),
                        },
                        ListedMatch::Filename => SearchMatch::Filename,
                        ListedMatch::Folder => SearchMatch::Folder,
                    },
                })
                .collect(),
            incomplete: !notebook.complete || results.incomplete,
            truncated: results.truncated,
        };
        state.search.results = Some(results);
        Ok(reply)
    }

    pub(crate) fn show_source(
        &self,
        session: &str,
        generation: u64,
        ordinal: usize,
        order: u64,
    ) -> Result<SourceReply, Error> {
        let (request, path, line, source) = {
            let mut state = self.state()?;
            Self::check_search(&state, session, generation)?;
            let results = state.search.results.as_ref().ok_or(Error::SearchExpired)?;
            let hit = results.hits.get(ordinal).ok_or(Error::SearchExpired)?;
            let source = results
                .sources
                .get(&hit.path)
                .cloned()
                .ok_or(Error::SearchExpired)?;
            let (path, line) = (hit.path.clone(), hit.matched.line());
            let request = Self::begin_read_locked(
                &mut state,
                session,
                path.clone(),
                order,
                Some(generation),
            )?;
            (request, path, line, source)
        };
        let note = self.finish_read_with(request, None, |notebook, path| {
            source
                .verify(
                    &notebook.root,
                    &notebook.identity,
                    path,
                    line,
                    notebook.complete,
                )
                .map_err(|_| Error::SourceChanged)
        })?;
        Ok(SourceReply {
            session: session.to_owned(),
            generation,
            ordinal,
            path,
            line,
            note,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_fs::LocalFs;
    use crate::notebook::tests::{Pick, Scratch, select};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn scoped_results_and_verified_source_preserve_save_authorization() {
        let scratch = Scratch::new();
        let root = &scratch.0;
        fs::write(root.join("A.md"), "heading\r\nFriday\r\nFriday").unwrap();
        fs::write(root.join("B.md"), "Friday").unwrap();
        let browser = Browser::new(LocalFs);
        let selected = select(&browser, root);
        let session = &selected.session;
        let read = browser
            .read_ordered(session, "B.md".into(), 1, None)
            .unwrap();
        fs::write(root.join("New.md"), "Friday").unwrap();
        let results = browser.search(session, 1, "friday").unwrap();
        assert_eq!(
            results
                .hits
                .iter()
                .map(|hit| match &hit.matched {
                    SearchMatch::Body { line, .. } => (hit.path.as_str(), *line),
                    _ => panic!("expected body match"),
                })
                .collect::<Vec<_>>(),
            [("A.md", 2), ("A.md", 3), ("B.md", 1)]
        );
        assert!(
            matches!(&results.hits[1].matched, SearchMatch::Body { excerpt, .. } if excerpt == "Friday")
        );
        assert_eq!(
            browser.save(session, "B.md", &read.revision.unwrap(), "Friday"),
            SaveOutcome::Unchanged
        );
        assert!(browser.choose(&Pick(None)).unwrap().is_none());
        assert_eq!(
            browser.show_source("forged", 1, 0, 2).err(),
            Some(Error::InactiveSession)
        );
        assert_eq!(
            browser.show_source(session, 1, 3, 2).err(),
            Some(Error::SearchExpired)
        );
        let source = browser.show_source(session, 1, 1, 2).unwrap();
        assert_eq!(
            (
                source.path.as_str(),
                source.line,
                source.note.content.as_str()
            ),
            ("A.md", Some(3), "heading\r\nFriday\r\nFriday")
        );
        assert_eq!(
            browser.save(
                session,
                "A.md",
                &source.note.revision.unwrap(),
                &source.note.content
            ),
            SaveOutcome::Unchanged
        );
        assert_eq!(
            browser.show_source(session, 1, 0, 1).err(),
            Some(Error::CannotRead)
        );

        let replacement = select(&browser, root);
        assert_eq!(
            browser.show_source(session, 1, 0, 3).err(),
            Some(Error::InactiveSession)
        );
        assert_eq!(
            browser
                .search(&replacement.session, 1, "Friday")
                .unwrap()
                .hits
                .len(),
            4
        );
    }

    #[test]
    fn a_verified_nested_hit_can_save_and_reopen_its_source() {
        let scratch = Scratch::new();
        let root = &scratch.0;
        fs::create_dir(root.join("Nested")).unwrap();
        let path = "Nested/Log.md";
        fs::write(root.join(path), "Friday 🧭\r\n").unwrap();
        fs::write(root.join("Log.md"), "another log").unwrap();
        let browser = Browser::new(LocalFs);
        let selection = select(&browser, root);
        let session = &selection.session;
        let result = browser.search(session, 1, "Friday").unwrap();
        assert_eq!(result.hits.len(), 1);
        let source = browser.show_source(session, 1, 0, 1).unwrap();
        assert_eq!(source.path, path);
        let revision = source.note.revision.unwrap();
        assert_eq!(
            browser.save(session, "Log.md", &revision, "wrong"),
            SaveOutcome::Stale
        );
        assert_eq!(
            browser.save(session, path, &revision, "Friday 観測\r\n"),
            SaveOutcome::Committed,
        );
        assert_eq!(
            browser
                .read_ordered(session, path.into(), 2, None)
                .unwrap()
                .content,
            "Friday 観測\r\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("Log.md")).unwrap(),
            "another log"
        );
    }

    #[test]
    fn path_hits_use_the_verified_open_and_revoke_stale_results() {
        let scratch = Scratch::new();
        let root = &scratch.0;
        fs::create_dir(root.join("Nested")).unwrap();
        let path = "Nested/Log.md";
        fs::write(root.join(path), "").unwrap();
        let browser = Browser::new(LocalFs);
        let selected = select(&browser, root);
        let session = &selected.session;
        let result = browser.search(session, 1, "nested").unwrap();
        assert!(matches!(result.hits[0].matched, SearchMatch::Folder));
        let source = browser.show_source(session, 1, 0, 1).unwrap();
        assert_eq!(source.path, path);
        assert_eq!(source.line, None);
        assert!(source.note.revision.is_some());

        let result = browser.search(session, 2, "log.md").unwrap();
        assert!(matches!(result.hits[0].matched, SearchMatch::Filename));
        assert_eq!(
            browser.show_source(session, 1, 0, 2).err(),
            Some(Error::SearchExpired)
        );
        fs::write(root.join(path), "changed").unwrap();
        assert_eq!(
            browser.show_source(session, 2, 0, 2).err(),
            Some(Error::SourceChanged)
        );
    }

    #[test]
    fn stale_sources_never_publish_a_line_or_revision() {
        let scratch = Scratch::new();
        let root = &scratch.0;
        let original = "leading text\nFriday\nFriday";
        for mutation in 0..7 {
            let path = root.join("A.md");
            fs::write(&path, original).unwrap();
            let browser = Browser::new(LocalFs);
            let selected = select(&browser, root);
            let session = &selected.session;
            browser.search(session, 1, "friday").unwrap();

            match mutation {
                0 => fs::write(&path, "leading text\nfriday\nFriday").unwrap(),
                1 => fs::write(&path, "Leading text\nFriday\nFriday").unwrap(),
                2 => fs::write(&path, format!("inserted\n{original}")).unwrap(),
                3 => fs::remove_file(&path).unwrap(),
                4 => {
                    fs::rename(&path, root.join("outside")).unwrap();
                    symlink("outside", &path).unwrap();
                }
                5 => {
                    let mut permissions = fs::metadata(&path).unwrap().permissions();
                    permissions.set_mode(permissions.mode() ^ 0o100);
                    fs::set_permissions(&path, permissions).unwrap();
                }
                _ => {
                    fs::rename(&path, root.join("outside")).unwrap();
                    fs::write(&path, original).unwrap();
                }
            }
            assert_eq!(
                browser.show_source(session, 1, 1, 1).err(),
                Some(Error::SourceChanged)
            );
            assert!(browser.state().unwrap().snapshots.is_empty());
            if fs::symlink_metadata(&path).is_ok() {
                fs::remove_file(path).unwrap();
            }
        }
    }

    #[test]
    fn superseded_searches_and_root_replacement_fail_closed() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("A.md"), "Friday").unwrap();
        let browser = Browser::new(LocalFs);
        let selected = select(&browser, &root);
        let session = &selected.session;

        let older = browser.begin_search(session, 1).unwrap();
        let delayed =
            runeknowledge::search_listed(&root, &older.identity, &older.paths, "Friday").unwrap();
        browser.search(session, 2, "Friday").unwrap();
        assert_eq!(
            browser.publish_search(&older, 1, delayed).err(),
            Some(Error::SearchExpired)
        );
        assert_eq!(
            browser.search(session, 1, "Friday").err(),
            Some(Error::SearchExpired)
        );
        assert_eq!(
            browser.show_source(session, 1, 0, 1).err(),
            Some(Error::SearchExpired)
        );

        fs::rename(&root, scratch.0.join("moved")).unwrap();
        fs::create_dir(&root).unwrap();
        fs::write(root.join("A.md"), "Friday").unwrap();
        assert_eq!(
            browser.show_source(session, 2, 0, 1).err(),
            Some(Error::NotebookChanged)
        );
        assert_eq!(
            browser.search(session, 3, "Friday").err(),
            Some(Error::InactiveSession)
        );
        assert!(browser.state().unwrap().search.results.is_none());
    }
}
