//! Android JNI bridge for Nerf's shared core.
//!
//! Kotlin owns the UI and the Android Keystore wrapper. This crate exposes a
//! tiny JSON envelope API and a `SecretStore` implementation that calls back
//! into the Kotlin `KeystoreSecretStore` for every secret operation, so the
//! long-lived Ed25519 identity never touches plaintext storage on Android.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::jstring;
use jni::{JNIEnv, JavaVM};
use nerf_core::{CoreError, CoreOptions, NerfCore, SecretStore, SecretStoreError, SettingsPatch};
use serde_json::{Value, json};

struct AndroidSecretStore {
    vm: JavaVM,
    store: GlobalRef,
}

impl AndroidSecretStore {
    fn new(env: &mut JNIEnv, store: JObject) -> Result<Self, SecretStoreError> {
        if store.is_null() {
            return Err(SecretStoreError::Unavailable);
        }
        let vm = env
            .get_java_vm()
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let store = env
            .new_global_ref(store)
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        Ok(Self { vm, store })
    }

    fn clear_exception(env: &mut JNIEnv) -> SecretStoreError {
        let _ = env.exception_clear();
        SecretStoreError::ProtectionFailed("Android Keystore operation failed".into())
    }
}

impl SecretStore for AndroidSecretStore {
    fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
        let mut env = self
            .vm
            .attach_current_thread()
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let label = env
            .new_string(label)
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let bytes = env
            .byte_array_from_slice(secret)
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let result = env.call_method(
            self.store.as_obj(),
            "store",
            "(Ljava/lang/String;[B)V",
            &[JValue::Object(&label), JValue::Object(&bytes)],
        );
        match result {
            Ok(_) if !env.exception_check().unwrap_or(false) => Ok(()),
            _ => Err(Self::clear_exception(&mut env)),
        }
    }

    fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let mut env = self
            .vm
            .attach_current_thread()
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let label = env
            .new_string(label)
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let result = match env.call_method(
            self.store.as_obj(),
            "load",
            "(Ljava/lang/String;)[B",
            &[JValue::Object(&label)],
        ) {
            Ok(value) => value,
            Err(_) => return Err(Self::clear_exception(&mut env)),
        };
        if env.exception_check().unwrap_or(false) {
            return Err(Self::clear_exception(&mut env));
        }
        let value = result
            .l()
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        if value.is_null() {
            return Ok(None);
        }
        let array = JByteArray::from(value);
        env.convert_byte_array(&array)
            .map(Some)
            .map_err(|_| Self::clear_exception(&mut env))
    }

    fn delete(&self, label: &str) -> Result<(), SecretStoreError> {
        let mut env = self
            .vm
            .attach_current_thread()
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let label = env
            .new_string(label)
            .map_err(|err| SecretStoreError::ProtectionFailed(err.to_string()))?;
        let result = env.call_method(
            self.store.as_obj(),
            "delete",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&label)],
        );
        match result {
            Ok(_) if !env.exception_check().unwrap_or(false) => Ok(()),
            _ => Err(Self::clear_exception(&mut env)),
        }
    }
}

struct AndroidApp {
    runtime: tokio::runtime::Runtime,
    core: Arc<NerfCore>,
}

static APP: Mutex<Option<Arc<AndroidApp>>> = Mutex::new(None);

fn error_code(err: &CoreError) -> &'static str {
    match err {
        CoreError::Validation(_) => "validation",
        CoreError::Settings(_) => "settings",
        CoreError::Identity(_) | CoreError::SecureStorage(_) => "identity",
        CoreError::Io { .. } => "io",
        CoreError::Network(_) => "network",
        CoreError::Task(_) => "internal",
    }
}

fn ok_envelope(value: Value) -> String {
    json!({ "ok": true, "value": value }).to_string()
}

fn err_envelope(code: &str, message: impl Into<String>) -> String {
    json!({ "ok": false, "error": { "code": code, "message": message.into() } }).to_string()
}

fn core_err(err: CoreError) -> String {
    err_envelope(error_code(&err), err.to_string())
}

