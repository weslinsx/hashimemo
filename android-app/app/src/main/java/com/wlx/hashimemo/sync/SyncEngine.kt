package com.wlx.hashimemo.sync

import com.wlx.hashimemo.data.NoteFormat
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import java.util.UUID

data class SyncResult(
    val plan: SyncPlan,
    val errors: List<String> = emptyList(),
    val stopped: Boolean = false,
    val unauthorized: Boolean = false,
)

class SyncEngine(
    private val index: SyncIndex,
    private val notesDir: File,
    private val client: WebDavClient,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private data class LocalFile(val path: String, val id: String, val hash: String)

    suspend fun sync(): SyncResult {
        if (!notesDir.exists()) notesDir.mkdirs()
        val errors = mutableListOf<String>()
        try {
            val remoteAll = client.propfind("", 1).filter { !it.isDirectory }
            val remoteNotes = mutableListOf<RemoteNote>()
            val remoteBytes = HashMap<String, ByteArray>()
            val entries = index.entries()
            val byRemoteName = entries.associateBy { it.remoteName }

            val mdFiles = remoteAll.filter { it.href.endsWith(".md", ignoreCase = true) }
            val mediaFiles = remoteAll.filter {
                it.href.startsWith("media/") && !it.href.endsWith(".md", ignoreCase = true)
            }
            if (mdFiles.size > MAX_NOTES) errors += "remote_truncated"
            mdFiles.take(MAX_NOTES).forEach { file ->
                val name = file.href
                val known = byRemoteName[name]?.takeIf { it.deletedAt == null }
                if (known != null && file.etag != null && known.etag == file.etag) {
                    remoteNotes += RemoteNote(name, known.id, known.lastSyncHash, file.etag, file.size ?: known.size)
                    return@forEach
                }
                val bytes = try {
                    client.get(name)
                } catch (e: WebDavException) {
                    errors += "get:$name:${e.code}"
                    return@forEach
                }
                val id = NoteFormat.parse(bytes.toString(Charsets.UTF_8))?.id
                if (id == null) {
                    errors += "missing_id:$name"
                    return@forEach
                }
                remoteBytes[name] = bytes
                remoteNotes += RemoteNote(name, id, Sha256.hex(bytes), file.etag, bytes.size.toLong())
            }
            mediaFiles.forEach { file ->
                remoteNotes += RemoteNote(file.href, null, "", file.etag, file.size ?: 0L)
            }

            val local = scanLocal(errors)
            val plan = SyncPlanner.plan(
                local = local.map { LocalNote(it.path, it.id, it.hash) },
                remote = remoteNotes,
                baseline = index.baseline(),
                tombstones = index.tombstones(),
                deviceId = index.deviceId(),
                stamp = stamp(),
            )
            errors += plan.errors
            if (plan.stop) {
                return SyncResult(plan, errors.distinct(), stopped = true)
            }

            val remoteByName = remoteNotes.filter { it.id != null }.associateBy { it.name }
            val renameMap = applyRenames(plan.renames, errors)

            applyConflicts(plan, remoteByName, remoteBytes, renameMap, errors)
            applyDownloads(plan, remoteByName, remoteBytes, errors)
            applyUploads(plan, renameMap, remoteByName, errors)
            applyDeletes(plan, remoteByName, errors)

            index.setLastFullSync(Instant.ofEpochMilli(clock()).toString())
            return SyncResult(plan, errors.distinct())
        } catch (e: UnauthorizedException) {
            return SyncResult(
                SyncPlan(errors = listOf(SyncPlanner.ERROR_UNAUTHORIZED), stop = true),
                (errors + SyncPlanner.ERROR_UNAUTHORIZED).distinct(),
                stopped = true,
                unauthorized = true,
            )
        } catch (e: WebDavException) {
            return SyncResult(
                SyncPlan(),
                (errors + "webdav:${e.code}").distinct(),
                stopped = true,
            )
        }
    }

    private fun scanLocal(errors: MutableList<String>): List<LocalFile> {
        val files = notesDir.listFiles { file ->
            file.isFile && file.extension.equals("md", ignoreCase = true)
        } ?: return emptyList()
        return files.mapNotNull { file ->
            val bytes = file.readBytes()
            val id = NoteFormat.parse(bytes.toString(Charsets.UTF_8))?.id
            if (id == null) {
                errors += "missing_id:${file.name}"
                return@mapNotNull null
            }
            LocalFile(file.name, id, Sha256.hex(bytes))
        }
    }

    private suspend fun applyRenames(
        renames: List<RenameAction>,
        errors: MutableList<String>,
    ): Map<String, String> {
        val moved = HashMap<String, String>()
        renames.forEach { action ->
            val from = File(notesDir, action.from)
            val to = File(notesDir, action.to)
            try {
                if (from.exists() && from.absolutePath != to.absolutePath) {
                    if (!to.exists()) {
                        if (from.renameTo(to)) moved[action.from] = action.to
                    } else if (to.readBytes().contentEquals(from.readBytes())) {
                        from.delete()
                    }
                }
                index.entry(action.id)?.let { entry ->
                    index.upsert(entry.copy(path = action.to, remoteName = action.to))
                }
            } catch (e: Exception) {
                errors += "rename:${action.id}"
            }
        }
        return moved
    }

    private suspend fun applyConflicts(
        plan: SyncPlan,
        remoteByName: Map<String, RemoteNote>,
        remoteBytes: MutableMap<String, ByteArray>,
        renameMap: Map<String, String>,
        errors: MutableList<String>,
    ) {
        plan.conflicts.forEach { conflict ->
            try {
                val bytes = remoteBytes[conflict.originalName] ?: client.get(conflict.originalName)
                val remoteRaw = bytes.toString(Charsets.UTF_8)
                val remoteId = NoteFormat.parse(remoteRaw)?.id ?: conflict.id
                writeAtomic(File(notesDir, conflict.originalName), bytes)
                index.upsert(
                    SyncEntryEntity(
                        id = remoteId,
                        path = conflict.originalName,
                        sha256 = Sha256.hex(bytes),
                        etag = remoteByName[conflict.originalName]?.etag,
                        size = bytes.size.toLong(),
                        remoteName = conflict.originalName,
                        lastSyncHash = Sha256.hex(bytes),
                        deletedAt = null,
                    ),
                )

                val localPath = renameMap.entries.firstOrNull { it.value == conflict.originalName }?.key
                    ?: conflict.originalName
                val localFile = File(notesDir, localPath)
                val localRaw = if (localFile.exists()) {
                    localFile.readText()
                } else {
                    remoteRaw
                }
                val newId = UUID.randomUUID().toString()
                val conflictRaw = NoteFormat.copyAsConflict(localRaw, newId) ?: localRaw
                val conflictBytes = conflictRaw.toByteArray(Charsets.UTF_8)
                if (client.stat(conflict.conflictName) == null) {
                    writeAtomic(File(notesDir, conflict.conflictName), conflictBytes)
                    val etag = client.put(conflict.conflictName, conflictBytes)
                        ?: client.stat(conflict.conflictName)?.etag
                    index.upsert(
                        SyncEntryEntity(
                            id = newId,
                            path = conflict.conflictName,
                            sha256 = Sha256.hex(conflictBytes),
                            etag = etag,
                            size = conflictBytes.size.toLong(),
                            remoteName = conflict.conflictName,
                            lastSyncHash = Sha256.hex(conflictBytes),
                            deletedAt = null,
                        ),
                    )
                } else {
                    errors += "conflict_exists:${conflict.conflictName}"
                }
            } catch (e: UnauthorizedException) {
                throw e
            } catch (e: Exception) {
                errors += "conflict:${conflict.id}"
            }
        }
    }

    private suspend fun applyDownloads(
        plan: SyncPlan,
        remoteByName: Map<String, RemoteNote>,
        remoteBytes: MutableMap<String, ByteArray>,
        errors: MutableList<String>,
    ) {
        plan.downloads.forEach { name ->
            try {
                val bytes = remoteBytes[name] ?: client.get(name)
                val id = NoteFormat.parse(bytes.toString(Charsets.UTF_8))?.id
                if (id == null) {
                    errors += "missing_id:$name"
                    return@forEach
                }
                writeAtomic(File(notesDir, name), bytes)
                val remote = remoteByName[name]
                val hash = Sha256.hex(bytes)
                index.upsert(
                    SyncEntryEntity(
                        id = id,
                        path = name,
                        sha256 = hash,
                        etag = remote?.etag,
                        size = bytes.size.toLong(),
                        remoteName = name,
                        lastSyncHash = hash,
                        deletedAt = null,
                    ),
                )
            } catch (e: UnauthorizedException) {
                throw e
            } catch (e: Exception) {
                errors += "download:$name"
            }
        }
    }

    private suspend fun applyUploads(
        plan: SyncPlan,
        renameMap: Map<String, String>,
        remoteByName: Map<String, RemoteNote>,
        errors: MutableList<String>,
    ) {
        val handled = plan.conflicts.map { it.conflictName }.toSet()
        plan.uploads.filterNot { handled.contains(it) }.forEach { plannedPath ->
            val name = renameMap[plannedPath] ?: plannedPath
            try {
                val file = File(notesDir, name)
                if (!file.exists()) {
                    errors += "upload_missing:$name"
                    return@forEach
                }
                val bytes = file.readBytes()
                val id = NoteFormat.parse(bytes.toString(Charsets.UTF_8))?.id
                if (id == null) {
                    errors += "missing_id:$name"
                    return@forEach
                }
                val observed = remoteByName[name]?.etag
                val current = client.stat(name)
                if (observed == null) {
                    if (current != null) {
                        errors += "etag_changed:$name"
                        return@forEach
                    }
                } else if (current?.etag != observed) {
                    errors += "etag_changed:$name"
                    return@forEach
                }
                val etag = client.put(name, bytes) ?: client.stat(name)?.etag
                val hash = Sha256.hex(bytes)
                index.upsert(
                    SyncEntryEntity(
                        id = id,
                        path = name,
                        sha256 = hash,
                        etag = etag,
                        size = bytes.size.toLong(),
                        remoteName = name,
                        lastSyncHash = hash,
                        deletedAt = null,
                    ),
                )
            } catch (e: UnauthorizedException) {
                throw e
            } catch (e: Exception) {
                errors += "upload:$name"
            }
        }
    }

    private suspend fun applyDeletes(
        plan: SyncPlan,
        remoteByName: Map<String, RemoteNote>,
        errors: MutableList<String>,
    ) {
        plan.deletes.forEach { name ->
            try {
                val remote = remoteByName[name]
                if (remote != null) {
                    val current = client.stat(name)
                    if (current == null) {
                        index.remove(remote.id ?: return@forEach)
                    } else if (current.etag != remote.etag) {
                        errors += "etag_changed:$name"
                        return@forEach
                    } else {
                        client.delete(name)
                        remote.id?.let { index.remove(it) }
                    }
                } else {
                    val file = File(notesDir, name)
                    val id = if (file.exists()) {
                        NoteFormat.parse(file.readText())?.id
                    } else {
                        index.entries().firstOrNull { it.path == name }?.id
                    }
                    if (file.exists()) file.delete()
                    id?.let { index.remove(it) }
                }
            } catch (e: UnauthorizedException) {
                throw e
            } catch (e: Exception) {
                errors += "delete:$name"
            }
        }
    }

    private fun stamp(): String =
        DateTimeFormatter.ofPattern("yyyyMMdd-HHmm", Locale.US)
            .withZone(ZoneId.systemDefault())
            .format(Instant.ofEpochMilli(clock()))

    private fun writeAtomic(target: File, bytes: ByteArray) {
        val tmp = File(target.parentFile, ".${target.name}.tmp")
        tmp.writeBytes(bytes)
        try {
            Files.move(
                tmp.toPath(),
                target.toPath(),
                StandardCopyOption.REPLACE_EXISTING,
                StandardCopyOption.ATOMIC_MOVE,
            )
        } catch (e: Exception) {
            Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
        }
    }

    companion object {
        private const val MAX_NOTES = 500
    }
}
