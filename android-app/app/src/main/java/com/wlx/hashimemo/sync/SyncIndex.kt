package com.wlx.hashimemo.sync

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Upsert

interface SyncIndexStore {
    suspend fun deviceId(): String
    suspend fun lastFullSync(): String?
    suspend fun setLastFullSync(iso: String)
    suspend fun baseline(): List<BaselineEntry>
    suspend fun tombstones(): List<Tombstone>
    suspend fun entry(id: String): SyncEntryEntity?
    suspend fun entries(): List<SyncEntryEntity>
    suspend fun upsert(entry: SyncEntryEntity)
    suspend fun remove(id: String)
}

@Entity(tableName = "sync_entries")
data class SyncEntryEntity(
    @PrimaryKey val id: String,
    val path: String,
    val sha256: String,
    val remoteEtag: String?,
    val remoteSize: Long,
    val remoteMtime: String,
    val remoteName: String,
    val lastSyncHash: String,
    val deletedAt: Long?,
)

@Entity(tableName = "sync_meta")
data class SyncMetaEntity(
    @PrimaryKey val key: String,
    val value: String,
)

@Dao
interface SyncDao {
    @Query("SELECT * FROM sync_entries")
    suspend fun entries(): List<SyncEntryEntity>

    @Query("SELECT * FROM sync_entries WHERE id = :id")
    suspend fun entry(id: String): SyncEntryEntity?

    @Query("SELECT * FROM sync_entries WHERE deletedAt IS NULL")
    suspend fun liveEntries(): List<SyncEntryEntity>

    @Query("SELECT * FROM sync_entries WHERE deletedAt IS NOT NULL")
    suspend fun tombstones(): List<SyncEntryEntity>

    @Upsert
    suspend fun upsert(entry: SyncEntryEntity)

    @Query("DELETE FROM sync_entries WHERE id = :id")
    suspend fun remove(id: String)

    @Query("SELECT value FROM sync_meta WHERE `key` = :key")
    suspend fun meta(key: String): String?

    @Upsert
    suspend fun putMeta(meta: SyncMetaEntity)
}

@Database(
    entities = [SyncEntryEntity::class, SyncMetaEntity::class],
    version = 2,
    exportSchema = false,
)
abstract class SyncDatabase : RoomDatabase() {
    abstract fun dao(): SyncDao

    companion object {
        fun open(context: Context): SyncDatabase =
            Room.databaseBuilder(context, SyncDatabase::class.java, "sync-index.db")
                .fallbackToDestructiveMigration(true)
                .build()
    }
}

class SyncIndex(private val dao: SyncDao) : SyncIndexStore {
    override suspend fun deviceId(): String {
        val existing = dao.meta(KEY_DEVICE_ID)
        if (existing != null) return existing
        val created = java.util.UUID.randomUUID().toString()
        dao.putMeta(SyncMetaEntity(KEY_DEVICE_ID, created))
        return created
    }

    override suspend fun lastFullSync(): String? = dao.meta(KEY_LAST_SYNC)

    override suspend fun setLastFullSync(iso: String) {
        dao.putMeta(SyncMetaEntity(KEY_LAST_SYNC, iso))
    }

    override suspend fun baseline(): List<BaselineEntry> =
        dao.liveEntries().map { BaselineEntry(it.id, it.lastSyncHash, it.remoteEtag, it.remoteName) }

    override suspend fun tombstones(): List<Tombstone> =
        dao.tombstones().map { Tombstone(it.id, it.lastSyncHash) }

    override suspend fun entry(id: String): SyncEntryEntity? = dao.entry(id)

    override suspend fun entries(): List<SyncEntryEntity> = dao.entries()

    override suspend fun upsert(entry: SyncEntryEntity) = dao.upsert(entry)

    override suspend fun remove(id: String) = dao.remove(id)

    companion object {
        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_LAST_SYNC = "last_full_sync"
    }
}
