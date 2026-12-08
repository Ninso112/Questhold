// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.update

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** A GitHub release, as far as the updater needs it. */
@Serializable
data class Release(
    @SerialName("tag_name") val tag: String,
    val name: String? = null,
    val body: String? = null,
    val draft: Boolean = false,
    val prerelease: Boolean = false,
    val assets: List<Asset> = emptyList(),
)

@Serializable
data class Asset(
    val name: String,
    @SerialName("browser_download_url") val url: String,
    val size: Long = 0,
)

enum class UpdateChannel { Stable, Nightly }

/** A newer version than the installed one, with what is needed to install it safely. */
data class Update(
    val versionName: String,
    val versionCode: Int,
    val notes: String,
    val apk: Asset,
    val checksums: Asset,
)

private val SEMVER = Regex("""^v(\d+)\.(\d+)\.(\d+)$""")
private val NIGHTLY_CODE = Regex("""(?m)^versionCode:\s*(\d+)\s*$""")

private const val MAJOR = 100_000_000
private const val MINOR = 1_000_000
private const val PATCH = 1_000

/**
 * The versionCode of a release tag `vX.Y.Z`: X·10⁸ + Y·10⁶ + Z·10³. The last three digits stay free
 * for nightlies (tag's code + commits since the tag), so a nightly sorts after its release and before
 * the next one. The release workflow computes the same (see .github/workflows/release.yml).
 */
fun versionCode(tag: String): Int? =
    SEMVER.matchEntire(tag)?.destructured?.let { (major, minor, patch) ->
        major.toInt() * MAJOR + minor.toInt() * MINOR + patch.toInt() * PATCH
    }

/** The release's versionCode: from the tag for releases, from the notes for the nightly build. */
fun Release.versionCode(): Int? =
    if (tag == NIGHTLY_TAG) {
        body
            ?.let { NIGHTLY_CODE.find(it) }
            ?.groupValues
            ?.get(1)
            ?.toIntOrNull()
    } else {
        versionCode(tag)
    }

const val NIGHTLY_TAG = "nightly"

/** The update offered by [release], or null if it is not newer or cannot be verified. */
fun Release.updateFor(installedCode: Int): Update? {
    if (draft) return null
    val code = versionCode() ?: return null
    val apk = assets.firstOrNull { it.name.endsWith(".apk") } ?: return null
    // Without checksums the download cannot be verified: such a release is not offered.
    val checksums = assets.firstOrNull { it.name == "SHA256SUMS" } ?: return null
    if (code <= installedCode) return null
    val notes =
        body
            .orEmpty()
            .lines()
            .filterNot { NIGHTLY_CODE.matches(it) }
            .joinToString("\n")
            .trim()
    val versionName = if (tag == NIGHTLY_TAG) name?.removePrefix("Nightly ") ?: tag else tag.removePrefix("v")
    return Update(versionName, code, notes, apk, checksums)
}

/** The SHA-256 of [file] as listed in a SHA256SUMS file (`<hex>  <name>` per line). */
fun checksumOf(
    sums: String,
    file: String,
): String? =
    sums.lineSequence().firstNotNullOfOrNull { line ->
        val parts = line.trim().split(Regex("\\s+"), limit = 2)
        parts.takeIf { it.size == 2 && it[1].removePrefix("*") == file }?.get(0)?.lowercase()
    }
