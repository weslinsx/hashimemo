package com.wlx.hashimemo.ui

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import com.wlx.hashimemo.data.Note
import com.wlx.hashimemo.data.NoteRepository
import com.wlx.hashimemo.sync.SyncConfig
import com.wlx.hashimemo.sync.SyncRunner
import com.wlx.hashimemo.sync.SyncStatusStore
import kotlinx.coroutines.launch

@Composable
fun HashiMemoApp(repository: NoteRepository) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var notes by remember { mutableStateOf(repository.load()) }
    var editing by remember { mutableStateOf<Note?>(null) }
    var settingsOpen by remember { mutableStateOf(false) }
    var syncStatus by remember { mutableStateOf(SyncStatusStore(context).get()) }
    var syncing by remember { mutableStateOf(false) }

    val triggerSync: () -> Unit = {
        if (!syncing) {
            if (!SyncConfig(context).isConfigured()) {
                syncStatus = "Configure servidor e token"
            } else {
                syncing = true
                scope.launch {
                    val result = SyncRunner.run(context)
                    syncStatus = result.message
                    notes = repository.load()
                    syncing = false
                }
            }
        }
    }

    LaunchedEffect(Unit) {
        if (SyncConfig(context).isConfigured()) {
            syncing = true
            val result = SyncRunner.run(context)
            syncStatus = result.message
            notes = repository.load()
            syncing = false
        }
    }

    BackHandler(enabled = settingsOpen || editing != null) {
        if (settingsOpen) {
            settingsOpen = false
        } else {
            editing = null
        }
    }

    val current = editing
    when {
        settingsOpen -> SettingsScreen(
            onBack = { settingsOpen = false },
            onSync = triggerSync,
            syncing = syncing,
            syncStatus = syncStatus,
        )

        current == null -> NotesScreen(
            notes = notes,
            syncStatus = syncStatus,
            syncing = syncing,
            onCreate = { editing = repository.create() },
            onOpen = { editing = it },
            onSync = triggerSync,
            onOpenSettings = { settingsOpen = true },
        )

        else -> EditorScreen(
            note = current,
            onBack = { editing = null },
            onSave = { saved ->
                repository.save(saved)
                notes = repository.load()
                editing = null
            },
        )
    }
}
