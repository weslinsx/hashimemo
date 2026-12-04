package com.wlx.hashimemo.sync

import com.wlx.hashimemo.data.NoteFormat
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

class WebDavIntegrationTest {
    private val url: String? = System.getenv("HASHIMEMO_DUFS_URL")
    private val token: String? = System.getenv("HASHIMEMO_DUFS_DESKTOP_TOKEN")

    @Before
    fun requireCredentials() {
        assumeTrue("HASHIMEMO_DUFS_URL ausente", !url.isNullOrBlank())
        assumeTrue("HASHIMEMO_DUFS_DESKTOP_TOKEN ausente", !token.isNullOrBlank())
    }

    @Test
    fun propfindRootReadOnly() {
        val client = WebDavClient(url!!, "desktop", token!!)
        val entries = client.propfind("", 1)
        assertTrue(entries.isNotEmpty())
    }

    @Test
    fun getExistingNoteReadOnly() {
        val client = WebDavClient(url!!, "desktop", token!!)
        val note = client.propfind("", 1)
            .firstOrNull { !it.isDirectory && it.href.endsWith(".md") }
        assumeTrue("nenhuma nota .md remota para leitura", note != null)
        val bytes = client.get(note!!.href)
        assertTrue(bytes.isNotEmpty())
        assertNotNull(NoteFormat.parse(bytes.toString(Charsets.UTF_8))?.id)
    }

    @Test
    fun temporaryTestNoteRoundTrip() {
        val client = WebDavClient(url!!, "desktop", token!!)
        val path = "_teste-sync.md"
        assumeTrue("_teste-sync.md já existe; não vou sobrescrever", client.stat(path) == null)

        val content = buildString {
            append("---\n")
            append("id: teste-sync-integracao\n")
            append("title: \"[teste] sync\"\n")
            append("updated: 1796395000000\n")
            append("---\n")
            append("teste de sync do HashiMemo\n")
        }
        var created = false
        try {
            client.put(path, content.toByteArray(Charsets.UTF_8))
            created = true
            val stat = client.stat(path)
            assertNotNull(stat)
            assertNotNull(stat!!.etag)

            val fetched = client.get(path)
            assertEquals(content, fetched.toString(Charsets.UTF_8))

            client.delete(path)
            created = false
            assertNull(client.stat(path))
        } finally {
            if (created) {
                runCatching { client.delete(path) }
            }
        }
    }
}
