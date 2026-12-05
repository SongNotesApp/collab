//! The Rust side of the collab Android app (C7). Dart (Flutter) holds no rules: it sends commands
//! and reads an [`api::Screen`] a few times a second, and turns [`api::Notice`]s into
//! notifications. All behaviour is collab-core's [`collab_core::driver::Driver`], on a network
//! runtime of its own ([`host`]).

mod host;

pub mod api;
mod frb_generated;
pub mod version;

/// The JavaVM context step. cpal's AAudio host reads the Android context through `ndk_context`,
/// and nothing in a Flutter app sets it. `MainActivity` calls this once with its Context, before
/// Dart loads the library and starts the driver.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_songnotes_collab_MainActivity_nativeInit(
    env: *mut jni_sys::JNIEnv,
    _class: jni_sys::jclass,
    context: jni_sys::jobject,
) {
    // SAFETY: the JVM passes a valid JNIEnv and a Context object; both the JavaVM and the global
    // reference stay alive for the process.
    unsafe {
        let mut vm: *mut jni_sys::JavaVM = std::ptr::null_mut();
        let get_vm = (**env).GetJavaVM.expect("GetJavaVM");
        get_vm(env, &mut vm);
        let new_global = (**env).NewGlobalRef.expect("NewGlobalRef");
        let ctx = new_global(env, context);
        ndk_context::initialize_android_context(vm.cast(), ctx.cast());
    }
}
