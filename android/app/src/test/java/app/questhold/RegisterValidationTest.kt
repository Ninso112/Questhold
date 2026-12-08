// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.ui.onboarding.CodeKind
import app.questhold.ui.onboarding.Field
import app.questhold.ui.onboarding.RegisterForm
import app.questhold.ui.onboarding.validate
import org.junit.Assert.assertEquals
import org.junit.Test

class RegisterValidationTest {
    private val valid = RegisterForm("alice", "Alice", "correct horse", "", "CODE-1")

    @Test
    fun acceptsAValidForm() {
        assertEquals(emptySet<Field>(), validate(valid, CodeKind.Invite).keys)
        assertEquals(emptySet<Field>(), validate(valid.copy(code = ""), CodeKind.Optional).keys)
    }

    @Test
    fun flagsEachBrokenField() {
        val broken = RegisterForm("a b", " ", "short", "no-at-sign", "")
        assertEquals(Field.entries.toSet(), validate(broken, CodeKind.Setup).keys)
    }
}
