package com.wlx.hashimemo.data

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class NoteRepositoryTest {
    @get:Rule
    val tmp = TemporaryFolder()

    @Test
    fun saveOverwritesDownloadedFileByid() {
        val dir = tmp.newFolder("notes")
        val original = Note(
            id = "e2e-20261204-02",
            title = "E2E",
            body = "antes",
            color = "mauve",
            group = "",
            pinned = false,
            updated = 1_796_400_000_000L,
            created = "2026-12-04T10:00:00Z",
            updatedIso = "2026-12-04T11:00:00Z",
        )
        File(dir, "_e2e-desktop.md").writeText(NoteFormat.render(original))

        val repository = NoteRepository(dir)
        val loaded = repository.load().single()
        repository.save(loaded.copy(body = "depois").touch(1_796_400_100_000L))

        val files = dir.listFiles { file -> file.extension == "md" }!!.toList()
        assertEquals(1, files.size)
        assertEquals("_e2e-desktop.md", files.single().name)
        val saved = NoteFormat.parse(files.single().readText())!!
        assertEquals("depois", saved.body)
        assertEquals("2026-12-04T10:00:00Z", saved.created)
        assertFalse(File(dir, "e2e-20261204-02.md").exists())
    }

    @Test
    fun loadDeduplicatesByid() {
        val dir = tmp.newFolder("notes")
        val note = Note(
            id = "dup-1",
            title = "Dup",
            body = "a",
            color = "mauve",
            group = "",
            pinned = false,
            updated = 1,
        )
        File(dir, "primeiro.md").writeText(NoteFormat.render(note))
        File(dir, "segundo.md").writeText(NoteFormat.render(note.copy(body = "b")))

        assertEquals(1, NoteRepository(dir).load().size)
    }

    @Test
    fun createWritesCreatedIso() {
        val dir = tmp.newFolder("notes")
        val note = NoteRepository(dir).create()
        assertTrue(note.created.isNotBlank())
        assertTrue(note.updatedIso.isNotBlank())
        assertFalse(File(dir, "${note.id}.md").exists())
    }
}
