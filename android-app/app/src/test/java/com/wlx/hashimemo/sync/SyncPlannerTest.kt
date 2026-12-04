package com.wlx.hashimemo.sync

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SyncPlannerTest {
    @Test
    fun fixtureHasAllThirteenCases() {
        assertEquals(13, cases().length())
    }

    @Test
    fun uploadNewNote() = verify("upload_new_note")

    @Test
    fun downloadNewNote() = verify("download_new_note")

    @Test
    fun localEditUpload() = verify("local_edit_upload")

    @Test
    fun remoteEditDownload() = verify("remote_edit_download")

    @Test
    fun bothEditSameContent() = verify("both_edit_same_content")

    @Test
    fun conflictBothEditDifferent() = verify("conflict_both_edit_different")

    @Test
    fun renameBySameId() = verify("rename_by_same_id")

    @Test
    fun deleteLocalSafe() = verify("delete_local_safe")

    @Test
    fun deleteLocalUnsafeRemoteChanged() = verify("delete_local_unsafe_remote_changed")

    @Test
    fun remoteDeletedLocalUnchanged() = verify("remote_deleted_local_unchanged")

    @Test
    fun noteWithoutIdIgnored() = verify("note_without_id_ignored")

    @Test
    fun mediaNotDownloadedByDefault() = verify("media_not_downloaded_by_default")

    @Test
    fun tokenInvalidStopsCycle() = verify("token_invalid_stops_cycle")

    private fun verify(name: String) {
        val case = findCase(name)
        val plan = planFor(case)
        val expect = case.getJSONObject("expect")

        assertEquals(
            "$name uploads",
            strings(expect.optJSONArray("uploads")).normalize(),
            plan.uploads.normalize(),
        )
        assertEquals(
            "$name downloads",
            strings(expect.optJSONArray("downloads")),
            plan.downloads.toSet(),
        )
        assertEquals(
            "$name conflicts",
            strings(expect.optJSONArray("conflicts")),
            plan.conflicts.map { it.originalName }.toSet(),
        )
        assertEquals(
            "$name deletes",
            strings(expect.optJSONArray("deletes")),
            plan.deletes.toSet(),
        )
        assertEquals(
            "$name renames",
            strings(expect.optJSONArray("renames")),
            plan.renames.map { it.id }.toSet(),
        )
        assertEquals(
            "$name media_deferred",
            strings(expect.optJSONArray("media_deferred")),
            plan.mediaDeferred.toSet(),
        )
        assertEquals(
            "$name errors",
            strings(expect.optJSONArray("errors")),
            plan.errors.toSet(),
        )
        assertEquals("$name stop", expect.optBoolean("stop", false), plan.stop)
        assertEquals("$name resurrect", expect.optBoolean("resurrect", false), plan.resurrect.isNotEmpty())
    }

    private fun planFor(case: JSONObject): SyncPlan {
        val local = items(case.optJSONArray("local")).map {
            LocalNote(
                path = it.getString("path"),
                id = if (it.isNull("id")) null else it.getString("id"),
                hash = it.getString("hash"),
            )
        }
        val remote = items(case.optJSONArray("remote")).map {
            RemoteNote(
                name = it.getString("name"),
                id = if (it.isNull("id")) null else it.getString("id"),
                hash = it.getString("hash"),
                etag = if (it.isNull("etag")) null else it.getString("etag"),
                size = it.optLong("size", 0L),
            )
        }
        val baseline = items(case.optJSONArray("baseline")).map {
            BaselineEntry(
                id = it.getString("id"),
                hash = it.getString("hash"),
                etag = if (it.isNull("etag")) null else it.getString("etag"),
            )
        }
        val tombstones = items(case.optJSONArray("tombstones")).map {
            Tombstone(id = it.getString("id"), hash = it.getString("hash"))
        }
        return SyncPlanner.plan(
            local = local,
            remote = remote,
            baseline = baseline,
            tombstones = tombstones,
            authStatus = case.optInt("auth", 200),
            deviceId = DEVICE,
            stamp = STAMP,
        )
    }

    private fun findCase(name: String): JSONObject {
        val all = cases()
        for (i in 0 until all.length()) {
            val item = all.getJSONObject(i)
            if (item.getString("name") == name) return item
        }
        error("fixture case not found: $name")
    }

    private fun cases(): JSONArray {
        val stream = javaClass.classLoader?.getResourceAsStream("sync_cases.json")
            ?: error("sync_cases.json not found in test resources")
        return JSONObject(stream.bufferedReader().readText()).getJSONArray("cases")
    }

    private fun items(array: JSONArray?): List<JSONObject> {
        if (array == null) return emptyList()
        return (0 until array.length()).map { array.getJSONObject(it) }
    }

    private fun strings(array: JSONArray?): Set<String> {
        if (array == null) return emptySet()
        return (0 until array.length()).map { array.getString(it) }.toSet()
    }

    private fun Iterable<String>.normalize(): Set<String> =
        map { it.replace(DEVICE, "<device>").replace(STAMP, "<stamp>") }.toSet()

    private companion object {
        const val DEVICE = "device-xyz"
        const val STAMP = "20261204-1200"
    }
}
