// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.json
import app.questhold.update.Asset
import app.questhold.update.Release
import app.questhold.update.checksumOf
import app.questhold.update.updateFor
import app.questhold.update.versionCode
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.security.MessageDigest

private val assets =
    listOf(
        Asset("questhold-0.2.0.apk", "https://example.org/q.apk"),
        Asset("SHA256SUMS", "https://example.org/SHA256SUMS"),
    )

class ReleasesTest {
    @Test
    fun versionCodesSortReleasesAndNightlies() {
        assertEquals(1_000_000, versionCode("v0.1.0"))
        assertEquals(102_003_000, versionCode("v1.2.3"))
        assertNull(versionCode("nightly"))
        assertNull(versionCode("v1.2"))
        // A nightly after v0.1.0 (tag + commits) sorts between it and v0.1.1.
        assertTrue(versionCode("v0.1.0")!! < 1_000_017 && 1_000_017 < versionCode("v0.1.1")!!)
    }

    @Test
    fun offersOnlyNewerVerifiableReleases() {
        val release = Release("v0.2.0", "v0.2.0", "Fixes.", assets = assets)
        assertEquals("0.2.0", release.updateFor(1_000_000)?.versionName)
        assertNull("same version", release.updateFor(2_000_000))
        assertNull("no checksums", release.copy(assets = assets.take(1)).updateFor(1))
        assertNull(release.copy(draft = true).updateFor(1))

        val nightly =
            Release(
                "nightly",
                "Nightly 0.2.0-nightly+abc",
                "Latest build.\nversionCode: 2000005",
                prerelease = true,
                assets = assets,
            )
        val update = nightly.updateFor(2_000_000)
        assertEquals(2_000_005, update?.versionCode)
        assertEquals("Latest build.", update?.notes)
        assertNull(nightly.copy(body = "no code").updateFor(1))
    }

    @Test
    fun readsChecksums() {
        val sums = "ABC123  questhold.apk\nfff *installer.sh\n"
        assertEquals("abc123", checksumOf(sums, "questhold.apk"))
        assertEquals("fff", checksumOf(sums, "installer.sh"))
        assertNull(checksumOf(sums, "other"))
    }

    /**
     * Against the real nightly release on GitHub: it parses, carries SHA256SUMS, and a published
     * file matches its checksum. Runs with -Pquesthold.liveTest (the release workflow does).
     */
    @Test
    fun realNightlyReleaseIsVerifiable() {
        assumeTrue(System.getProperty("questhold.liveTest") == "true")
        val http = OkHttpClient()

        fun get(url: String) =
            http.newCall(Request.Builder().url(url).build()).execute().use {
                assertTrue("$url: HTTP ${it.code}", it.isSuccessful)
                it.body.bytes()
            }
        val repo = BuildConfig.UPDATE_REPO
        val release =
            json.decodeFromString<Release>(
                get("https://api.github.com/repos/$repo/releases/tags/nightly").decodeToString(),
            )
        val sums = get(release.assets.first { it.name == "SHA256SUMS" }.url).decodeToString()
        val file = release.assets.first { it.name == "installer.sh" }
        val actual = MessageDigest.getInstance("SHA-256").digest(get(file.url)).joinToString("") { "%02x".format(it) }
        assertEquals(checksumOf(sums, file.name), actual)
        release.assets.firstOrNull { it.name.endsWith(".apk") }?.let { apk ->
            assertNotNull("APK without checksum", checksumOf(sums, apk.name))
            assertNotNull("nightly without versionCode", release.updateFor(0))
        }
    }
}
