use super::super::BOUNDARY;
use crate::{Error, Notebook};
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::fs::{self, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

// Darwin SDK: sys/attr.h, sys/_types/_fsid_t.h and the LP64 unistd.h declaration.
const ATTR_BIT_MAP_COUNT: u16 = 5;
const ATTR_CMN_FSID: u32 = 0x0000_0004;
const ATTR_DIR_MOUNTSTATUS: u32 = 0x0000_0004;
const DIR_MNTSTATUS_MNTPOINT: u32 = 0x0000_0001;
const DIR_MNTSTATUS_TRIGGER: u32 = 0x0000_0002;
const FSOPT_NOFOLLOW: c_uint = 0x0000_0001;
const FSOPT_REPORT_FULLSIZE: c_uint = 0x0000_0004;

#[repr(C)]
struct AttrList {
    bitmap_count: u16,
    reserved: u16,
    groups: [u32; 5],
}

type FsId = [u8; 8];

#[repr(C)]
#[derive(Default)]
struct Reply {
    length: u32,
    fsid: FsId,
    mount_status: u32,
}

unsafe extern "C" {
    fn getattrlist(
        path: *const c_char,
        attrs: *mut c_void,
        buffer: *mut c_void,
        size: usize,
        options: c_uint,
    ) -> c_int;
}

impl Reply {
    fn fsid(&self, size: usize, status: c_int) -> Result<FsId, Error> {
        if status != 0
            || self.length as usize != size
            || self.mount_status & (DIR_MNTSTATUS_MNTPOINT | DIR_MNTSTATUS_TRIGGER) != 0
        {
            return Err(Error::Invalid(BOUNDARY));
        }
        Ok(self.fsid)
    }
}

fn probe(path: &Path, check_mount_status: bool) -> Result<FsId, Error> {
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Invalid(BOUNDARY))?;
    let mut attrs = AttrList {
        bitmap_count: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        groups: [ATTR_CMN_FSID, 0, 0, 0, 0],
    };
    let mut reply = Reply::default();
    let size = if check_mount_status {
        attrs.groups[2] = ATTR_DIR_MOUNTSTATUS;
        size_of::<Reply>()
    } else {
        std::mem::offset_of!(Reply, mount_status)
    };
    // SAFETY: The path is NUL-terminated, attrs matches Darwin's attrlist,
    // and the initialized, aligned reply has room for the supplied size.
    let status = unsafe {
        getattrlist(
            path.as_ptr(),
            (&raw mut attrs).cast(),
            (&raw mut reply).cast(),
            size,
            FSOPT_NOFOLLOW | FSOPT_REPORT_FULLSIZE,
        )
    };
    reply.fsid(size, status)
}

pub(in crate::resolve::collection) fn metadata(
    notebook: &Notebook,
    relative: &Path,
) -> Result<Metadata, Error> {
    metadata_with(notebook, relative, probe)
}

fn metadata_with(
    notebook: &Notebook,
    relative: &Path,
    probe: impl Fn(&Path, bool) -> Result<FsId, Error>,
) -> Result<Metadata, Error> {
    let root = notebook
        .directory
        .metadata()
        .map_err(|_| Error::Invalid(BOUNDARY))?;
    if relative == Path::new(".") {
        notebook.check_inspection_root()?;
        probe(&notebook.root, false)?;
        return Ok(root);
    }

    let path = notebook.root.join(relative);
    // getattrlist's NOFOLLOW applies at the leaf. Validate the parent path
    // before either metadata lookup, including when rechecking a snapshot.
    notebook
        .check_parent(&path)
        .map_err(|_| Error::Invalid(BOUNDARY))?;
    let entry = fs::symlink_metadata(&path).map_err(|_| Error::Invalid(BOUNDARY))?;
    if entry.file_type().is_symlink()
        || entry.dev() != root.dev()
        || probe(&path, entry.is_dir())? != probe(&notebook.root, false)?
    {
        return Err(Error::Invalid(BOUNDARY));
    }
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn requires_exact_reply_length_and_rejects_mounts_and_triggers() {
        assert_eq!(size_of::<AttrList>(), 24);
        assert_eq!(size_of::<Reply>(), 16);
        assert_eq!(std::mem::offset_of!(Reply, mount_status), 12);
        for size in [12, 16] {
            let mut reply = Reply {
                length: size as u32,
                fsid: [7; 8],
                mount_status: 0,
            };
            assert_eq!(reply.fsid(size, 0).unwrap(), [7; 8]);
            assert!(reply.fsid(size, -1).is_err());
            for wrong_size in [0, size - 1, size + 1] {
                reply.length = wrong_size as u32;
                assert!(reply.fsid(size, 0).is_err());
            }
        }
        for flag in [DIR_MNTSTATUS_MNTPOINT, DIR_MNTSTATUS_TRIGGER] {
            let reply = Reply {
                length: 16,
                mount_status: flag,
                ..Reply::default()
            };
            assert!(reply.fsid(16, 0).is_err());
        }
    }

    #[test]
    fn rejects_same_device_crossings_and_symlinks() {
        let fixture = Fixture::new();
        let notebook = Notebook::open(&fixture.root).unwrap();
        let file = Path::new("private.md");
        let directory = Path::new("private-dir");
        fs::write(fixture.root.join(file), b"private").unwrap();
        fs::create_dir(fixture.root.join(directory)).unwrap();

        for entry in [file, directory] {
            let result = metadata_with(&notebook, entry, |path, directory_status| {
                let is_root = path == fixture.root;
                assert_eq!(directory_status, !is_root && entry == directory);
                Ok(if is_root { [1; 8] } else { [2; 8] })
            });
            assert!(matches!(result, Err(Error::Invalid(BOUNDARY))));
        }
        let result = metadata_with(&notebook, directory, |_, directory_status| {
            Reply {
                length: if directory_status { 16 } else { 12 },
                fsid: [1; 8],
                mount_status: if directory_status {
                    DIR_MNTSTATUS_MNTPOINT
                } else {
                    0
                },
            }
            .fsid(if directory_status { 16 } else { 12 }, 0)
        });
        assert!(matches!(result, Err(Error::Invalid(BOUNDARY))));

        std::os::unix::fs::symlink(&fixture.root, fixture.root.join("alias")).unwrap();
        for path in [Path::new("alias"), Path::new("alias/private.md")] {
            let result = metadata_with(&notebook, path, |_, _| panic!("probed a symlink path"));
            assert!(matches!(result, Err(Error::Invalid(BOUNDARY))));
        }
    }
}
