package com.nerf.transfer

import org.json.JSONObject

class NativeException(message: String) : Exception(message)

/**
 * Thin JNI boundary to the shared Rust core (`android/nerf-android`).
 * All networking and state live in Rust; Kotlin only renders JSON snapshots
 * and forwards user commands.
 */
object NativeCore {
    init {
        System.loadLibrary("nerf_android")
    }

    @JvmStatic
    external fun bootstrap(
        appDataDir: String,
        downloadDir: String,
        deviceName: String,
        store: KeystoreSecretStore,
    ): String

    @JvmStatic
    external fun invoke(method: String, argsJson: String): String

    private fun parse(envelopeJson: String): JSONObject {
        val envelope = JSONObject(envelopeJson)
        if (!envelope.optBoolean("ok", false)) {
            val error = envelope.optJSONObject("error")
            throw NativeException(
                error?.optString("message")?.takeIf { it.isNotBlank() }
                    ?: "Nerf couldn't complete that request.",
            )
        }
        return envelope
    }

    fun call(method: String, args: JSONObject = JSONObject()): JSONObject? {
        val envelope = parse(invoke(method, args.toString()))
        if (!envelope.has("value") || envelope.isNull("value")) return null
        val value = envelope.get("value")
        return when (value) {
            is JSONObject -> value
            JSONObject.NULL -> null
            else -> JSONObject().put("value", value)
        }
    }

    fun bootstrapPayload(
        appDataDir: String,
        downloadDir: String,
        deviceName: String,
        store: KeystoreSecretStore,
    ): JSONObject {
        val envelope = parse(bootstrap(appDataDir, downloadDir, deviceName, store))
        return envelope.getJSONObject("value")
    }
}
