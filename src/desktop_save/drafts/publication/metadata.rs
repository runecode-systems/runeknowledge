//! Evidence is accepted only for ordinary Unix permissions.

use super::*;

const UNSUPPORTED: &str = "unsupported publication permissions";

pub(super) fn ordinary_permissions(file: &File, metadata: &Metadata) -> Result<(), Error> {
    if metadata.mode() & 0o7000 != 0 || !without_acl(file)? {
        return Err(Error::Invalid(UNSUPPORTED));
    }
    Ok(())
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
pub(super) fn same_owner(original: &Metadata, staged: &Metadata) -> Result<(), Error> {
    if (original.uid(), original.gid()) != (staged.uid(), staged.gid()) {
        return Err(Error::Invalid(UNSUPPORTED));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn without_acl(file: &File) -> io::Result<bool> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn flistxattr(fd: c_int, list: *mut c_char, size: usize) -> isize;
        fn fgetxattr(fd: c_int, name: *const c_char, value: *mut c_void, size: usize) -> isize;
    }
    // A size-only query avoids allocating for attributes. Refuse any listed
    // attributes and check the ACL names explicitly even if listing hides them.
    // SAFETY: The descriptor is live and a null buffer requests only the size.
    match unsafe { flistxattr(file.as_raw_fd(), std::ptr::null_mut(), 0) } {
        0 => {}
        n if n > 0 => return Ok(false),
        _ => return Err(io::Error::last_os_error()),
    }
    const ENODATA: i32 = 61;
    for name in [c"system.posix_acl_access", c"system.nfs4_acl"] {
        // SAFETY: The descriptor and C string are live. This is a size query.
        if unsafe { fgetxattr(file.as_raw_fd(), name.as_ptr(), std::ptr::null_mut(), 0) } >= 0 {
            return Ok(false);
        }
        let error = io::Error::last_os_error();
        // Local filesystems can leave the NFS-specific name unsupported.
        if error.raw_os_error() != Some(ENODATA)
            && !(name == c"system.nfs4_acl" && error.kind() == io::ErrorKind::Unsupported)
        {
            return Err(error);
        }
    }
    Ok(true)
}

#[cfg(target_os = "macos")]
fn without_acl(file: &File) -> io::Result<bool> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn acl_get_fd_np(fd: c_int, kind: c_int) -> *mut c_void;
        fn acl_free(acl: *mut c_void) -> c_int;
    }
    const ACL_TYPE_EXTENDED: c_int = 0x100;
    // SAFETY: The descriptor is live. A non-null ACL is owned by this caller.
    let acl = unsafe { acl_get_fd_np(file.as_raw_fd(), ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        let error = io::Error::last_os_error();
        return match error.kind() {
            io::ErrorKind::NotFound => Ok(true),
            _ => Err(error),
        };
    }
    // SAFETY: This is the pointer returned by acl_get_fd_np above.
    status(unsafe { acl_free(acl) })?;
    Ok(false)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn without_acl(_: &File) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}
