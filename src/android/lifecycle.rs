use jni::{JNIEnv, objects::JObject};
use ndk_sys::ANativeActivity;
use std::{ffi::c_void, sync::Mutex};

type Callback = unsafe extern "C" fn(*mut ANativeActivity);
struct Visibility {
    resume: Callback,
    pause: Callback,
    stop: Callback,
    pause_deferred: bool,
}
static STATE: Mutex<Option<Visibility>> = Mutex::new(None);

unsafe extern "C" {
    fn ANativeActivity_onCreate(activity: *mut ANativeActivity, saved: *mut c_void, size: usize);
}

// Android pauses a visible PiP activity. winit 0.30 stops dispatching window
// resizes on Pause, leaving the compositor with the old fullscreen EGL buffer.
// Defer only the native pause until Stop; Java's lifecycle is unmodified.
#[unsafe(no_mangle)]
unsafe extern "C" fn yt_native_on_create(
    activity: *mut ANativeActivity,
    saved: *mut c_void,
    size: usize,
) {
    unsafe {
        ANativeActivity_onCreate(activity, saved, size);
        let hooks = &mut *(*activity).callbacks;
        if let (Some(resume), Some(pause), Some(stop)) =
            (hooks.onResume, hooks.onPause, hooks.onStop)
        {
            *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Visibility {
                resume,
                pause,
                stop,
                pause_deferred: false,
            });
            hooks.onResume = Some(on_resume);
            hooks.onPause = Some(on_pause);
            hooks.onStop = Some(on_stop);
        }
    }
}

unsafe extern "C" fn on_pause(activity: *mut ANativeActivity) {
    let in_pip = unsafe {
        JNIEnv::from_raw((*activity).env.cast())
            .ok()
            .is_some_and(|mut env| {
                let object = JObject::from_raw((*activity).clazz.cast());
                let result = env
                    .call_method(&object, "visiblePip", "()Z", &[])
                    .and_then(|v| v.z());
                if result.is_err() {
                    let _ = env.exception_clear();
                }
                result.unwrap_or(false)
            })
    };
    let callback = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|s| {
            s.pause_deferred = in_pip;
            (!in_pip).then_some(s.pause)
        });
    if let Some(callback) = callback {
        unsafe { callback(activity) }
    }
}

unsafe extern "C" fn on_resume(activity: *mut ANativeActivity) {
    let callback = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|s| (!std::mem::take(&mut s.pause_deferred)).then_some(s.resume));
    if let Some(callback) = callback {
        unsafe { callback(activity) }
    }
}

unsafe extern "C" fn on_stop(activity: *mut ANativeActivity) {
    let callbacks = STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .map(|s| {
            (
                std::mem::take(&mut s.pause_deferred).then_some(s.pause),
                s.stop,
            )
        });
    if let Some((pause, stop)) = callbacks {
        unsafe {
            if let Some(pause) = pause {
                pause(activity);
            }
            stop(activity);
        }
    }
}
