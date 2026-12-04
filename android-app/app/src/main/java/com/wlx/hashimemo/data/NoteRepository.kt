package com.wlx.hashimemo.data

import android.content.Context
import java.io.File
import java.util.UUID

class NoteRepository(context: Context) {
    private val notesDir = File(context.filesDir, "notes").apply { mkdirs() }

    fun load(): List<Note> =
        notesDir.listFiles { file -> file.isFile && file.extension == "md" }
            ?.mapNotNull { file ->
                runCatching { NoteFormat.parse(file.readText()) }.getOrNull()
            }
            ?.sortedWith(compareByDescending<Note> { it.pinned }.thenByDescending { it.updated })
            ?: emptyList()

    fun save(note: Note) {
        File(notesDir, "${note.id}.md").writeText(NoteFormat.render(note))
    }

    fun delete(note: Note) {
        File(notesDir, "${note.id}.md").delete()
    }

    fun create(): Note = Note(
        id = UUID.randomUUID().toString(),
        title = "",
        body = "",
        color = "mauve",
        group = "",
        pinned = false,
        updated = System.currentTimeMillis(),
    )
}
