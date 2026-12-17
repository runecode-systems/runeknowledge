use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Fixture {
    scratch: PathBuf,
    pub root: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        Self::under(&temp)
    }

    pub fn under(temp: &Path) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let scratch = loop {
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = temp.join(format!("rk-test-{}-{unique}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => break path,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create test directory: {error}"),
            }
        };
        let root = scratch.join("notebook");
        fs::create_dir(&root).unwrap();
        Self { scratch, root }
    }

    pub fn scratch(&self) -> &Path {
        &self.scratch
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.scratch).unwrap();
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct EntryState {
    path: std::path::PathBuf,
    inode: u64,
    mode: u32,
    links: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    bytes: Vec<u8>,
}

pub fn inventory(root: &Path) -> Vec<EntryState> {
    let mut paths = vec![root.to_owned()];
    let mut states = Vec::new();
    while let Some(path) = paths.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        let bytes = if metadata.is_dir() {
            paths.extend(
                fs::read_dir(&path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
            Vec::new()
        } else if metadata.is_symlink() {
            fs::read_link(&path)
                .unwrap()
                .into_os_string()
                .into_encoded_bytes()
        } else {
            fs::read(&path).unwrap()
        };
        states.push(EntryState {
            path,
            inode: metadata.ino(),
            mode: metadata.mode(),
            links: metadata.nlink(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            bytes,
        });
    }
    states.sort_by(|a, b| a.path.cmp(&b.path));
    states
}

pub fn write_literal_notes(root: &Path) {
    let note = root.join("sample.md");
    fs::write(
        &note,
        concat!(
            "---\r\nid: duplicate\r\ninvalid: [ café.* ]\r\n---\r\n\r\n```\n",
            " café.*  café.* \r\n CAFÉ.* \n cafe\u{301}.* \n caféX \n",
            "café.*\n café.\n* \n```\n café.* ",
        ),
    )
    .unwrap();
    fs::write(root.join("other.md"), "---\nid: duplicate\n---\n café.* ").unwrap();
    fs::write(root.join("ignored.txt"), " café.* ").unwrap();
}
