//! Hands the blocking rules to WebKit, which compiles them and applies them itself. The Rust
//! bindings do not cover this part, so it calls the C functions directly.

use std::ffi::CString;
use std::path::Path;

use webkit2gtk::glib::translate::{from_glib_full, ToGlibPtr};
use webkit2gtk::{ffi, gio, glib, UserContentManager};

/// The compiled rules, kept for as long as the browser runs.
pub struct Filter(*mut ffi::WebKitUserContentFilter);

impl Filter {
    /// Turns the rules on for one page.
    pub fn apply(&self, manager: &UserContentManager) {
        // SAFETY: the filter is alive as long as `self`, and the manager takes its own reference.
        unsafe { ffi::webkit_user_content_manager_add_filter(manager.to_glib_none().0, self.0) }
    }
}

impl Drop for Filter {
    fn drop(&mut self) {
        // SAFETY: this is the one reference `compile` handed to us.
        unsafe { ffi::webkit_user_content_filter_unref(self.0) }
    }
}

type Done = Box<dyn FnOnce(Result<Filter, String>)>;

/// Compiles `rules` into `folder` under `name`, then calls `done`.
pub fn compile(folder: &Path, name: &str, rules: String, done: impl FnOnce(Result<Filter, String>) + 'static) {
    let (Ok(folder), Ok(name)) = (CString::new(folder.to_string_lossy().as_bytes()), CString::new(name)) else {
        return done(Err("the data folder has an unusable name".into()));
    };
    let job: Box<Done> = Box::new(Box::new(done));
    let rules = glib::Bytes::from_owned(rules.into_bytes());
    // SAFETY: every pointer passed in is valid for the call; WebKit keeps its own references, and
    // `saved` takes back the job box and the store exactly once.
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(folder.as_ptr());
        ffi::webkit_user_content_filter_store_save(
            store,
            name.as_ptr(),
            rules.to_glib_none().0,
            std::ptr::null_mut(),
            Some(saved),
            Box::into_raw(job).cast(),
        );
    }
}

unsafe extern "C" fn saved(source: *mut glib::gobject_ffi::GObject, result: *mut gio::ffi::GAsyncResult, data: glib::ffi::gpointer) {
    let done = Box::from_raw(data.cast::<Done>());
    let mut error = std::ptr::null_mut();
    let filter = ffi::webkit_user_content_filter_store_save_finish(source.cast(), result, &mut error);
    let outcome = if !filter.is_null() {
        Ok(Filter(filter))
    } else if error.is_null() {
        Err("WebKit gave no reason".to_string())
    } else {
        let error: glib::Error = from_glib_full(error);
        Err(error.to_string())
    };
    glib::gobject_ffi::g_object_unref(source);
    (*done)(outcome);
}
