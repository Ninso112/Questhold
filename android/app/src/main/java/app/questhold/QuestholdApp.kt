// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import android.app.Application
import androidx.hilt.work.HiltWorkerFactory
import androidx.work.Configuration
import app.questhold.data.QuestRepository
import app.questhold.notify.createChannels
import app.questhold.notify.initFirebase
import app.questhold.ui.theme.AppTheme
import app.questhold.update.Updater
import app.questhold.widget.QuestWidget
import dagger.hilt.android.HiltAndroidApp
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import javax.inject.Inject

@HiltAndroidApp
class QuestholdApp :
    Application(),
    Configuration.Provider {
    @Inject lateinit var workerFactory: HiltWorkerFactory

    @Inject lateinit var updater: Updater

    @Inject lateinit var quests: QuestRepository

    override fun onCreate() {
        super.onCreate()
        initFirebase(this)
        createChannels(this)
        AppTheme.init(this)
        updater.schedule()
        // The widget shows the cache: redraw it whenever the open quests change.
        MainScope().launch { quests.open.distinctUntilChanged().collect { QuestWidget.refresh(this@QuestholdApp) } }
    }

    override val workManagerConfiguration: Configuration
        get() = Configuration.Builder().setWorkerFactory(workerFactory).build()
}
