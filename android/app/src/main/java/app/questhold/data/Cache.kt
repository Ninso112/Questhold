// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Transaction
import androidx.room.Upsert
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.flow.Flow
import javax.inject.Singleton

/** A cached quest as the server sent it; [sortKey] orders open quests by due date, done ones by date. */
@Entity(tableName = "quests")
data class QuestEntity(
    @PrimaryKey val id: String,
    val status: String,
    val sortKey: String,
    val json: String,
)

/** Other cached responses (profile, party, feed, chronicles) as JSON by key. */
@Entity(tableName = "entries")
data class CacheEntry(
    @PrimaryKey val key: String,
    val json: String,
)

/** A quest completed while offline, waiting to be sent. */
@Entity(tableName = "pending_completions")
data class PendingCompletion(
    @PrimaryKey val questId: String,
    val helperIds: String,
)

@Suppress("TooManyFunctions") // one DAO for the whole cache
@Dao
interface CacheDao {
    @Query("SELECT * FROM quests WHERE status = 'open' ORDER BY sortKey, id")
    fun openQuests(): Flow<List<QuestEntity>>

    @Query("SELECT * FROM quests WHERE status = 'completed' ORDER BY sortKey DESC, id")
    fun completedQuests(): Flow<List<QuestEntity>>

    @Query("SELECT * FROM quests WHERE id = :id")
    fun quest(id: String): Flow<QuestEntity?>

    @Upsert
    suspend fun upsertQuests(quests: List<QuestEntity>)

    @Query("DELETE FROM quests WHERE id = :id")
    suspend fun deleteQuest(id: String)

    /** Quests waiting to be sent keep their local state. */
    @Query("DELETE FROM quests WHERE id NOT IN (SELECT questId FROM pending_completions)")
    suspend fun deleteSyncedQuests()

    @Transaction
    suspend fun replaceQuests(quests: List<QuestEntity>) {
        deleteSyncedQuests()
        upsertQuests(quests)
    }

    @Query("SELECT * FROM entries WHERE `key` = :key")
    fun entry(key: String): Flow<CacheEntry?>

    @Upsert
    suspend fun putEntry(entry: CacheEntry)

    @Query("DELETE FROM entries WHERE `key` = :key")
    suspend fun deleteEntry(key: String)

    @Query("SELECT * FROM pending_completions")
    suspend fun pendingCompletions(): List<PendingCompletion>

    @Query("SELECT questId FROM pending_completions")
    fun pendingIds(): Flow<List<String>>

    @Upsert
    suspend fun addPending(pending: PendingCompletion)

    @Query("DELETE FROM pending_completions WHERE questId = :questId")
    suspend fun deletePending(questId: String)

    @Query("DELETE FROM quests")
    suspend fun clearQuests()

    @Query("DELETE FROM entries")
    suspend fun clearEntries()

    @Query("DELETE FROM pending_completions")
    suspend fun clearPending()

    /** On sign-out or a server change: nothing of the old account stays. */
    @Transaction
    suspend fun clear() {
        clearQuests()
        clearEntries()
        clearPending()
    }
}

// ponytail: no exported schema yet; the first schema change needs exportSchema and a migration
// (pending_completions holds unsent user actions, so never fall back to a destructive migration).
@Database(
    entities = [QuestEntity::class, CacheEntry::class, PendingCompletion::class],
    version = 1,
    exportSchema = false,
)
abstract class CacheDatabase : RoomDatabase() {
    abstract fun dao(): CacheDao
}

@Module
@InstallIn(SingletonComponent::class)
object CacheModule {
    @Provides
    @Singleton
    fun database(
        @ApplicationContext context: Context,
    ): CacheDatabase = Room.databaseBuilder(context, CacheDatabase::class.java, "cache.db").build()

    @Provides
    fun dao(database: CacheDatabase): CacheDao = database.dao()
}
