// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ApplicationProvider
import androidx.work.testing.WorkManagerTestInitHelper
import app.questhold.data.ServerStore
import app.questhold.data.Session
import app.questhold.data.StorageModule
import app.questhold.data.TokenStore
import app.questhold.notify.PushModule
import app.questhold.notify.PushTokens
import com.github.takahirom.roborazzi.captureRoboImage
import dagger.hilt.android.testing.BindValue
import dagger.hilt.android.testing.HiltAndroidRule
import dagger.hilt.android.testing.HiltAndroidTest
import dagger.hilt.android.testing.HiltTestApplication
import dagger.hilt.android.testing.UninstallModules
import kotlinx.coroutines.flow.MutableStateFlow
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.time.LocalDate

/**
 * The README screenshots: the real app on Robolectric, signed in to a fake server with a sample
 * household. Recorded with `./gradlew testDebugUnitTest --tests '*ScreenshotTest*' -Pquesthold.screenshots`;
 * not part of the normal test run. API 30 keeps dynamic color off, so the pictures show Questhold's own palette.
 */
@HiltAndroidTest
@UninstallModules(StorageModule::class, PushModule::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(application = HiltTestApplication::class, sdk = [30], qualifiers = "w393dp-h852dp-xhdpi")
class ScreenshotTest {
    @get:Rule(order = 0)
    val hilt = HiltAndroidRule(this)

    @get:Rule(order = 1)
    val compose = createAndroidComposeRule<MainActivity>()

    private val server = MockWebServer()

    @BindValue @JvmField
    val serverStore: ServerStore = FakeServerStore()

    @BindValue @JvmField
    val tokenStore: TokenStore = FakeTokenStore()

    @BindValue @JvmField
    val push: PushTokens = PushTokens { null }

    @Before
    fun setUp() {
        WorkManagerTestInitHelper.initializeTestWorkManager(ApplicationProvider.getApplicationContext())
        server.dispatcher = SampleHousehold
        server.start()
        (serverStore.url as MutableStateFlow).value = server.url("/").toString()
        (tokenStore.session as MutableStateFlow).value = Session("access", "refresh", MARA, "Mara")
    }

    @After
    fun tearDown() {
        server.close()
        SampleHousehold.features = ""
    }

    @Test
    fun light() = screens("light")

    @Test
    @Config(qualifiers = "+night")
    fun dark() = screens("dark")

    private fun screens(theme: String) {
        fun capture(name: String) {
            compose.waitForIdle()
            compose.onRoot().captureRoboImage("../../docs/screenshots/$name-$theme.png")
        }
        // The party (assignee names) arrives after the quests.
        compose.waitUntil(TIMEOUT) { compose.onAllNodesWithTextExists("· Jonas") }
        capture("quests")
        compose.onNodeWithText("The Siege of Mount Dishpile").performClick()
        compose.waitUntil(TIMEOUT) { compose.onAllNodesWithTextExists("Complete quest") }
        capture("quest")
        compose.activityRule.scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
        listOf("Party" to "feed", "Chronicle" to "chronicle", "Hero" to "hero").forEach { (tab, name) ->
            compose.onNodeWithText(tab).performClick()
            // Until the pull-to-refresh indicator is gone.
            compose.waitUntil(TIMEOUT) {
                compose
                    .onAllNodes(
                        hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate),
                    ).fetchSemanticsNodes()
                    .isEmpty()
            }
            capture(name)
        }
    }

    /** A party on the `simple` profile: no game systems beyond quests, XP and stories, and their switches. */
    @Test
    fun simple() {
        SampleHousehold.features = SIMPLE

        fun capture(name: String) {
            compose.waitForIdle()
            compose.onRoot().captureRoboImage("../../docs/screenshots/$name-light.png")
        }
        compose.waitUntil(TIMEOUT) { compose.onAllNodesWithTextExists("· Jonas") }
        capture("simple-quests")
        compose.onNodeWithText("Hero").performClick()
        compose.waitUntil(TIMEOUT) { compose.onAllNodesWithTextExists("Game systems") }
        capture("simple-hero")
        compose.onNodeWithText("Game systems").performScrollTo().performClick()
        compose.waitUntil(TIMEOUT) { compose.onAllNodesWithTextExists("Shopping") }
        capture("features")
    }

    private fun androidx.compose.ui.test.junit4.AndroidComposeTestRule<*, *>.onAllNodesWithTextExists(text: String) =
        onAllNodes(
            androidx.compose.ui.test
                .hasText(text, substring = true),
        ).fetchSemanticsNodes().isNotEmpty()

    private companion object {
        const val TIMEOUT = 10_000L
        val SIMPLE =
            listOf(
                "gold",
                "boss",
                "curses",
                "swaps",
                "drops",
                "pets",
                "perks",
                "duels",
                "adventure",
                "rooms",
                "shopping",
                "achievements",
                "portraits",
                "chronicle",
            ).joinToString(",", ""","features":{""", "}") { "\"$it\":false" }
    }
}

