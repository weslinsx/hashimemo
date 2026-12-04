package com.wlx.hashimemo.data

data class Note(
    val id: String,
    val title: String,
    val body: String,
    val color: String,
    val group: String,
    val pinned: Boolean,
    val updated: Long,
)
