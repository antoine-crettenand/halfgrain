use eframe::egui::Context;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::{CStr, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CONTEXT: OnceLock<Context> = OnceLock::new();

unsafe extern "C" {
    fn halfgrain_install_documents();
    fn halfgrain_configure_window(view: *mut std::ffi::c_void);
}

pub(super) fn configure_window(cc: &eframe::CreationContext<'_>) {
    if let Ok(handle) = cc.window_handle()
        && let RawWindowHandle::AppKit(view) = handle.as_raw()
    {
        unsafe { halfgrain_configure_window(view.ns_view.as_ptr()) }
    }
}

pub(super) fn install() {
    unsafe { halfgrain_install_documents() }
}

#[unsafe(no_mangle)]
extern "C" fn halfgrain_open_document(path: *const c_char) {
    if path.is_null() {
        return;
    }
    let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
    let file = PathBuf::from(OsStr::from_bytes(bytes));
    if let Ok(mut queue) = QUEUE.lock() {
        queue.push(file);
    }
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

pub(super) fn take(ctx: &Context) -> Vec<PathBuf> {
    CONTEXT.get_or_init(|| ctx.clone());
    std::mem::take(&mut *QUEUE.lock().unwrap())
}