fn current_app() -> Result<Arc<AndroidApp>, String> {
    APP.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .ok_or_else(|| {
            err_envelope(
                "not_initialized",
                "Nerf's core isn't initialized yet. Call bootstrap first.",
            )
        })
}

fn json_to<T: serde::de::DeserializeOwned>(method: &str, args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|err| {
        err_envelope(
            "validation",
            format!("Invalid arguments for {method}: {err}"),
        )
    })
}

fn required_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| err_envelope("validation", format!("Missing \"{key}\" argument.")))
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value)
        .map_err(|err| err_envelope("internal", format!("Couldn't encode the result: {err}")))
}

fn dispatch(app: &AndroidApp, method: &str, args: Value) -> Result<Value, String> {
    let core = &app.core;
    match method {
        "bootstrap" => to_json(app.runtime.block_on(core.bootstrap())),
        "snapshot" => to_json(core.engine_snapshot()),
        "settings" => to_json(app.runtime.block_on(core.settings())),
        "identity" => to_json(core.identity_summary()),
        "updateSettings" => {
            let patch: SettingsPatch = json_to(method, &args)?;
            to_json(
                app.runtime
                    .block_on(core.update_settings(patch))
                    .map_err(core_err)?,
            )
        }
        "sendFiles" => {
            let device_id = required_str(&args, "deviceId")?;
            let paths: Vec<String> = json_to(method, args.get("paths").unwrap_or(&Value::Null))?;
            to_json(
                app.runtime
                    .block_on(core.send_files(device_id, paths))
                    .map_err(core_err)?,
            )
        }
        "respondToRequest" => {
            let request_id = required_str(&args, "requestId")?;
            let accept = args.get("accept").and_then(Value::as_bool).unwrap_or(false);
            core.respond_to_request(&request_id, accept)
                .map_err(core_err)?;
            Ok(Value::Null)
        }
        "cancelTransfer" => {
            let id = required_str(&args, "transferId")?;
            core.cancel_transfer(&id).map_err(core_err)?;
            Ok(Value::Null)
        }
        "pauseTransfer" => {
            let id = required_str(&args, "transferId")?;
            core.pause_transfer(&id).map_err(core_err)?;
            Ok(Value::Null)
        }
        "resumeTransfer" => {
            let id = required_str(&args, "transferId")?;
            core.resume_transfer(&id).map_err(core_err)?;
            Ok(Value::Null)
        }
        "retryTransfer" => {
            let id = required_str(&args, "transferId")?;
            to_json(
                app.runtime
                    .block_on(core.retry_transfer(&id))
                    .map_err(core_err)?,
            )
        }
        "discardPartial" => {
            let id = required_str(&args, "transferId")?;
            app.runtime
                .block_on(core.discard_partial(&id))
                .map_err(core_err)?;
            Ok(Value::Null)
        }
        "createPairingInvite" => to_json(
            app.runtime
                .block_on(core.create_pairing_invite())
                .map_err(core_err)?,
        ),
        "cancelPairingInvite" => {
            core.cancel_pairing_invite().map_err(core_err)?;
            Ok(Value::Null)
        }
        "pairWithDevice" => {
            let device_id = required_str(&args, "deviceId")?;
            let code = required_str(&args, "code")?;
            to_json(
                app.runtime
                    .block_on(core.pair_with_device(&device_id, &code))
                    .map_err(core_err)?,
            )
        }
        "removeTrustedDevice" => {
            let device_id = required_str(&args, "deviceId")?;
            app.runtime
                .block_on(core.remove_trusted_device(&device_id))
                .map_err(core_err)?;
            Ok(Value::Null)
        }
        "createInternetInvite" => {
            let paths: Vec<String> = json_to(method, args.get("paths").unwrap_or(&Value::Null))?;
            to_json(
                app.runtime
                    .block_on(core.create_internet_invite(paths))
                    .map_err(core_err)?,
            )
        }
        "createInternetResumeInvite" => {
            let id = required_str(&args, "transferId")?;
            to_json(
                app.runtime
                    .block_on(core.create_internet_resume_invite(&id))
                    .map_err(core_err)?,
            )
        }
        "acceptInternetInvite" => {
            let code = required_str(&args, "code")?;
            to_json(
                app.runtime
                    .block_on(core.accept_internet_invite(code))
                    .map_err(core_err)?,
            )
        }
        "completeInternetInvite" => {
            let code = required_str(&args, "responseCode")?;
            to_json(
                app.runtime
                    .block_on(core.complete_internet_invite(code))
                    .map_err(core_err)?,
            )
        }
        "cancelInternetInvite" => {
            core.cancel_internet_invite().map_err(core_err)?;
            Ok(Value::Null)
        }
        other => Err(err_envelope(
            "validation",
            format!("Unknown method \"{other}\"."),
        )),
    }
}