private const val MARA = "u-mara"
private const val JONAS = "u-jonas"
private const val LENA = "u-lena"

/** A household of three with a few quests, a feed and last night's chronicle. */
private object SampleHousehold : Dispatcher() {
    private val today = LocalDate.now()

    /** Extra JSON for the party, e.g. its game systems; all on without it. */
    var features = ""

    override fun dispatch(request: RecordedRequest): MockResponse {
        val url = request.url
        return when (url.encodedPath) {
            "/api/v1/meta" ->
                json(
                    """{"api_version":"1","min_app_version_code":1,"registration":"invite","setup_required":false,
                    "unlocks":{"epithet_level":5,"quest_style_level":12,"free_shield_level":10},
                    "prices":{"shield":150,"max_shields":3,"pet_food":30}}""",
                )
            "/api/v1/me" ->
                json(
                    member(MARA, "mara", "Mara", 7, "fox", "adventurer", 1_240, 1_100, 1_450, "admin", me = true),
                )
            "/api/v1/party" ->
                json(
                    """{"id":"p1","name":"The Dustbusters","time_zone":"Europe/Berlin",
                    "chronicle":{"time":"21:00","when_empty":"short"},"members":[
                    ${member(MARA, "mara", "Mara", 7, "fox", "adventurer", 1_240, 1_100, 1_450, "admin")},
                    ${member(JONAS, "jonas", "Jonas", 5, "owl", "squire", 780, 700, 950, "member")},
                    ${member(LENA, "lena", "Lena", 3, null, "apprentice", 310, 250, 450, "member")}]$features}""",
                )
            "/api/v1/quests" ->
                json(
                    if (url.queryParameter("status") ==
                        "completed"
                    ) {
                        page(completed())
                    } else {
                        page(open())
                    },
                )
            "/api/v1/feed" -> json(page(feed()))
            "/api/v1/party/chronicles" -> json(page(listOf(chronicle())))
            "/api/v1/styles" ->
                json(
                    """{"items":[{"id":"fantasy","name":"Classic fantasy","description":"Knights and dragons."}]}""",
                )
            "/api/v1/party/style" ->
                json(
                    """{"preset_id":"fantasy","custom_instructions":null,"custom_mode":null,"inherited":true}""",
                )
            else ->
                if (url.encodedPath.startsWith("/api/v1/quests/")) {
                    val id = url.pathSegments.last()
                    json(open().first { it.startsWith("""{"id":"$id"""") })
                } else {
                    json("""{"error":{"code":"not_found","message":"not found"}}""", 404)
                }
        }
    }

    private fun member(
        id: String,
        username: String,
        name: String,
        level: Int,
        avatar: String?,
        title: String,
        xp: Int,
        start: Int,
        next: Int,
        role: String,
        me: Boolean = false,
    ) = """{"user_id":"$id","username":"$username","display_name":"$name","level":$level,
        "avatar_icon":${avatar?.let { "\"$it\"" }},"title_key":"$title","xp":$xp,"level_xp_start":$start,
        "level_xp_next":$next,"party_role":"$role"${if (me) ""","locale":"en","party_id":"p1"""" else ""}}"""

    private fun page(items: List<String>) = """{"items":[${items.joinToString(",")}],"next_cursor":null}"""

    @Suppress("LongParameterList")
    private fun quest(
        id: String,
        chore: String,
        title: String,
        story: String,
        difficulty: String,
        xp: Int,
        assignee: String?,
        due: LocalDate?,
        streak: Int? = null,
        completedBy: String? = null,
    ) = """{"id":"$id","title":"$chore","description":null,"difficulty":"$difficulty","xp_reward":$xp,
        "assignee_id":${assignee?.let { "\"$it\"" }},"accepted_by":null,"due_date":${due?.let { "\"$it\"" }},
        "due_time":null,"due_at":null,"status":"${if (completedBy == null) "open" else "completed"}",
        "story_status":"ready","story":{"title":"$title","text":"$story","completion_text":null},
        "recurrence":${streak?.let { """{"rrule":"FREQ=DAILY","streak":$it,"best_streak":$it}""" }},
        "completion":${completedBy?.let {
        """{"quest_id":"$id","completed_by":"$it","completed_at":"${today}T08:12:00Z","awards":[]}"""
    }},"created_by":"$MARA"}"""

    private fun open() =
        listOf(
            quest(
                "q1",
                "Do the dishes",
                "The Siege of Mount Dishpile",
                "A tower of plates has risen in the kitchen, crowned by a pan no hero dared to touch. " +
                    "Arm yourself with sponge and suds and reclaim the sink before the forks unionize.",
                "medium",
                40,
                MARA,
                today,
                streak = 6,
            ),
            quest(
                "q2",
                "Laundry",
                "The Whispering Hamper",
                "Something stirs in the hamper. It smells of last week and wants to be sorted by colour.",
                "hard",
                70,
                null,
                today.plusDays(1),
            ),
            quest(
                "q3",
                "Feed the cat",
                "Tribute for the Ever-Hungry Beast",
                "The beast circles its empty bowl and stares into your soul. Offer tribute, quickly.",
                "trivial",
                10,
                JONAS,
                today,
                streak = 12,
            ),
            quest(
                "q4",
                "Take out the bins",
                "Expedition to the Bin Frontier",
                "Haul the overflowing bins to the edge of the realm before the collectors' cart rolls by.",
                "easy",
                20,
                LENA,
                today.plusDays(2),
            ),
        )

    private fun completed() =
        listOf(
            quest(
                "q5",
                "Water the plants",
                "Rain Dance for the Green Folk",
                "The plants are saved.",
                "easy",
                20,
                JONAS,
                today,
                completedBy = JONAS,
            ),
        )

    private fun feed() =
        listOf(
            """{"id":"a1","type":"quest_completed","actor_id":"$JONAS","quest_id":"q5","created_at":"${today}T08:12:00Z",
            "data":{"story_title":"Rain Dance for the Green Folk","xp":20,"helper_ids":["$LENA"],"streak":4}}""",
            """{"id":"a2","type":"level_up","actor_id":"$MARA","quest_id":null,"created_at":"${today.minusDays(
                1,
            )}T19:40:00Z",
            "data":{"level":7,"title_key":"adventurer"}}""",
            """{"id":"a3","type":"quest_created","actor_id":"$MARA","quest_id":"q2","created_at":"${today.minusDays(
                1,
            )}T18:02:00Z",
            "data":{"story_title":"The Whispering Hamper"}}""",
            """{"id":"a4","type":"member_joined","actor_id":"$LENA","quest_id":null,"created_at":"${today.minusDays(
                3,
            )}T16:30:00Z",
            "data":{}}""",
        )

    private fun chronicle(): String {
        val text =
            listOf(
                "As the sun sank behind the laundry rack, the Dustbusters gathered for a day of deeds. " +
                    "Mara stormed Mount Dishpile and returned victorious, her sponge raised high, " +
                    "and was named Adventurer before supper.",
                "Jonas, ever loyal, paid tribute to the Ever-Hungry Beast for the eleventh day in a row, " +
                    "while young Lena joined the party and was promptly handed the bins. " +
                    "Tomorrow, the Whispering Hamper awaits.",
            ).joinToString("""\n\n""")
        val day = today.minusDays(1)
        return """{"day":"$day","text":"$text"}"""
    }
}
