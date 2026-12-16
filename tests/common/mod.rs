use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Fixture {
    scratch: PathBuf,
    pub root: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        let scratch = loop {
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = temp.join(format!("rk-test-{}-{unique}", std::process::id()));
            match fs::create_dir(&path) {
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
