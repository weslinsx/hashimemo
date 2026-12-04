package com.wlx.hashimemo.data

import android.content.Context
import java.io.File
import java.time.Instant
import java.util.UUID

class NoteRepository(private val notesDir: File) {
    constructor(context: Context) : this(File(context.filesDir, "notes").apply { mkdirs() })

    init {
        notesDir.mkdirs()
    }

    fun load(): List<Note> =
        files()
            .mapNotNull { file ->
                runCatching { NoteFormat.parse(file.readText()) }.getOrNull()
            }
            .distinctBy { it.id }
            .sortedWith(compareByDescending<Note> { it.pinned }.thenByDescending { it.updated })

    fun save(note: Note) {
        val target = findById(note.id) ?: File(notesDir, "${note.id}.md")
        target.writeText(NoteFormat.render(note))
    }

    fun delete(note: Note) {
        (findById(note.id) ?: File(notesDir, "${note.id}.md")).delete()
    }

    fun create(): Note {
        val now = System.currentTimeMillis()
        return Note(
            id = UUID.randomUUID().toString(),
            title = "",
            body = "",
            color = "mauve",
            group = "",
            pinned = false,
            updated = now,
            created = Instant.ofEpochMilli(now).toString(),
            updatedIso = Instant.ofEpochMilli(now).toString(),
        )
    }

    private fun findById(id: String): File? =
        files().firstOrNull { file ->
            runCatching { NoteFormat.parse(file.readText())?.id }.getOrNull() == id
        }

    private fun files(): List<File> =
        notesDir.listFiles { file ->
            file.isFile && file.extension.equals("md", ignoreCase = true)
        }?.toList() ?: emptyList()
}
