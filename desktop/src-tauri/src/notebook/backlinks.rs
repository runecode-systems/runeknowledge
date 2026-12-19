use super::*;
use std::fs::File;

#[derive(Serialize)]
pub(crate) struct BacklinkRow {
    path: String,
    line: usize,
}

#[derive(Serialize)]
pub(crate) struct BacklinkReply {
    session: String,
    path: String,
    hits: Vec<BacklinkRow>,
    truncated: bool,
}

impl<F: NotebookFs<Identity = File>> Browser<F> {
    pub(crate) fn backlinks(&self, session: &str, path: &str) -> Result<BacklinkReply, Error> {
        let _worker = self.search_worker.lock().map_err(|_| Error::Internal)?;
        let notebook = self
            .state()?
            .active
            .as_ref()
            .filter(|notebook| notebook.session == session)
            .cloned()
            .ok_or(Error::InactiveSession)?;
        if notebook
            .paths
            .binary_search_by(|listed| listed.as_str().cmp(path))
            .is_err()
        {
            return Err(Error::UnlistedPath);
        }
        self.check_identity(&notebook)?;
        if !notebook.complete {
            return Err(Error::CannotRead);
        }
        let result = runeknowledge::backlinks_listed(
            &notebook.root,
            &notebook.identity,
            &notebook.paths,
            path,
        );
        self.check_identity(&notebook)?;
        if !Self::is_active(&*self.state()?, session) {
            return Err(Error::InactiveSession);
        }
        let result = result.map_err(|_| Error::CannotRead)?;
        Ok(BacklinkReply {
            session: session.to_owned(),
            path: path.to_owned(),
            hits: result
                .hits
                .into_iter()
                .map(|hit| BacklinkRow {
                    path: hit.path,
                    line: hit.line,
                })
                .collect(),
            truncated: result.truncated,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local_fs::LocalFs;
    use crate::notebook::tests::{Scratch, select};
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn links_are_scoped_to_listed_exact_paths_and_leave_save_authorization_intact() {
        let scratch = Scratch::new();
        let root = scratch.0.join("Notebook");
        fs::create_dir_all(root.join("A")).unwrap();
        fs::create_dir_all(root.join("B")).unwrap();
        for path in ["A/Same.md", "B/Same.md"] {
            fs::write(root.join(path), "target without an ID").unwrap();
        }
        fs::write(
            root.join("B/Source.md"),
            "---\nid: source\n---\n[one](../A/Same.md#heading)\n[two](Same.md)\n[escape](../../Outside.md)\n",
        ).unwrap();
        fs::write(
            scratch.0.join("Outside.md"),
            "[outside](Notebook/A/Same.md)",
        )
        .unwrap();
        let browser = Browser::new(LocalFs);
        let selected = select(&browser, &root);
        let session = &selected.session;
        let note = browser
            .read_ordered(session, "A/Same.md".into(), 1, None)
            .unwrap();
        fs::write(root.join("New.md"), "[unlisted](A/Same.md)").unwrap();

        let reply = browser.backlinks(session, "A/Same.md").unwrap();
        assert_eq!((&*reply.session, &*reply.path), (&**session, "A/Same.md"));
        assert_eq!(reply.hits.len(), 1);
        assert_eq!(
            (&*reply.hits[0].path, reply.hits[0].line),
            ("B/Source.md", 4)
        );
        assert_eq!(
            browser.backlinks(session, "B/Same.md").unwrap().hits[0].line,
            5
        );
        assert_eq!(
            browser.backlinks(session, "../Outside.md").err(),
            Some(Error::UnlistedPath)
        );
        assert_eq!(
            browser.backlinks("other", "A/Same.md").err(),
            Some(Error::InactiveSession)
        );
        assert_eq!(
            browser.save(session, "A/Same.md", &note.revision.unwrap(), &note.content),
            SaveOutcome::Unchanged
        );

        fs::rename(root.join("B"), scratch.0.join("Moved")).unwrap();
        symlink(scratch.0.join("Moved"), root.join("B")).unwrap();
        assert_eq!(
            browser.backlinks(session, "A/Same.md").err(),
            Some(Error::CannotRead)
        );
    }
}
