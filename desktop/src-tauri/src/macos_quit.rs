//! Route AppKit termination requests through Tauri's guarded window close.

use std::ffi::{c_char, c_void};
use std::io;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

type Object = *mut c_void;
type Selector = *const c_void;
#[cfg(target_arch = "aarch64")]
type ObjcBool = bool;
#[cfg(not(target_arch = "aarch64"))]
type ObjcBool = std::ffi::c_schar;

type TerminationHandler = extern "C" fn(Object, Selector, Object) -> usize;

static APP: OnceLock<AppHandle> = OnceLock::new();

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Object;
    fn sel_registerName(name: *const c_char) -> Selector;
    fn objc_msgSend(receiver: Object, selector: Selector) -> Object;
    fn object_getClass(object: Object) -> Object;
    fn class_getInstanceMethod(class: Object, selector: Selector) -> Object;
    fn class_addMethod(
        class: Object,
        selector: Selector,
        implementation: TerminationHandler,
        encoding: *const c_char,
    ) -> ObjcBool;
    fn class_getMethodImplementation(
        class: Object,
        selector: Selector,
    ) -> unsafe extern "C" fn(Object, Selector, Object);
}

pub(crate) fn install(app: &AppHandle) -> io::Result<()> {
    let error = || io::Error::other("could not install the macOS Quit guard");
    APP.set(app.clone()).map_err(|_| error())?;

    // SAFETY: Tauri setup runs on the AppKit thread. Both messages return
    // Objective-C objects. Tao owns its delegate for the application lifetime.
    unsafe {
        let application = objc_msgSend(
            objc_getClass(c"NSApplication".as_ptr()),
            sel_registerName(c"sharedApplication".as_ptr()),
        );
        let delegate = objc_msgSend(application, sel_registerName(c"delegate".as_ptr()));
        let class = object_getClass(delegate);
        let selector = sel_registerName(c"applicationShouldTerminate:".as_ptr());
        // Tao does not supply this optional method. Do not override a future
        // delegate implementation. The signature returns NSUInteger on macOS.
        if class.is_null()
            || !class_getInstanceMethod(class, selector).is_null()
            || class_addMethod(class, selector, should_terminate, c"Q@:@".as_ptr()) as u8 == 0
        {
            return Err(error());
        }
        // Re-register the live delegate so AppKit sees its new optional method.
        let setter = sel_registerName(c"setDelegate:".as_ptr());
        let set_delegate = class_getMethodImplementation(object_getClass(application), setter);
        set_delegate(application, setter, std::ptr::null_mut());
        set_delegate(application, setter, delegate);
    }
    Ok(())
}

extern "C" fn should_terminate(_: Object, _: Selector, _: Object) -> usize {
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;

    if let Some(window) = APP.get().and_then(|app| app.get_webview_window("main")) {
        // A successful close of the last window exits through Tauri. A dirty
        // draft can veto the same close request as the title-bar close button.
        let _ = window.close();
        TERMINATE_CANCEL
    } else {
        TERMINATE_NOW
    }
}
