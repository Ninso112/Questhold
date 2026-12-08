// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.normalizeServerUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ServerUrlTest {
    private fun normalize(
        input: String,
        allowHttp: Boolean = false,
    ) = normalizeServerUrl(input, allowHttp)?.toString()

    @Test
    fun addsHttpsAndTrailingSlash() {
        assertEquals("https://quest.example.org/", normalize(" quest.example.org "))
        assertEquals("https://quest.example.org/sub/", normalize("https://quest.example.org/sub/api/v1/"))
        assertEquals("https://quest.example.org:8443/", normalize("quest.example.org:8443"))
    }

    @Test
    fun rejectsPlainHttpOutsideDebugAndGarbage() {
        assertNull(normalize("http://192.168.1.5:8080"))
        assertEquals("http://10.0.2.2:8080/", normalize("http://10.0.2.2:8080", allowHttp = true))
        assertNull(normalize(""))
        assertNull(normalize("not a host"))
    }
}
