package io.github.dantemorrigan.cotes

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NoteSortTest {
    @Test fun movingFilteredPinsPreservesHiddenNotesAndNeverPromotesUnpinned() {
        val notes = listOf("a", "b", "c", "d").mapIndexed { i, id ->
            Note(id, title = id, created = i.toLong(), pinned = id != "d")
        }
        val order = notes.movePin("a", "c")!!
        assertEquals(listOf("b", "c", "a"), order)
        assertNull(notes.movePin("a", "d"))
        assertNull(notes.movePin("b", "b"))
        val changed = notes.map { if (it.id == "b") it.copy(pinned = false) else it }
        assertEquals(listOf("c", "a", "d", "b"), NoteSort.NEWEST.sorted(changed, order).map { it.id })
    }

    @Test fun directionsAndDatesMatchDesktop() {
        val notes = listOf(Note("1", "Яблоко", created = 1, updated = 7),
            Note("2", "Журнал", created = 3, updated = 4), Note("3", "Ёлка", created = 2, updated = 6))
        val expected = listOf("231", "132", "132", "231", "321", "123")
        assertEquals(expected, NoteSort.entries.map { mode ->
            mode.sorted(notes, emptyList()).joinToString("") { it.id }
        })
    }
}
