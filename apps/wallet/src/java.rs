//! Calling the app's own Kotlin (gen/android, package network.orien.wallet)
//! from Rust, on Android: the fingerprint prompt (Bio) and installing
//! updates (Updates). The classes are found through the app's own class
//! loader, as Rust threads don't see them otherwise.

use jni::objects::{JClass, JObject, JValue};
use jni::JNIEnv;

/// Runs `work` with the class named (such as "network.orien.wallet.Bio").
/// A Java exception is cleared and comes back as an error.
pub fn with<R>(class_name: &str, work: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<R>) -> Result<R, String> {
    let context = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(context.vm().cast()) }.map_err(|error| error.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|error| error.to_string())?;
    let outcome = (|| {
        let app = unsafe { JObject::from_raw(context.context().cast()) };
        let loader = env.call_method(&app, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string(class_name)?;
        let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])?.l()?;
        work(&mut env, &class.into())
    })();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    outcome.map_err(|error| error.to_string())
}
