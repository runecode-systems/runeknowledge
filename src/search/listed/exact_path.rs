use crate::{Error, same_generation};
use std::ffi::{CStr, CString, c_int};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};

#[cfg(test)]
thread_local! {
    static EXACT_ENTRY_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_exact_entry_checks() -> usize {
    EXACT_ENTRY_CHECKS.with(|count| count.replace(0))
}

pub(super) fn inspect<T>(
    directory: &File,
    path: &str,
    snapshot: impl FnOnce() -> Result<T, Error>,
) -> Result<T, Error> {
    let mut parent = directory.try_clone()?;
    let mut parents = Vec::new();
    let (ancestors, leaf) = path.rsplit_once('/').unwrap_or(("", path));
    // NotePath has already validated the components. Enumerate each pinned
    // parent as in draft entry verification, since lookup can resolve aliases.
    for part in ancestors.split('/').filter(|part| !part.is_empty()) {
        let (name, before) = exact_entry(&parent, part)?;
        let child = open_directory(&parent, &name)?;
        parents.push((parent, before));
        parent = child;
    }
    let (_, before) = exact_entry(&parent, leaf)?;
    parents.push((parent, before));

    let result = snapshot()?;
    // NotePath checks the identities of all edges during the snapshot.
    // Require the enumerated parents to stay stable across that read.
    for (parent, before) in parents.into_iter().rev() {
        if !same_generation(&before, &parent.metadata()?) {
            return Err(Error::Stale);
        }
    }
    Ok(result)
}

fn exact_entry(parent: &File, part: &str) -> Result<(CString, std::fs::Metadata), Error> {
    #[cfg(test)]
    EXACT_ENTRY_CHECKS.with(|count| count.set(count.get() + 1));
    let name = CString::new(part).map_err(|_| Error::Invalid("invalid Markdown path"))?;
    let before = parent.metadata()?;
    if !has_spelling(parent, &name)? {
        return Err(Error::Stale);
    }
    Ok((name, before))
}

fn open_directory(directory: &File, name: &CStr) -> io::Result<File> {
    #[cfg(target_os = "macos")]
    const FLAGS: c_int = 0x100000 | 0x100 | 0x1000000;
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    const FLAGS: c_int = 0x4000 | 0x8000 | 0o2000000;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const FLAGS: c_int = 0x10000 | 0x20000 | 0o2000000;

    #[cfg(any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(target_arch = "aarch64", target_arch = "x86_64")
        )
    ))]
    {
        use std::ffi::c_char;

        unsafe extern "C" {
            fn openat(directory: c_int, name: *const c_char, flags: c_int, ...) -> c_int;
        }

        // SAFETY: The descriptor and name are live. The flags request a
        // directory, no symlink following, and close-on-exec.
        let fd = unsafe { openat(directory.as_raw_fd(), name.as_ptr(), FLAGS) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a new owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
    #[cfg(not(any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(target_arch = "aarch64", target_arch = "x86_64")
        )
    )))]
    {
        let _ = (directory, name);
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(target_os = "linux")]
fn has_spelling(directory: &File, name: &CStr) -> io::Result<bool> {
    use std::os::unix::ffi::OsStrExt;

    for entry in std::fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))? {
        if entry?.file_name().as_bytes() == name.to_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(target_os = "macos")]
fn has_spelling(directory: &File, name: &CStr) -> io::Result<bool> {
    use std::ffi::c_void;
    use std::os::fd::IntoRawFd;

    #[repr(C)]
    struct Dirent {
        inode: u64,
        seek_offset: u64,
        record_len: u16,
        name_len: u16,
        kind: u8,
        name: [u8; 1024],
    }

    unsafe extern "C" {
        #[cfg_attr(target_arch = "x86_64", link_name = "fdopendir$INODE64")]
        fn fdopendir(fd: c_int) -> *mut c_void;
        #[cfg_attr(target_arch = "x86_64", link_name = "readdir$INODE64")]
        fn readdir(directory: *mut c_void) -> *const Dirent;
        fn closedir(directory: *mut c_void) -> c_int;
    }

    // A separate open keeps the enumeration offset off the held descriptor.
    let file = open_directory(directory, c".")?;
    // SAFETY: The descriptor is live. The stream owns it on success.
    let stream = unsafe { fdopendir(file.as_raw_fd()) };
    if stream.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _ = file.into_raw_fd();
    let found = loop {
        // SAFETY: The stream is live. Inspect each entry before the next call.
        let entry = unsafe { readdir(stream) };
        if entry.is_null() {
            // Read errors and absence both fail closed in exact_entry.
            break false;
        }
        // SAFETY: readdir supplies the fixed header and at least name_len name
        // bytes. A record can be shorter than the full Dirent layout.
        let spelling = unsafe {
            let len = usize::from((*entry).name_len);
            let record_len = usize::from((*entry).record_len);
            let offset = std::mem::offset_of!(Dirent, name);
            if len > 1024 || offset + len >= record_len {
                break false;
            }
            std::slice::from_raw_parts(std::ptr::addr_of!((*entry).name).cast::<u8>(), len)
        };
        if spelling == name.to_bytes() {
            break true;
        }
    };
    // SAFETY: The stream is live and will not be used again.
    if unsafe { closedir(stream) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(found)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn has_spelling(_: &File, _: &CStr) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}
