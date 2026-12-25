package io.github.dantemorrigan.cotes.ui

import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.testTag
import io.github.dantemorrigan.cotes.NoteSort
import io.github.dantemorrigan.cotes.R
import io.github.dantemorrigan.cotes.SettingsRepository

@Composable
internal fun SortMenu(repo: SettingsRepository) {
    var open by remember { mutableStateOf(false) }
    val settings by repo.settings.collectAsState()
    Box {
        IconButton(onClick = { open = true }) {
            Icon(painterResource(R.drawable.ic_sort), stringResource(R.string.sort_notes))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            NoteSort.entries.forEach { mode ->
                DropdownMenuItem(
                    text = { Text(stringResource(mode.title)) },
                    leadingIcon = { RadioButton(settings.sort == mode, onClick = null) },
                    onClick = {
                        repo.update { it.copy(sort = mode) }
                        open = false
                    },
                )
            }
            if (settings.pinOrder.isNotEmpty()) {
                HorizontalDivider()
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.sort_manual)) },
                    leadingIcon = { Checkbox(settings.manualPins, onCheckedChange = null) },
                    onClick = {
                        repo.update { it.copy(manualPins = !it.manualPins) }
                        open = false
                    },
                )
            }
        }
    }
}

@Composable
internal fun PinHandle(
    targets: List<String>,
    index: Int,
    state: LazyListState,
    highlight: (String?) -> Unit,
    move: (String, String) -> Unit,
) {
    val id = targets[index]
    val currentMove by rememberUpdatedState(move)
    val up = stringResource(R.string.pin_up)
    val down = stringResource(R.string.pin_down)
    DisposableEffect(id, targets) { onDispose { highlight(null) } }
    Box(
        Modifier.size(44.dp).testTag("drag-$id")
            .semantics {
                customActions = listOfNotNull(
                    targets.getOrNull(index - 1)?.let { CustomAccessibilityAction(up) { move(id, it); true } },
                    targets.getOrNull(index + 1)?.let { CustomAccessibilityAction(down) { move(id, it); true } },
                )
            }
            .pointerInput(id, targets) {
                var y = 0f
                var target: String? = null
                detectVerticalDragGestures(
                    onDragStart = {
                        val row = state.layoutInfo.visibleItemsInfo.firstOrNull { it.key == id }
                        y = row?.let { it.offset + it.size / 2f } ?: Float.NaN
                        target = null
                    },
                    onDragCancel = { highlight(null) },
                    onDragEnd = {
                        highlight(null)
                        target?.let { currentMove(id, it) }
                    },
                ) { change, delta ->
                    change.consume()
                    y += delta
                    val row = state.layoutInfo.visibleItemsInfo.firstOrNull {
                        it.index < targets.size && y >= it.offset && y < it.offset + it.size
                    }
                    target = (row?.key as? String)?.takeUnless { it == id }
                    highlight(target)
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.ic_drag), stringResource(R.string.reorder_pin),
            tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
