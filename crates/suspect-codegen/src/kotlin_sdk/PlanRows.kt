package __PACKAGE__

import java.util.concurrent.atomic.AtomicReferenceArray

/** A plan file of this package. It is ordinary JSON with a line for each member,
 * and a line for each entry of the long lists. Only the entries that a program
 * needs are parsed, so a large contract does not slow down the first call.
 */
internal class PlanRows(file: String) {
    private val bytes: ByteArray = Json.shipped(file)
    private val starts: IntArray
    private val lists = mutableMapOf<String, IntRange>()
    /** The members that are not lists of rows. */
    val members: JsonObject
    init {
        val lines = IntArray(1 + bytes.count { it == NEWLINE })
        var line = 0
        for (at in bytes.indices) if (bytes[at] == NEWLINE) lines[++line] = at + 1
        starts = lines
        val single = linkedMapOf<String, JsonValue>()
        // The first line opens the document and the last one closes it.
        val last = starts.size - 2
        line = 1
        while (line < last) {
            val text = text(line)
            if (text.endsWith('[')) {
                val first = line + 1
                do line++ while (bytes[starts[line]] != ']'.code.toByte())
                // The names of the lists are plain words: "name":[
                lists[text.substring(1, text.length - 3)] = first until line
            } else single.putAll((Json.metadata("{$text}") as JsonObject).values)
            line++
        }
        members = JsonObject(single)
    }
    /** The text of a line, without the comma to the next one. */
    private fun text(line: Int): String {
        val end = starts[line + 1] - 1
        return String(bytes, starts[line], end - starts[line] - (if (bytes[end - 1] == ','.code.toByte()) 1 else 0), Charsets.UTF_8)
    }
    /** The entries of a list. An entry is parsed on first use and then stays the same object. */
    fun <T : JsonValue> list(name: String, read: (JsonValue) -> T): List<T> {
        val lines = lists.getValue(name)
        val known = AtomicReferenceArray<T>(lines.count())
        return object : AbstractList<T>() {
            override val size: Int get() = known.length()
            override fun get(index: Int): T = known.get(index) ?: run {
                known.compareAndSet(index, null, read(Json.metadata(text(lines.first + index))))
                known.get(index)
            }
        }
    }
    private companion object { const val NEWLINE: Byte = 10 }
}
