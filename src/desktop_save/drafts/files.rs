use super::*;
use std::path::Component;

#[cfg(target_os = "macos")]
type Mode = u16;
#[cfg(not(target_os = "macos"))]
type Mode = u32;

unsafe extern "C" {
    fn mkdirat(directory: c_int, name: *const c_char, mode: Mode) -> c_int;
    fn geteuid() -> u32;
}

fn owned_private(metadata: &Metadata, mode: u32) -> bool {
    // SAFETY: geteuid takes no arguments.
    metadata.uid() == unsafe { geteuid() } && metadata.mode() & 0o7777 == mode
}

pub(super) fn private_file(directory: &File, name: &CStr) -> io::Result<File> {
    let file = open_child(directory, name, Access::Read)?;
    if !is_private_file(&file.metadata()?) {
        return Err(invalid());
    }
    Ok(file)
}

pub(super) fn is_private_file(metadata: &Metadata) -> bool {
    metadata.is_file() && metadata.nlink() == 1 && owned_private(metadata, 0o600)
}

pub(super) fn private_directory(
    path: &Path,
    notebook: &Metadata,
    create: bool,
) -> io::Result<File> {
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    let mut directory = File::open("/")?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        if same_identity(&directory.metadata()?, notebook) {
            return Err(invalid());
        }
        let name = CString::new(name.as_bytes()).map_err(|_| invalid())?;
        directory = match open_child(&directory, &name, Access::Directory) {
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                // SAFETY: The descriptor is open and the name is NUL-terminated.
                let created =
                    status(unsafe { mkdirat(directory.as_raw_fd(), name.as_ptr(), 0o700) });
                if let Err(error) = created
                    && error.kind() != io::ErrorKind::AlreadyExists
                {
                    return Err(error);
                }
                directory.sync_all()?;
                open_child(&directory, &name, Access::Directory)?
            }
            other => other?,
        };
    }
    let metadata = directory.metadata()?;
    if !owned_private(&metadata, 0o700)
        || same_identity(&metadata, notebook)
        || path.parent().is_none()
    {
        return Err(invalid());
    }
    Ok(directory)
}

pub(super) fn replace(directory: &File, bytes: &[u8]) -> io::Result<()> {
    // A crash may leave staging behind. Validate it before removing it.
    let fd = directory.as_raw_fd();
    match private_file(directory, STAGING) {
        // SAFETY: The descriptor is live and the names are static C strings.
        Ok(_) => status(unsafe { unlinkat(fd, STAGING.as_ptr(), 0) })?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = open_child(directory, STAGING, Access::Create)?;
    let replace = (|| {
        file.set_permissions(Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if !owns_child(directory, STAGING, &file.metadata()?) {
            return Err(invalid());
        }
        // SAFETY: Both names are in the locked directory.
        status(unsafe { renameat(fd, STAGING.as_ptr(), fd, DATABASE.as_ptr()) })
    })();
    if replace.is_err()
        && file
            .metadata()
            .is_ok_and(|metadata| owns_child(directory, STAGING, &metadata))
    {
        // SAFETY: This is our staging file in the locked directory.
        let _ = unsafe { unlinkat(fd, STAGING.as_ptr(), 0) };
    }
    replace?;
    directory.sync_all()?;
    Ok(())
}

// A successful lookup can use an alias. Verify the spelling against an
// enumeration pinned to the same parent rather than the lookup cache.
pub(super) fn exact_entry(directory: &File, name: &CStr, child: &Metadata) -> Result<(), Error> {
    let before = directory.metadata()?;
    if !has_spelling(directory, name)?
        || !owns_child(directory, name, child)
        || !same_generation(&before, &directory.metadata()?)
    {
        return Err(Error::Stale);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn has_spelling(directory: &File, name: &CStr) -> io::Result<bool> {
    for entry in fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))? {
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
    let file = open_child(directory, c".", Access::Directory)?;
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
    status(unsafe { closedir(stream) })?;
    Ok(found)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn has_spelling(_: &File, _: &CStr) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}
