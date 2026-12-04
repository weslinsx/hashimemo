package com.wlx.hashimemo.data

import java.time.Instant

data class Note(
    val id: String,
    val title: String,
    val body: String,
    val color: String,
    val group: String,
    val pinned: Boolean,
    val updated: Long,
    val created: String = "",
    val extra: List<String> = emptyList(),
    val updatedIso: String = "",
) {
    fun touch(now: Long = System.currentTimeMillis()): Note =
        copy(updated = now, updatedIso = Instant.ofEpochMilli(now).toString())
}
