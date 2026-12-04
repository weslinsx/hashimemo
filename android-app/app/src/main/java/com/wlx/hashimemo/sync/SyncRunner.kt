package com.wlx.hashimemo.sync

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

data class SyncRunResult(
    val message: String,
    val unauthorized: Boolean,
)

object SyncRunner {
    suspend fun run(context: Context): SyncRunResult = withContext(Dispatchers.IO) {
        val config = SyncConfig(context)
        val token = config.token()
        if (token.isNullOrBlank()) {
            return@withContext finish(context, SyncRunResult("Sem token — configure em Sincronização", false))
        }
        val database = SyncDatabase.open(context)
        try {
            val notesDir = File(context.filesDir, "notes").apply { mkdirs() }
            val index = SyncIndex(database.dao())
            val client = WebDavClient(config.url, config.user, token)
            val engine = SyncEngine(index, notesDir, client)
            val result = engine.sync()
            val message = when {
                result.unauthorized -> "Token inválido (401)"
                result.stopped -> "Ciclo interrompido"
                else -> "${result.plan.uploads.size} up · ${result.plan.downloads.size} down · " +
                    "${result.plan.conflicts.size} conflito(s) · ${result.errors.size} erro(s)"
            }
            finish(context, SyncRunResult(message, result.unauthorized))
        } catch (error: Exception) {
            finish(
                context,
                SyncRunResult("Erro: ${error.message ?: error.javaClass.simpleName}", false),
            )
        } finally {
            database.close()
        }
    }

    private fun finish(context: Context, result: SyncRunResult): SyncRunResult {
        SyncStatusStore(context).set(result.message)
        return result
    }
}
