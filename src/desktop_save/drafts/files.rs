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
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 || !owned_private(&metadata, 0o600) {
        return Err(invalid());
    }
    Ok(file)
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
