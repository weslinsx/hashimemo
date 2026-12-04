package com.wlx.hashimemo.sync

object SyncPlanner {
    const val ERROR_MISSING_ID = "missing_id"
    const val ERROR_UNAUTHORIZED = "unauthorized"
    const val ERROR_DUPLICATE_ID = "duplicate_id"

    fun plan(
        local: List<LocalNote>,
        remote: List<RemoteNote>,
        baseline: List<BaselineEntry>,
        tombstones: List<Tombstone> = emptyList(),
        authStatus: Int = 200,
        deviceId: String = "device",
        stamp: String = "20261204-0000",
    ): SyncPlan {
        if (authStatus == 401) {
            return SyncPlan(errors = listOf(ERROR_UNAUTHORIZED), stop = true)
        }

        val errors = mutableListOf<String>()
        val uploads = linkedSetOf<String>()
        val downloads = linkedSetOf<String>()
        val conflicts = mutableListOf<ConflictAction>()
        val deletes = linkedSetOf<String>()
        val renames = mutableListOf<RenameAction>()
        val resurrect = mutableListOf<String>()
        val mediaDeferred = linkedSetOf<String>()

        val remoteNotes = remote.filter { !isMedia(it) }
        remote.filter { isMedia(it) }.forEach { mediaDeferred += it.name }

        val localById = HashMap<String, LocalNote>()
        local.forEach { note ->
            val id = note.id
            if (id == null) {
                errors += ERROR_MISSING_ID
            } else if (localById.containsKey(id)) {
                errors += ERROR_DUPLICATE_ID
            } else {
                localById[id] = note
            }
        }

        val remoteById = HashMap<String, RemoteNote>()
        remoteNotes.forEach { note ->
            val id = note.id
            if (id == null) {
                errors += ERROR_MISSING_ID
            } else if (remoteById.containsKey(id)) {
                errors += ERROR_DUPLICATE_ID
            } else {
                remoteById[id] = note
            }
        }

        val baselineById = baseline.associateBy { it.id }
        val tombstoneById = tombstones.associateBy { it.id }
        val absorbed = mutableSetOf<String>()

        tombstones.forEach { tomb ->
            val base = baselineById[tomb.id]
            val rem = remoteById[tomb.id] ?: return@forEach
            if (base != null && sameEtag(rem.etag, base.etag) && rem.hash == tomb.hash) {
                deletes += rem.name
                absorbed += tomb.id
            } else {
                downloads += rem.name
                resurrect += tomb.id
                absorbed += tomb.id
            }
        }

        val allIds = (localById.keys + remoteById.keys + baselineById.keys)
            .filterNot { absorbed.contains(it) || tombstoneById.containsKey(it) }
            .sorted()

        allIds.forEach { id ->
            val l = localById[id]
            val r = remoteById[id]
            val b = baselineById[id]

            when {
                l == null && r == null -> Unit

                l != null && r == null -> {
                    if (b == null) {
                        uploads += l.path
                    } else if (l.hash == b.hash) {
                        deletes += l.path
                    } else {
                        uploads += l.path
                    }
                }

                l == null && r != null -> {
                    downloads += r.name
                }

                l != null && r != null -> {
                    if (b != null && l.path != r.name) {
                        renames += RenameAction(id, l.path, r.name)
                    }
                    val localChanged = b == null || l.hash != b.hash
                    val remoteChanged = b == null || !sameEtag(r.etag, b.etag)
                    when {
                        !localChanged && !remoteChanged -> Unit
                        localChanged && !remoteChanged -> uploads += l.path
                        !localChanged && remoteChanged -> downloads += r.name
                        l.hash == r.hash -> Unit
                        else -> {
                            val conflictName = conflictName(l.path, deviceId, stamp)
                            conflicts += ConflictAction(id, r.name, conflictName, l.path)
                            downloads += r.name
                            uploads += conflictName
                        }
                    }
                }
            }
        }

        return SyncPlan(
            uploads = uploads.toList(),
            downloads = downloads.toList(),
            conflicts = conflicts,
            deletes = deletes.toList(),
            renames = renames,
            resurrect = resurrect,
            mediaDeferred = mediaDeferred.toList(),
            errors = errors.distinct(),
        )
    }

    fun conflictName(localPath: String, deviceId: String, stamp: String): String {
        val base = if (localPath.endsWith(".md", ignoreCase = true)) {
            localPath.dropLast(3)
        } else {
            localPath
        }
        return "$base.conflict-$deviceId-$stamp.md"
    }

    private fun isMedia(note: RemoteNote): Boolean =
        note.name.startsWith("media/") && !note.name.endsWith(".md", ignoreCase = true)

    private fun sameEtag(a: String?, b: String?): Boolean =
        a == b
}
