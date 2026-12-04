package com.wlx.hashimemo.ui

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.wlx.hashimemo.data.Note
import com.wlx.hashimemo.data.NoteRepository

@Composable
fun HashiMemoApp(repository: NoteRepository) {
    var notes by remember { mutableStateOf(repository.load()) }
    var editing by remember { mutableStateOf<Note?>(null) }

    BackHandler(enabled = editing != null) {
        editing = null
    }

    val current = editing
    if (current == null) {
        NotesScreen(
            notes = notes,
            onCreate = { editing = repository.create() },
            onOpen = { editing = it },
        )
    } else {
        EditorScreen(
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
