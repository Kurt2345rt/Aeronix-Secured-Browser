//! Hands the blocking rules to WebKit, which compiles them and applies them itself. The Rust
//! bindings do not cover this part, so it calls the C functions directly.

use std::ffi::CString;
use std::path::Path;

use webkit2gtk::glib::translate::{from_glib_full, ToGlibPtr};
use webkit2gtk::{ffi, gio, glib, UserContentManager};

struct Job {
    manager: UserContentManager,
    done: Box<dyn FnOnce(Result<(), String>)>,
}

/// Compiles `rules` into `folder` and adds them to `manager`, then calls `done`.
pub fn install(manager: &UserContentManager, folder: &Path, rules: String, done: impl FnOnce(Result<(), String>) + 'static) {
    let Ok(folder) = CString::new(folder.to_string_lossy().as_bytes()) else {
        return done(Err("the data folder has an unusable name".into()));
    };
    let job = Box::new(Job { manager: manager.clone(), done: Box::new(done) });
    let rules = glib::Bytes::from_owned(rules.into_bytes());
    // SAFETY: every pointer passed in is valid for the call; WebKit keeps its own references, and
    // `saved` takes back the job box and the store exactly once.
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(folder.as_ptr());
        ffi::webkit_user_content_filter_store_save(
            store,
            c"aeronix".as_ptr(),
            rules.to_glib_none().0,
            std::ptr::null_mut(),
            Some(saved),
            Box::into_raw(job).cast(),
        );
    }
}

unsafe extern "C" fn saved(source: *mut glib::gobject_ffi::GObject, result: *mut gio::ffi::GAsyncResult, data: glib::ffi::gpointer) {
    let job = Box::from_raw(data.cast::<Job>());
    let mut error = std::ptr::null_mut();
    let filter = ffi::webkit_user_content_filter_store_save_finish(source.cast(), result, &mut error);
    let outcome = if filter.is_null() {
        if error.is_null() {
            Err("WebKit gave no reason".to_string())
        } else {
            let error: glib::Error = from_glib_full(error);
            Err(error.to_string())
        }
    } else {
        ffi::webkit_user_content_manager_add_filter(job.manager.to_glib_none().0, filter);
        ffi::webkit_user_content_filter_unref(filter);
        Ok(())
    };
    glib::gobject_ffi::g_object_unref(source);
    (job.done)(outcome);
}
