package com.wlx.hashimemo.sync

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

class SyncEngineGatingTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val cycleMillis = 1_796_396_000_000L

    @Test
    fun unchangedFileDoesNoHead() = runBlocking {
        val fixture = fixture()
        val result = fixture.engine.sync()

        assertEquals(0, fixture.remote.headCalls)
        assertEquals(0, fixture.remote.getCalls)
        assertTrue(result.plan.uploads.isEmpty())
        assertTrue(result.plan.downloads.isEmpty())
    }

    @Test
    fun changedSizeDoesOneHeadAndGet() = runBlocking {
        val fixture = fixture(remoteSizeDelta = 1, remoteBody = "remoto")
        val result = fixture.engine.sync()

        assertEquals(1, fixture.remote.headCalls)
        assertEquals(1, fixture.remote.getCalls)
        assertEquals(listOf("n.md"), result.plan.downloads)
    }

    @Test
    fun changedMtimeDoesOneHeadAndGet() = runBlocking {
        val fixture = fixture(remoteMtime = format(cycleMillis - 120_000), remoteBody = "remoto")
        val result = fixture.engine.sync()

        assertEquals(1, fixture.remote.headCalls)
        assertEquals(1, fixture.remote.getCalls)
        assertEquals(listOf("n.md"), result.plan.downloads)
    }

    @Test
    fun recentMtimeDoesOneHeadAndNoGet() = runBlocking {
        val recent = format(cycleMillis - 1_000)
        val fixture = fixture(remoteMtime = recent, indexMtime = recent, headEtag = "e1")
        val result = fixture.engine.sync()

        assertEquals(1, fixture.remote.headCalls)
        assertEquals(0, fixture.remote.getCalls)
        assertTrue(result.plan.downloads.isEmpty())
    }

    @Test
    fun unauthorizedHeadStopsCycle() = runBlocking {
        val fixture = fixture(remoteSizeDelta = 1, failHead = true)
        val result = fixture.engine.sync()

        assertEquals(1, fixture.remote.headCalls)
        assertEquals(0, fixture.remote.getCalls)
        assertTrue(result.stopped)
        assertTrue(result.unauthorized)
        assertTrue(result.errors.contains(SyncPlanner.ERROR_UNAUTHORIZED))
    }

    private fun fixture(
        remoteSizeDelta: Int = 0,
        remoteMtime: String = format(cycleMillis - 60_000),
        indexMtime: String = format(cycleMillis - 60_000),
        remoteBody: String = "base",
        headEtag: String = "e2",
        failHead: Boolean = false,
    ): Fixture {
        val dir = tmp.newFolder("notes-${System.nanoTime()}")
        val localBytes = note("n1", "base").toByteArray(Charsets.UTF_8)
        File(dir, "n.md").writeBytes(localBytes)
        val hash = Sha256.hex(localBytes)

        val entry = SyncEntryEntity(
            id = "n1",
            path = "n.md",
            sha256 = hash,
            remoteEtag = "e1",
            remoteSize = localBytes.size.toLong(),
            remoteMtime = indexMtime,
            remoteName = "n.md",
            lastSyncHash = hash,
            deletedAt = null,
        )
        val remoteBytes = note("n1", remoteBody).toByteArray(Charsets.UTF_8)
        val remoteEntry = DavEntry(
            href = "n.md",
            etag = headEtag,
            size = localBytes.size.toLong() + remoteSizeDelta,
            isDirectory = false,
            lastModified = remoteMtime,
        )
        val remote = FakeRemote(
            entries = mutableListOf(remoteEntry),
            contents = mutableMapOf("n.md" to remoteBytes),
            failHead = failHead,
        )
        val engine = SyncEngine(FakeIndex(listOf(entry)), dir, remote) { cycleMillis }
        return Fixture(engine, remote)
    }

    private fun note(id: String, body: String): String =
        "---\nid: $id\ntitle: \"t\"\n---\n$body"

    private fun format(millis: Long): String =
        DateTimeFormatter.RFC_1123_DATE_TIME
            .withZone(ZoneOffset.UTC)
            .format(Instant.ofEpochMilli(millis))

    private data class Fixture(val engine: SyncEngine, val remote: FakeRemote)

    private class FakeRemote(
        private val entries: MutableList<DavEntry>,
        private val contents: MutableMap<String, ByteArray>,
        private val failHead: Boolean,
    ) : RemoteStore {
        var headCalls = 0
        var getCalls = 0
        var putCalls = 0
        var deleteCalls = 0

        override fun propfind(path: String, depth: Int): List<DavEntry> = entries.toList()

        override fun head(path: String): DavEntry? {
            headCalls++
            if (failHead) throw UnauthorizedException(path)
            return entries.firstOrNull { it.href == path }
        }

        override fun stat(path: String): DavEntry? = head(path)

        override fun get(path: String): ByteArray {
            getCalls++
            return contents[path] ?: throw WebDavException(404, path, "missing")
        }

        override fun put(path: String, bytes: ByteArray): String? {
            putCalls++
            return "e-put"
        }

        override fun delete(path: String) {
            deleteCalls++
        }

        override fun mkcol(path: String) = Unit
    }

    private class FakeIndex(initial: List<SyncEntryEntity>) : SyncIndexStore {
        private val data = initial.associateBy { it.id }.toMutableMap()
        private var lastFull: String? = null

        override suspend fun deviceId(): String = "dev-test"

        override suspend fun lastFullSync(): String? = lastFull

        override suspend fun setLastFullSync(iso: String) {
            lastFull = iso
        }

        override suspend fun baseline(): List<BaselineEntry> =
            data.values.filter { it.deletedAt == null }
                .map { BaselineEntry(it.id, it.lastSyncHash, it.remoteEtag, it.remoteName) }

        override suspend fun tombstones(): List<Tombstone> =
            data.values.filter { it.deletedAt != null }
                .map { Tombstone(it.id, it.lastSyncHash) }

        override suspend fun entry(id: String): SyncEntryEntity? = data[id]

        override suspend fun entries(): List<SyncEntryEntity> = data.values.toList()

        override suspend fun upsert(entry: SyncEntryEntity) {
            data[entry.id] = entry
        }

        override suspend fun remove(id: String) {
            data.remove(id)
        }
    }
}
