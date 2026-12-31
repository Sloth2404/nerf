package com.nerf.transfer

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Instrumented tests for the real JNI bridge on an Android device/emulator.
 * Exercises the Rust core, JSON envelopes, settings persistence, Android
 * Keystore secret storage, and a real loopback-free validation error path.
 */
@RunWith(AndroidJUnit4::class)
class NativeCoreTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val store = KeystoreSecretStore(context)

    @Test
    fun bootstrapPersistsIdentityViaKeystoreAndAppliesSettings() {
        val dataDir = File(context.filesDir, "nerf-instrumented").apply { deleteRecursively(); mkdirs() }
        val downloadDir = File(context.cacheDir, "nerf-instrumented-downloads").apply { deleteRecursively(); mkdirs() }

        // Start from a clean identity in the Keystore-backed store.
        store.delete("device-identity")

        NativeCore.call("shutdown")
        val first = NativeCore.bootstrapPayload(
            dataDir.absolutePath,
            downloadDir.absolutePath,
            "Android Test Device",
            store,
        )
        val identity = first.getJSONObject("identity")
        assertTrue(identity.getString("deviceId").length >= 32)
        assertTrue(identity.getString("fingerprint").contains(" "))
        assertEquals("Android Test Device", first.getJSONObject("settings").getString("deviceName"))
        assertEquals(6, first.getJSONObject("app").getInt("stage"))
        assertEquals("Updates & Android", first.getJSONObject("app").getString("stageName"))

        val snapshot = NativeCore.call("snapshot")
        assertNotNull(snapshot)
        assertNotNull(snapshot!!.optJSONArray("devices"))
        assertTrue(snapshot.getBoolean("discoveryEnabled"))
        assertTrue(snapshot.getInt("listenPort") >= 47474)

        // Settings persist through the shared core and are visible in snapshots.
        val updated = NativeCore.call(
            "updateSettings",
            JSONObject().put("deviceName", "Android Renamed"),
        )
        assertEquals("Android Renamed", updated!!.getString("deviceName"))
        assertEquals("Android Renamed", NativeCore.call("settings")!!.getString("deviceName"))

        // Invalid inputs produce structured validation errors instead of crashing.
        try {
            NativeCore.call("sendFiles", JSONObject().put("deviceId", "missing").put("paths", JSONArray()))
            fail("sendFiles to an unknown device must fail")
        } catch (expected: NativeException) {
            assertTrue(expected.message!!.isNotBlank())
        }
        try {
            NativeCore.call("acceptInternetInvite", JSONObject().put("code", "not-a-valid-code"))
            fail("invalid internet invitation must fail")
        } catch (expected: NativeException) {
            assertTrue(expected.message!!.contains("connection code", ignoreCase = true) || expected.message!!.contains("Look", ignoreCase = true))
        }

        // Simulate process restart: shutdown core, bootstrap again with the same
        // Keystore store + data directory. Identity must be identical and the
        // renamed device name must persist from config.json.
        NativeCore.call("shutdown")
        val second = NativeCore.bootstrapPayload(
            dataDir.absolutePath,
            downloadDir.absolutePath,
            "Ignored Default",
            store,
        )
        assertEquals(identity.getString("deviceId"), second.getJSONObject("identity").getString("deviceId"))
        assertEquals("Android Renamed", second.getJSONObject("settings").getString("deviceName"))
        assertFalse(second.getJSONObject("identity").getString("publicKey").isBlank())

        NativeCore.call("shutdown")
        dataDir.deleteRecursively()
        downloadDir.deleteRecursively()
    }

    private fun httpJson(url: String, method: String, body: JSONObject? = null): JSONObject {
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.requestMethod = method
        connection.connectTimeout = 5000
        connection.readTimeout = 45000
        if (body != null) {
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.outputStream.use { it.write(body.toString().toByteArray()) }
        }
        val stream = if (connection.responseCode in 200..299) connection.inputStream else connection.errorStream
        return JSONObject(stream?.bufferedReader()?.use { it.readText() } ?: "{}")
    }

    private fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    /**
     * Real Android (emulator) -> Windows (release lan_peer) transfer over the
     * internet P2P code exchange and direct QUIC. The host-side bridge
     * (`artifacts/e2e/android-host-bridge.js`) runs the Windows peer and
     * auto-accepts the incoming request. Skipped when the bridge isn't running.
     */
    @Test
    fun sendsFileToWindowsPeerOverInternetInvitation() {
        val base = "http://10.0.2.2:8788"
        val reachable = try {
            httpJson("$base/result", "GET")
            true
        } catch (_: Exception) {
            false
        }
        org.junit.Assume.assumeTrue("Windows host bridge not running on 10.0.2.2:8788", reachable)

        val dataDir = File(context.filesDir, "nerf-internet-test").apply { deleteRecursively(); mkdirs() }
        val downloadDir = File(context.cacheDir, "nerf-internet-dl").apply { deleteRecursively(); mkdirs() }
        NativeCore.call("shutdown")
        store.delete("device-identity")
        NativeCore.bootstrapPayload(
            dataDir.absolutePath,
            downloadDir.absolutePath,
            "Android Test Device",
            store,
        )
        val payload = ByteArray(2 * 1024 * 1024) { index -> ((index * 31 + 7) % 251).toByte() }
        val source = File(context.cacheDir, "nerf-android-out.bin").apply { writeBytes(payload) }
        val expectedSha = hex(MessageDigest.getInstance("SHA-256").digest(payload))

        val invite = NativeCore.call(
            "createInternetInvite",
            JSONObject().put("paths", JSONArray().put(source.absolutePath)),
        )!!
        val inviteCode = invite.getString("code")
        assertTrue(inviteCode.startsWith("NERF4-INVITE-1."))

        val accepted = httpJson("$base/accept", "POST", JSONObject().put("code", inviteCode))
        val responseCode = accepted.getString("responseCode")
        assertTrue(responseCode.startsWith("NERF4-RESPONSE-1."))

        val started = NativeCore.call(
            "completeInternetInvite",
            JSONObject().put("responseCode", responseCode),
        )!!
        val transferId = started.getString("id")

        var finalStatus = ""
        var finalMessage = ""
        val deadline = System.currentTimeMillis() + 40_000
        while (System.currentTimeMillis() < deadline) {
            val snapshot = NativeCore.call("snapshot")!!
            val transfers = snapshot.optJSONArray("transfers") ?: JSONArray()
            for (index in 0 until transfers.length()) {
                val row = transfers.getJSONObject(index)
                if (row.optString("id") == transferId) {
                    finalStatus = row.optString("status")
                    finalMessage = row.optString("message")
                    if (finalStatus == "completed" || finalStatus == "failed" || finalStatus == "canceled") break
                }
            }
            if (finalStatus == "completed" || finalStatus == "failed" || finalStatus == "canceled") break
            Thread.sleep(400)
        }
        assertEquals("transfer failed: $finalMessage", "completed", finalStatus)

        // The Windows host must confirm completion and the byte-identical file.
        var hostResult = JSONObject()
        val hostDeadline = System.currentTimeMillis() + 10_000
        while (System.currentTimeMillis() < hostDeadline) {
            hostResult = httpJson("$base/result", "GET")
            if (hostResult.optBoolean("completed", false)) break
            Thread.sleep(300)
        }
        assertTrue("Windows host did not complete the transfer: $hostResult", hostResult.optBoolean("completed", false))
        val files = hostResult.getJSONArray("files")
        assertEquals(1, files.length())
        assertEquals(source.name, files.getJSONObject(0).getString("name"))
        assertEquals(expectedSha, files.getJSONObject(0).getString("sha256"))

        NativeCore.call("shutdown")
        dataDir.deleteRecursively()
        downloadDir.deleteRecursively()
        source.delete()
    }
}
