package com.wlx.hashimemo.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NoteFormatTest {
    @Test
    fun roundTrip() {
        val note = Note(
            id = "abc-123",
            title = "Título de teste",
            body = "linha 1\nlinha 2",
            color = "mauve",
            group = "OpenCode",
            pinned = true,
            updated = 1234L,
        )
        assertEquals(note, NoteFormat.parse(NoteFormat.render(note)))
    }

    @Test
    fun noteWithoutIdIsIgnored() {
        assertNull(NoteFormat.parse("---\ntitle: solta\n---\ncorpo"))
    }

    @Test
    fun parsesLeadingBom() {
        assertNotNull(NoteFormat.parse("\uFEFF---\nid: bom\n---\ncorpo"))
    }

    @Test
    fun preservesCreatedIsoUpdatedAndUnknownFields() {
        val raw = """
            ---
            id: x1
            title: "T"
            created: 2026-12-04T10:00:00Z
            color: mauve
            group: ""
            pinned: false
            updated: 2026-12-04T11:00:00Z
            remind_at: 2026-12-05T09:00:00Z
            ---
            corpo
        """.trimIndent()

        val note = NoteFormat.parse(raw)!!
        assertEquals("2026-12-04T10:00:00Z", note.created)
        assertEquals("2026-12-04T11:00:00Z", note.updatedIso)
        assertTrue(note.extra.contains("remind_at: 2026-12-05T09:00:00Z"))

        val edited = note.copy(
            body = "novo",
            updated = 1_796_400_000_000L,
            updatedIso = "2026-12-04T12:00:00Z",
        )
        val out = NoteFormat.render(edited)
        assertTrue(out.contains("created: 2026-12-04T10:00:00Z"))
        assertTrue(out.contains("updated: 2026-12-04T12:00:00Z"))
        assertTrue(out.contains("remind_at: 2026-12-05T09:00:00Z"))
        assertTrue(out.contains("novo"))
    }
}
