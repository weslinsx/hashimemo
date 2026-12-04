package com.wlx.hashimemo.sync

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MultistatusParserTest {
    @Test
    fun parsesNotesCollectionsAndEncodedNames() {
        val xml = """
            <?xml version="1.0" encoding="utf-8"?>
            <d:multistatus xmlns:d="DAV:">
              <d:response>
                <d:href>/2026-12-04-ideia.md</d:href>
                <d:propstat>
                  <d:prop>
                    <d:getetag>"e1"</d:getetag>
                    <d:getcontentlength>12</d:getcontentlength>
                    <d:getlastmodified>Fri, 04 Dec 2026 12:00:00 GMT</d:getlastmodified>
                    <d:resourcetype/>
                  </d:prop>
                  <d:status>HTTP/1.1 200 OK</d:status>
                </d:propstat>
              </d:response>
              <d:response>
                <d:href>/media/</d:href>
                <d:propstat>
                  <d:prop>
                    <d:resourcetype><d:collection/></d:resourcetype>
                  </d:prop>
                  <d:status>HTTP/1.1 200 OK</d:status>
                </d:propstat>
              </d:response>
              <d:response>
                <d:href>/nota%20com%20espa%C3%A7o.md</d:href>
                <d:propstat>
                  <d:prop>
                    <d:getetag>"e2"</d:getetag>
                    <d:resourcetype/>
                  </d:prop>
                </d:propstat>
              </d:response>
            </d:multistatus>
        """.trimIndent()

        val entries = MultistatusParser.parse(xml)

        assertEquals(3, entries.size)
        assertEquals("2026-12-04-ideia.md", entries[0].href)
        assertEquals("\"e1\"", entries[0].etag)
        assertEquals(12L, entries[0].size)
        assertEquals("Fri, 04 Dec 2026 12:00:00 GMT", entries[0].lastModified)
        assertFalse(entries[0].isDirectory)

        assertTrue(entries[1].isDirectory)
        assertNull(entries[1].etag)

        assertEquals("nota com espaço.md", entries[2].href)
        assertNull(entries[2].size)
    }

    @Test
    fun parsesAbsoluteHref() {
        val xml = """
            <d:multistatus xmlns:d="DAV:">
              <d:response>
                <d:href>https://ph-10d.tail6be179.ts.net:8450/a.md</d:href>
                <d:propstat><d:prop><d:getetag>"x"</d:getetag></d:prop></d:propstat>
              </d:response>
            </d:multistatus>
        """.trimIndent()

        val entries = MultistatusParser.parse(xml)

        assertEquals("a.md", entries.single().href)
    }
}
