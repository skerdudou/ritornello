<script setup lang="ts">
import { computed, inject, ref } from "vue"
import { REORDER_DISABLED } from "./context"

/**
 * The ⠿ grip a row is dragged by -- the only place a drag can start.
 *
 * `aria-hidden`: dragging is a pointer gesture with nothing to announce; a
 * screen reader would only read a braille glyph.
 *
 * `touch-pan-y`, not `touch-none`: a finger that swipes from the handle
 * scrolls the page like anywhere else. The row is only grabbed after a 0.4 s
 * hold (`delay` in ReorderList.vue), and moving first cancels the grab, so a
 * swipe never reaches Sortable; once a row is grabbed, Sortable cancels the
 * moves that follow (its `touchmove` listener is not passive), and the page
 * stays put under the dragged row. `touch-none` predates the hold: when a
 * touch grabbed at once, the handle had to refuse to scroll, and a thumb
 * starting on it to scroll the page did nothing at all. `select-none` and
 * `-webkit-touch-callout:none` keep a long press from selecting the glyph or
 * opening iOS's callout instead of grabbing the row.
 *
 * The doc lives here and not above the template on purpose: an HTML comment
 * before the root element gives the component two root nodes, and the
 * fallthrough `title` would land nowhere.
 */
const disabled = inject(REORDER_DISABLED, ref(false))

const classes = computed(() => [
  "inline-flex h-9 w-7 items-center justify-center select-none touch-pan-y [-webkit-touch-callout:none] text-muted-foreground",
  disabled.value ? "cursor-not-allowed opacity-40" : "cursor-grab active:cursor-grabbing",
])
</script>

<template>
  <span data-reorder-handle aria-hidden="true" :class="classes">⠿</span>
</template>
