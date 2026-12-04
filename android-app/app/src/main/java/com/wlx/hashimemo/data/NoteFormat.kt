package com.wlx.hashimemo.data

object NoteFormat {
    fun parse(raw: String): Note? {
        val text = raw.replace("\r\n", "\n")
        if (!text.startsWith("---\n")) return null
        val end = text.indexOf("\n---", 4)
        if (end < 0) return null
        val header = text.substring(4, end)
        val body = text.substring(end + 4).trimStart('\n')
        val fields = header.lineSequence().mapNotNull { line ->
            val split = line.indexOf(':')
            if (split <= 0) null else {
                val key = line.substring(0, split).trim()
                val value = line.substring(split + 1).trim().trim('"')
                key to value
            }
        }.toMap()
        val id = fields["id"]?.takeIf { it.isNotBlank() } ?: return null
        return Note(
            id = id,
            title = fields["title"].orEmpty(),
            body = body,
            color = fields["color"]?.takeIf { it.isNotBlank() } ?: "mauve",
            group = fields["group"].orEmpty(),
            pinned = fields["pinned"] == "true",
            updated = fields["updated"]?.toLongOrNull() ?: 0L,
        )
    }

    fun copyAsConflict(raw: String, newId: String, suffix: String = " [conflito]"): String? {
        val text = raw.replace("\r\n", "\n")
        if (!text.startsWith("---\n")) return null
        val end = text.indexOf("\n---", 4)
        if (end < 0) return null
        val header = text.substring(4, end)
        var titleFound = false
        val lines = header.lines().map { line ->
            when {
                line.startsWith("id:") -> "id: $newId"
                line.startsWith("title:") -> {
                    titleFound = true
                    val current = line.substringAfter(':').trim().trim('"').replace("\"", "'")
                    "title: \"$current$suffix\""
                }
                else -> line
            }
        }.toMutableList()
        if (!titleFound) lines.add(1, "title: \"$suffix\"")
        return buildString {
            append("---\n")
            append(lines.joinToString("\n"))
            append("\n---")
            append(text.substring(end + 4))
        }
    }

    fun render(note: Note): String {
        val title = note.title.replace("\n", " ").replace("\"", "'")
        val group = note.group.replace("\n", " ").replace("\"", "'")
        return buildString {
            append("---\n")
            append("id: ${note.id}\n")
            append("title: \"$title\"\n")
            append("color: ${note.color}\n")
            append("group: \"$group\"\n")
            append("pinned: ${note.pinned}\n")
            append("updated: ${note.updated}\n")
            append("---\n")
            append(note.body)
        }
    }
}
