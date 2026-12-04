package com.wlx.hashimemo.sync

interface RemoteStore {
    fun propfind(path: String = "", depth: Int = 1): List<DavEntry>
    fun head(path: String): DavEntry?
    fun stat(path: String): DavEntry?
    fun get(path: String): ByteArray
    fun put(path: String, bytes: ByteArray): String?
    fun delete(path: String)
    fun mkcol(path: String)
}
