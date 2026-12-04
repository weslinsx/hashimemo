package com.wlx.hashimemo.sync

import org.xmlpull.v1.XmlPullParser
import org.xmlpull.v1.XmlPullParserFactory
import java.io.StringReader

data class DavEntry(
    val href: String,
    val etag: String?,
    val size: Long?,
    val isDirectory: Boolean,
    val lastModified: String?,
)

object MultistatusParser {
    fun parse(xml: String): List<DavEntry> {
        val factory = XmlPullParserFactory.newInstance()
        factory.isNamespaceAware = false
        val parser = factory.newPullParser()
        parser.setInput(StringReader(xml))
        val entries = mutableListOf<DavEntry>()
        var event = parser.eventType
        var href: String? = null
        var etag: String? = null
        var size: Long? = null
        var lastModified: String? = null
        var isDirectory = false
        var inResponse = false

        while (event != XmlPullParser.END_DOCUMENT) {
            when (event) {
                XmlPullParser.START_TAG -> when (localName(parser)) {
                    "response" -> {
                        inResponse = true
                        href = null
                        etag = null
                        size = null
                        lastModified = null
                        isDirectory = false
                    }
                    "href" -> if (inResponse) href = readText(parser)
                    "getetag" -> if (inResponse) etag = readText(parser)
                    "getcontentlength" -> if (inResponse) {
                        size = readText(parser)?.toLongOrNull()
                    }
                    "getlastmodified" -> if (inResponse) lastModified = readText(parser)
                    "collection" -> if (inResponse) isDirectory = true
                }
                XmlPullParser.END_TAG -> if (localName(parser) == "response") {
                    inResponse = false
                    val rawHref = href
                    if (!rawHref.isNullOrBlank()) {
                        entries += DavEntry(
                            href = decodeHref(rawHref),
                            etag = etag,
                            size = size,
                            isDirectory = isDirectory,
                            lastModified = lastModified,
                        )
                    }
                }
            }
            event = parser.next()
        }
        return entries
    }

    private fun localName(parser: XmlPullParser): String =
        (parser.name ?: "").substringAfter(':')

    private fun readText(parser: XmlPullParser): String? {
        if (parser.next() != XmlPullParser.TEXT) return null
        val text = parser.text
        parser.next()
        return text?.trim()
    }

    private fun decodeHref(href: String): String {
        val path = if (href.startsWith("http://") || href.startsWith("https://")) {
            java.net.URI(href).rawPath ?: href
        } else {
            href
        }
        val decoded = java.net.URLDecoder.decode(path.replace("+", "%2B"), "UTF-8")
        return decoded.trimStart('/')
    }
}
