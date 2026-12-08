mod lifecycle;
use anyhow::{Result, ensure};
use jni::{
    JavaVM,
    objects::{GlobalRef, JObject, JString, JValue},
};
use std::{path::PathBuf, sync::Mutex};

static ACTIVITY: Mutex<Option<GlobalRef>> = Mutex::new(None);
pub fn attach(app: &winit::platform::android::activity::AndroidApp) -> Result<()> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast())? };
    let env = vm.attach_current_thread()?;
    // AndroidApp owns this global reference. A separate GlobalRef covers calls on Tokio threads.
    let obj = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    *ACTIVITY.lock().unwrap_or_else(|e| e.into_inner()) = Some(env.new_global_ref(obj)?);
    Ok(())
}
pub fn detach() {
    ACTIVITY.lock().unwrap_or_else(|e| e.into_inner()).take();
}

/// NativeActivity owns the JNI reference for the entire android_main invocation.
pub fn call(op: &str, arg: &str) -> Result<String> {
    let ctx = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast())? };
    let mut env = vm.attach_current_thread()?;
    let activity = ACTIVITY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| anyhow::anyhow!("La actividad ya se cerró"))?;
    let result = env.with_local_frame(8, |env| -> Result<_> {
        let op = env.new_string(op)?;
        let arg = env.new_string(arg)?;
        let out = env
            .call_method(
                activity.as_obj(),
                "bridge",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&op), JValue::Object(&arg)],
            )?
            .l()?;
        let value: String = env.get_string(&JString::from(out))?.into();
        if let Some(msg) = value.strip_prefix("ERROR:") {
            anyhow::bail!("{msg}");
        }
        Ok(value)
    });
    if result.is_err() && env.exception_check()? {
        env.exception_clear()?;
    }
    result
}
pub fn path(key: &str) -> Result<PathBuf> {
    let value = call("path", key)?;
    ensure!(!value.is_empty(), "Android no informó el directorio {key}");
    Ok(value.into())
}
pub async fn document(action: &str) -> Result<Option<PathBuf>> {
    let action = action.to_owned();
    let path = tokio::task::spawn_blocking(move || call("document", &action)).await??;
    Ok((!path.is_empty()).then(|| path.into()))
}
