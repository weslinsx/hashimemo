package com.wlx.hashimemo.sync

data class LocalNote(
    val path: String,
    val id: String?,
    val hash: String,
)

data class RemoteNote(
    val name: String,
    val id: String?,
    val hash: String,
    val etag: String?,
    val size: Long = 0L,
    val lastModified: String? = null,
)

data class BaselineEntry(
    val id: String,
    val hash: String,
    val etag: String?,
    val remoteName: String? = null,
)

data class Tombstone(
    val id: String,
    val hash: String,
)

data class RenameAction(
    val id: String,
    val from: String,
    val to: String,
)

data class ConflictAction(
    val id: String,
    val originalName: String,
    val conflictName: String,
    val localPath: String,
)

data class SyncPlan(
    val uploads: List<String> = emptyList(),
    val downloads: List<String> = emptyList(),
    val conflicts: List<ConflictAction> = emptyList(),
    val deletes: List<String> = emptyList(),
    val renames: List<RenameAction> = emptyList(),
    val resurrect: List<String> = emptyList(),
    val mediaDeferred: List<String> = emptyList(),
    val errors: List<String> = emptyList(),
    val stop: Boolean = false,
)
