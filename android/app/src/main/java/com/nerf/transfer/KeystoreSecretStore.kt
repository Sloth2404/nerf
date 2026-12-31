package com.nerf.transfer

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android Keystore-backed [SecretStore] for the Rust core.
 *
 * A non-exportable AES-256-GCM key lives in AndroidKeyStore; each secret
 * payload (for Nerf, the device identity) is encrypted with a fresh 12-byte IV
 * and only the IV + ciphertext is kept in private SharedPreferences. Rust
 * invokes [store], [load] and [delete] through JNI.
 */
class KeystoreSecretStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences("nerf_secure", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (keyStore.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    @Suppress("unused") // Called from Rust via JNI.
    fun store(label: String, data: ByteArray) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val ciphertext = cipher.doFinal(data)
        val combined = cipher.iv + ciphertext
        prefs.edit()
            .putString(label, Base64.encodeToString(combined, Base64.NO_WRAP))
            .commit()
    }

    @Suppress("unused") // Called from Rust via JNI.
    fun load(label: String): ByteArray? {
        val encoded = prefs.getString(label, null) ?: return null
        val combined = Base64.decode(encoded, Base64.NO_WRAP)
        require(combined.size > IV_BYTES) { "Stored secret is damaged." }
        val iv = combined.copyOfRange(0, IV_BYTES)
        val ciphertext = combined.copyOfRange(IV_BYTES, combined.size)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
        return cipher.doFinal(ciphertext)
    }

    @Suppress("unused") // Called from Rust via JNI.
    fun delete(label: String) {
        prefs.edit().remove(label).commit()
    }

    private companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "nerf.identity.master"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val TAG_BITS = 128
    }
}
