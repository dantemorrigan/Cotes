package io.github.dantemorrigan.cotes

import androidx.annotation.StringRes

enum class NoteSort(@StringRes val title: Int) {
    NEWEST(R.string.sort_newest),
    OLDEST(R.string.sort_oldest),
    RECENT(R.string.sort_recent),
    LEAST(R.string.sort_least),
    TITLE(R.string.sort_title),
    REVERSE(R.string.sort_reverse);

    fun date(note: Note) = if (this == NEWEST || this == OLDEST) note.created else note.updated

    fun sorted(notes: List<Note>, pins: List<String>): List<Note> {
        val ranks = pins.withIndex().associate { it.value to it.index }
        val groups = compareByDescending<Note> { it.pinned }
            .thenBy { if (it.pinned) ranks[it.id] ?: Int.MAX_VALUE else Int.MAX_VALUE }
        val order = when (this) {
            NEWEST, OLDEST -> compareBy<Note> { it.created }
            RECENT, LEAST -> compareBy<Note> { it.updated }.thenBy { it.created }
            TITLE, REVERSE -> {
                val titles = notes.associate { it.id to it.displayTitle.lowercase().replace('ё', 'е') }
                compareBy { titles[it.id] }
            }
        }
        val descending = this == NEWEST || this == RECENT || this == REVERSE
        return notes.sortedWith(groups.then(if (descending) order.reversed() else order))
    }
}

// Move within the complete list, including pins hidden by search.
fun List<Note>.movePin(from: String, to: String): List<String>? {
    val ids = takeWhile { it.pinned }.map { it.id }.toMutableList()
    val a = ids.indexOf(from)
    val b = ids.indexOf(to)
    if (a < 0 || b < 0 || a == b) return null
    ids.add(b, ids.removeAt(a))
    return ids
}
