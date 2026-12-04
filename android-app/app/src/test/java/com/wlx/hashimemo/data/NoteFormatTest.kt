package com.wlx.hashimemo.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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
}
