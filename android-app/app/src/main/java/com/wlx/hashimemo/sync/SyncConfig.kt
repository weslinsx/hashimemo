package com.wlx.hashimemo.sync

import android.content.Context

const val DEFAULT_SYNC_URL = "https://ph-10d.tail6be179.ts.net:8450"
const val DEFAULT_SYNC_USER = "phone"

class SyncConfig(context: Context) {
    private val prefs = context.getSharedPreferences("sync-config", Context.MODE_PRIVATE)
    private val tokens = TokenStore(context)

    var url: String
        get() = prefs.getString(KEY_URL, DEFAULT_SYNC_URL) ?: DEFAULT_SYNC_URL
        set(value) {
            prefs.edit().putString(KEY_URL, value).apply()
        }

    var user: String
        get() = prefs.getString(KEY_USER, DEFAULT_SYNC_USER) ?: DEFAULT_SYNC_USER
        set(value) {
            prefs.edit().putString(KEY_USER, value).apply()
        }

    fun token(): String? = runCatching { tokens.load() }.getOrNull()

    fun hasToken(): Boolean = token() != null

    fun saveToken(token: String) = tokens.save(token)

    fun clearToken() = tokens.clear()

    fun isConfigured(): Boolean = url.isNotBlank() && token() != null

    private companion object {
        const val KEY_URL = "url"
        const val KEY_USER = "user"
    }
}

class SyncStatusStore(context: Context) {
    private val prefs = context.getSharedPreferences("sync-status", Context.MODE_PRIVATE)

    fun get(): String = prefs.getString(KEY_LAST, "Nunca sincronizado") ?: "Nunca sincronizado"

    fun set(status: String) {
        prefs.edit().putString(KEY_LAST, status).apply()
    }

    private companion object {
        const val KEY_LAST = "last"
    }
}
