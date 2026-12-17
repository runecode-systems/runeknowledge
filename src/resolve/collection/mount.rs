#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
use {
    crate::{Error, Notebook},
    std::fs::Metadata,
    std::path::Path,
};

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod darwin;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) use darwin::metadata;

#[cfg(all(
    target_os = "linux",
    target_pointer_width = "64",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(super) fn metadata(notebook: &Notebook, relative: &Path) -> Result<Metadata, Error> {
    use super::BOUNDARY;
    use std::ffi::{CString, c_long};
    use std::fs::File;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    // Linux x86-64 and arm64 use this syscall number and open_how layout.
    const SYS_OPENAT2: c_long = 437;
    const O_PATH: u64 = 0o10000000;
    const O_CLOEXEC: u64 = 0o2000000;
    const RESOLVE_NO_XDEV: u64 = 0x01;
    const RESOLVE_NO_SYMLINKS: u64 = 0x04;
    const RESOLVE_BENEATH: u64 = 0x08;

    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }

    unsafe extern "C" {
        fn syscall(number: c_long, ...) -> c_long;
    }

    let path =
        CString::new(relative.as_os_str().as_bytes()).map_err(|_| Error::Invalid(BOUNDARY))?;
    let how = OpenHow {
        flags: O_PATH | O_CLOEXEC,
        mode: 0,
        resolve: RESOLVE_NO_XDEV | RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH,
    };
    // SAFETY: The directory descriptor is live, path is NUL-terminated, and
    // how points to the initialized Linux UAPI struct for the supplied size.
    let fd = unsafe {
        syscall(
            SYS_OPENAT2,
            notebook.directory.as_raw_fd(),
            path.as_ptr(),
            &raw const how,
            size_of::<OpenHow>(),
        )
    };
    if fd < 0 {
        return Err(Error::Invalid(BOUNDARY));
    }
    // SAFETY: A successful openat2 returns a new, owned file descriptor.
    let entry = unsafe { File::from_raw_fd(fd as i32) };
    entry.metadata().map_err(|_| Error::Invalid(BOUNDARY))
}

#[cfg(not(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "linux",
        target_pointer_width = "64",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
pub(super) fn metadata(_notebook: &Notebook, _relative: &Path) -> Result<Metadata, Error> {
    Err(Error::Invalid(
        "collection mount checking requires macOS arm64 or Linux x86-64 or arm64 with openat2",
    ))
}
