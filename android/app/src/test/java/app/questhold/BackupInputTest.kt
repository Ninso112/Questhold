// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.ui.profile.backupInput
import org.junit.Assert.assertEquals
import org.junit.Test

class BackupInputTest {
    private val url = "https://cloud.example.org/dav/"

    @Test
    fun keepsOrClearsThePassword() {
        assertEquals(null, backupInput(true, url, "me", "", false, "7").second?.password)
        assertEquals("", backupInput(true, url, "me", "", true, "7").second?.password)
        assertEquals("pw", backupInput(true, url, "me", "pw", false, "7").second?.password)
    }

    @Test
    fun rejectsBrokenInput() {
        assertEquals(R.string.backup_keep_invalid, backupInput(false, "", "", "", false, "0").first)
        assertEquals(R.string.backup_url_missing, backupInput(true, " ", "", "", false, "7").first)
        assertEquals(R.string.backup_url_invalid, backupInput(false, "ftp://x", "", "", false, "7").first)
        assertEquals(null, backupInput(false, "", "", "", false, "7").second?.url)
    }
}
