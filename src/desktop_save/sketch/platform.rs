use super::*;

pub(super) fn generated_asset() -> io::Result<String> {
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(format!(
        "rkn-sketch-{:032x}.svg",
        u128::from_be_bytes(bytes)
    ))
}

pub(super) fn publish_exclusive(directory: &File, from: &CStr, to: &CStr) -> io::Result<()> {
    use std::ffi::c_uint;

    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        #[link_name = "renameatx_np"]
        fn rename_exclusive(
            from_dir: c_int,
            from: *const c_char,
            to_dir: c_int,
            to: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    #[cfg(target_os = "linux")]
    unsafe extern "C" {
        #[link_name = "renameat2"]
        fn rename_exclusive(
            from_dir: c_int,
            from: *const c_char,
            to_dir: c_int,
            to: *const c_char,
            flags: c_uint,
        ) -> c_int;
    }
    #[cfg(target_os = "macos")]
    const EXCLUSIVE: c_uint = 4; // RENAME_EXCL
    #[cfg(target_os = "linux")]
    const EXCLUSIVE: c_uint = 1; // RENAME_NOREPLACE

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let fd = directory.as_raw_fd();
        // SAFETY: The descriptor is live and both names are NUL-terminated.
        status(unsafe { rename_exclusive(fd, from.as_ptr(), fd, to.as_ptr(), EXCLUSIVE) })
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (directory, from, to);
        Err(io::ErrorKind::Unsupported.into())
    }
}

// On a case-insensitive volume, openat alone cannot prove the entry spelling.
// Compare kernel-resolved paths on the pinned descriptors. All content I/O
// still goes through descriptor-relative opens.
#[cfg(target_os = "macos")]
pub(in crate::desktop_save) fn opened_path(file: &File) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
    }
    const F_GETPATH: c_int = 50;
    let mut path = [0_u8; 1024]; // Darwin MAXPATHLEN
    // SAFETY: The descriptor is live and the buffer has MAXPATHLEN bytes.
    status(unsafe {
        fcntl(
            file.as_raw_fd(),
            F_GETPATH,
            path.as_mut_ptr().cast::<c_char>(),
        )
    })?;
    let path = CStr::from_bytes_until_nul(&path).map_err(io::Error::other)?;
    Ok(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

#[cfg(target_os = "linux")]
pub(in crate::desktop_save) fn opened_path(file: &File) -> io::Result<PathBuf> {
    fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(in crate::desktop_save) fn opened_path(_: &File) -> io::Result<PathBuf> {
    Err(io::ErrorKind::Unsupported.into())
}