fn java_string(env: &mut JNIEnv, input: &JString) -> Result<String, String> {
    env.get_string(input).map(Into::into).map_err(|err| {
        err_envelope(
            "internal",
            format!("Couldn't read a string argument: {err}"),
        )
    })
}

fn respond(env: &mut JNIEnv, payload: String) -> jstring {
    match env.new_string(payload) {
        Ok(value) => value.into_raw(),
        Err(_) => {
            let _ = env.exception_clear();
            env.new_string(err_envelope("internal", "Couldn't encode the response."))
                .map(|value| value.into_raw())
                .unwrap_or(std::ptr::null_mut())
        }
    }
}

/// Initializes (or returns) the process-wide core using the supplied app data
/// directory, download folder, device name, and Kotlin Keystore store.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_nerf_transfer_NativeCore_bootstrap(
    mut env: JNIEnv,
    _class: JClass,
    app_data_dir: JString,
    download_dir: JString,
    device_name: JString,
    secret_store: JObject,
) -> jstring {
    let result = (|| -> Result<Value, String> {
        if let Ok(existing) = current_app() {
            return to_json(existing.runtime.block_on(existing.core.bootstrap()));
        }
        let app_data_dir = PathBuf::from(java_string(&mut env, &app_data_dir)?);
        let download_dir = PathBuf::from(java_string(&mut env, &download_dir)?);
        let device_name = java_string(&mut env, &device_name)?;
        let store = AndroidSecretStore::new(&mut env, secret_store).map_err(|err| {
            err_envelope("identity", format!("Secure storage is unavailable: {err}"))
        })?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .map_err(|err| {
                err_envelope(
                    "internal",
                    format!("Couldn't start the core runtime: {err}"),
                )
            })?;
        let options = CoreOptions {
            app_data_dir,
            default_download_dir: download_dir,
            default_device_name: device_name,
        };
        let core = runtime
            .block_on(NerfCore::initialize_with_store(options, Arc::new(store)))
            .map_err(|err| {
                err_envelope(
                    error_code(&err),
                    format!("Nerf's core couldn't start: {err}"),
                )
            })?;
        let core = Arc::new(core);
        let payload = runtime.block_on(core.bootstrap());
        *APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(Arc::new(AndroidApp { runtime, core }));
        to_json(payload)
    })();
    match result {
        Ok(value) => respond(&mut env, ok_envelope(value)),
        Err(envelope) => respond(&mut env, envelope),
    }
}

/// Dispatches a core method. `args_json` must be a JSON object; the result is a
/// JSON envelope `{ "ok": true, "value": ... }` or `{ "ok": false, "error": ... }`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_nerf_transfer_NativeCore_invoke(
    mut env: JNIEnv,
    _class: JClass,
    method: JString,
    args_json: JString,
) -> jstring {
    let result = (|| -> Result<Value, String> {
        let method = java_string(&mut env, &method)?;
        let raw_args = java_string(&mut env, &args_json)?;
        let args: Value = serde_json::from_str(if raw_args.trim().is_empty() {
            "{}"
        } else {
            &raw_args
        })
        .map_err(|err| err_envelope("validation", format!("Invalid arguments JSON: {err}")))?;
        if method == "shutdown" {
            let taken = APP
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some(app) = taken {
                app.runtime.block_on(app.core.shutdown());
            }
            return Ok(Value::Null);
        }
        let app = current_app()?;
        dispatch(&app, &method, args)
    })();
    match result {
        Ok(value) => respond(&mut env, ok_envelope(value)),
        Err(envelope) => respond(&mut env, envelope),
    }
}
