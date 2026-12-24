<script setup lang="ts">
import {
  Button, Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, Input,
} from '@ritornello/ui'
import { computed, ref, watch } from 'vue'
import {
  faultText, parseClockMs, targetText, type Choices, type CoverMode, type Explore, type Format, type Kind, type T,
  type Target, type Trim,
} from './data'

/** A preset about to be downloaded, as the dialog names it. */
export interface Item {
  preset: number
  /** With its number, what the plugin checks the preset by. */
  url: string
  title: string
  kind: Kind
}

const props = defineProps<{
  t: T
  open: boolean
  /** The shares a download may go to. */
  targets: string[]
  /** What the last download used: preselected while its share is still there. */
  lastTarget: Target | null
  explore: Explore
  /** The presets selected, in order. */
  items: Item[]
  /** The name the plugin would give each preset, by its number. */
  defaultNames: Record<string, string>
  lastFormat: Format
  lastCover: CoverMode
  /** ffmpeg's version, null without it: mp3 and cutting are then not offered. */
  ffmpeg: string | null
  /** The command that installs ffmpeg. */
  ffmpegHint: string | null
}>()

const emit = defineEmits<{
  'update:open': [open: boolean]
  list: [target: Target]
  create: [target: Target, name: string]
  confirm: [target: Target, choices: Choices]
}>()

const root = ref('')
const path = ref<string[]>([])
const newName = ref('')
const format = ref<Format>('original')
const cover = ref<CoverMode>('separate')
const names = ref<Record<string, string>>({})
/** The times typed for each single video's cut, as typed. */
const cuts = ref<Record<string, { start: string; end: string }>>({})

/**
 * A folder asked for and not yet confirmed: the dialog enters it once the
 * plugin lists it in its parent (the creation went through), never before.
 */
const creating = ref<{ target: Target; name: string } | null>(null)

const current = computed<Target>(() => ({ root: root.value, path: path.value.join('/') }))

/** The listing of the folder the dialog is on, not that of one it left. */
const listed = computed(() => {
  const l = props.explore.listing
  if (!l || l.target.root !== current.value.root || l.target.path !== current.value.path) return null
  return l.names
})

/**
 * Two steps: where (the share and the folder), then how (format, cover,
 * names). Browsing and choosing are apart, each with the room it needs.
 */
const step = ref<'where' | 'options'>('where')

const hasPlaylist = computed(() => props.items.some((i) => i.kind === 'playlist'))
const videos = computed(() => props.items.filter((i) => i.kind === 'video'))

/**
 * Each video's cut, read: the part kept, `null` for the whole, or what is
 * wrong with what was typed. Without ffmpeg nothing typed counts: the
 * fields are disabled, and the plugin would refuse a cut anyway.
 */
const cutOf = computed(() => {
  const read: Record<string, Trim | null | 'invalid' | 'order'> = {}
  for (const i of videos.value) {
    const typed = cuts.value[String(i.preset)] ?? { start: '', end: '' }
    const start = parseClockMs(typed.start)
    const end = parseClockMs(typed.end)
    let cut: Trim | null | 'invalid' | 'order'
    if (!props.ffmpeg) cut = null
    else if (start === undefined || end === undefined) cut = 'invalid'
    else if (end !== null && end <= (start ?? 0)) cut = 'order'
    else if (!start && end === null) cut = null
    else cut = { ...(start ? { start_ms: start } : {}), ...(end !== null ? { end_ms: end } : {}) }
    read[String(i.preset)] = cut
  }
  return read
})

const cutsValid = computed(() => Object.values(cutOf.value).every((c) => c !== 'invalid' && c !== 'order'))

function look(): void {
  newName.value = ''
  creating.value = null
  emit('list', current.value)
}

// Opened: on the first step, at the last target when its share is still offered, else the first
// share. `lastTarget` only ever names a share that is in `targets` (the
// plugin drops it otherwise), but the page does not rely on that alone. The
// format and cover are the last ones (mp3 only while ffmpeg is there), the
// names the plugin's.
watch(
  () => props.open,
  (open) => {
    if (!open) return
    step.value = 'where'
    format.value = props.lastFormat === 'mp3' && !props.ffmpeg ? 'original' : props.lastFormat
    // The folder's picture is a playlist's choice: offered with one only.
    cover.value = props.lastCover === 'folder' && !hasPlaylist.value ? 'separate' : props.lastCover
    names.value = Object.fromEntries(props.items.map((i) => [String(i.preset), props.defaultNames[String(i.preset)] ?? '']))
    // A cut is one video's, never remembered: each download starts whole.
    cuts.value = Object.fromEntries(props.items.map((i) => [String(i.preset), { start: '', end: '' }]))
    if (!props.targets.length) return
    const last = props.lastTarget
    if (last && props.targets.includes(last.root)) {
      root.value = last.root
      path.value = last.path ? last.path.split('/') : []
    } else {
      root.value = props.targets[0]!
      path.value = []
    }
    look()
  },
  { immediate: true },
)

// The folder just created: entered once its parent's listing names it, which
// is the plugin's confirmation. A refusal (an error, or a listing without
// it) forgets it.
watch(
  () => props.explore,
  (e) => {
    const c = creating.value
    if (!c || e.busy) return
    if (e.error) {
      creating.value = null
      return
    }
    const l = e.listing
    if (!l || l.target.root !== c.target.root || l.target.path !== c.target.path) return
    if (current.value.root !== c.target.root || current.value.path !== c.target.path) return
    creating.value = null
    if (l.names.includes(c.name)) descend(c.name)
  },
  { deep: true },
)

function chooseShare(name: string): void {
  root.value = name
  path.value = []
  look()
}

function descend(name: string): void {
  path.value = [...path.value, name]
  look()
}

function up(): void {
  path.value = path.value.slice(0, -1)
  look()
}

function create(): void {
  const name = newName.value.trim()
  if (!name) return
  creating.value = { target: { ...current.value }, name }
  emit('create', current.value, name)
  newName.value = ''
}

function confirm(): void {
  const chosen: Record<string, string> = {}
  for (const i of props.items) chosen[String(i.preset)] = names.value[String(i.preset)] ?? ''
  const trims: Record<string, Trim> = {}
  for (const [preset, cut] of Object.entries(cutOf.value)) {
    if (cut && typeof cut === 'object') trims[preset] = cut
  }
  emit('confirm', current.value, { format: format.value, cover: cover.value, names: chosen, trims })
}

const FORMATS: Format[] = ['original', 'm4a', 'mp3']
/** A playlist may also leave its tracks to its folder's picture. */
const covers = computed<CoverMode[]>(() => (hasPlaylist.value ? ['embedded', 'separate', 'folder'] : ['embedded', 'separate']))

function coverLabel(c: CoverMode): string {
  switch (c) {
    case 'embedded':
      return props.t('cover_embedded')
    case 'folder':
      return props.t('cover_folder')
    default:
      return props.t('cover_separate')
  }
}

function formatLabel(f: Format): string {
  switch (f) {
    case 'm4a':
      return props.t('format_m4a')
    case 'mp3':
      return props.t('format_mp3')
    default:
      return props.t('format_original')
  }
}
</script>

<template>
  <Dialog :open="open" @update:open="emit('update:open', $event)">
    <!-- A click outside does not close it: it would lose the names typed, the folder and the choices
         to a slip of the finger. The cross, the button and Escape do. -->
    <DialogContent class="sm:max-w-lg" @interact-outside.prevent>
      <DialogHeader>
        <DialogTitle>{{ t('dlg_download_title') }}</DialogTitle>
        <DialogDescription data-step :data-step-name="step">
          {{ step === 'where' ? t('dlg_step_where') : t('dlg_step_options') }}
        </DialogDescription>
      </DialogHeader>

      <!-- Step 1: where. The share, then one framed browser — the path on
           top, the folders, and the new folder at its foot — so that what
           is being browsed reads as one block, apart from everything else. -->
      <div v-if="step === 'where'" class="min-w-0 max-h-[65vh] space-y-4 overflow-y-auto" data-step-where>
        <section class="space-y-2">
          <h3 class="text-sm font-medium">{{ t('share_label') }}</h3>
          <div class="flex flex-wrap gap-2">
            <Button
              v-for="name in targets"
              :key="name"
              size="sm"
              :variant="name === root ? 'default' : 'outline'"
              :aria-pressed="name === root"
              :data-share="name"
              @click="chooseShare(name)"
            >
              {{ name }}
            </Button>
          </div>
        </section>

        <section class="space-y-2">
          <h3 class="text-sm font-medium">{{ t('folders_label') }}</h3>
          <div class="overflow-hidden rounded-md border">
            <div class="flex items-center gap-2 border-b bg-muted/50 px-2 py-1.5 text-sm">
              <Button
                variant="ghost"
                size="sm"
                data-up
                :disabled="!path.length"
                :title="t('btn_up')"
                :aria-label="t('btn_up')"
                @click="up"
              >
                ↑
              </Button>
              <span class="min-w-0 truncate font-medium" data-where :title="targetText(current)">
                {{ path.length ? targetText(current) : `${root} — ${t('folder_top')}` }}
              </span>
            </div>

            <div class="max-h-56 min-h-24 overflow-y-auto p-1">
              <p v-if="explore.error" class="p-2 text-sm text-destructive" role="alert" data-explore-error>
                {{ faultText(t, explore.error) }}
              </p>
              <p v-else-if="listed === null" class="p-2 text-sm text-muted-foreground" role="status">{{ t('loading') }}</p>
              <p v-else-if="!listed.length" class="p-2 text-sm text-muted-foreground">{{ t('no_folders') }}</p>
              <ul v-else class="space-y-0.5">
                <li v-for="n in listed" :key="n">
                  <Button variant="ghost" size="sm" class="w-full justify-start" :data-dir="n" @click="descend(n)">
                    <span aria-hidden="true">📁</span>
                    <span class="truncate">{{ n }}</span>
                  </Button>
                </li>
              </ul>
            </div>

            <div class="flex items-center gap-2 border-t p-2">
              <Input
                v-model="newName"
                class="flex-1"
                data-new-folder
                :placeholder="t('new_folder_placeholder')"
                @keydown.enter="create"
              />
              <Button variant="secondary" data-create-folder :disabled="!newName.trim() || explore.busy" @click="create">
                {{ t('btn_new_folder') }}
              </Button>
            </div>
          </div>
          <!-- Always shown, one line: a folder with a `$` is not offered, and
               the operator who made one by hand elsewhere would look for it
               here. -->
          <p class="text-xs text-muted-foreground" data-dollar-note>{{ t('dollar_note') }}</p>
        </section>
      </div>

      <!-- Step 2: how. The destination stays in sight, one click from being
           changed; each choice has its label above its buttons, which share
           the width equally instead of wrapping one by one. -->
      <div v-else class="min-w-0 max-h-[65vh] space-y-4 overflow-y-auto" data-step-options>
        <div class="flex items-center gap-2 rounded-md border bg-muted/50 px-3 py-2 text-sm">
          <span class="text-muted-foreground">{{ t('destination_label') }}</span>
          <span class="min-w-0 flex-1 truncate font-medium" data-destination :title="targetText(current)">
            {{ path.length ? targetText(current) : `${root} — ${t('folder_top')}` }}
          </span>
          <Button variant="ghost" size="sm" data-change-target @click="step = 'where'">{{ t('btn_change') }}</Button>
        </div>

        <section class="min-w-0 space-y-2">
          <h3 class="text-sm font-medium">{{ t('format_label') }}</h3>
          <!-- One column on a phone: three side by side leave each label about
               a hundred pixels, and "Tel que le site le donne" wrapped over
               the next line. Side by side again from `md`. -->
          <div class="grid grid-cols-1 gap-2 md:grid-cols-3">
            <Button
              v-for="f in FORMATS"
              :key="f"
              size="sm"
              class="w-full max-md:h-auto max-md:min-h-9 max-md:whitespace-normal"
              :variant="f === format ? 'default' : 'outline'"
              :aria-pressed="f === format"
              :data-format="f"
              :disabled="f === 'mp3' && !ffmpeg"
              @click="format = f"
            >
              {{ formatLabel(f) }}
            </Button>
          </div>
          <p v-if="format === 'm4a'" class="text-xs text-muted-foreground" data-format-help>{{ t('format_m4a_help') }}</p>
          <p v-if="!ffmpeg" class="text-xs text-muted-foreground" data-mp3-unavailable>
            {{ t('format_mp3_unavailable', { command: ffmpegHint ?? '' }) }}
          </p>
        </section>

        <section class="min-w-0 space-y-2" data-cover-choice>
          <h3 class="text-sm font-medium">{{ t('cover_label') }}</h3>
          <!-- Three choices are stacked: side by side their labels would not fit. -->
          <div class="grid grid-cols-1 gap-2" :class="covers.length > 2 ? '' : 'md:grid-cols-2'" data-cover-choices>
            <Button
              v-for="c in covers"
              :key="c"
              size="sm"
              class="w-full max-md:h-auto max-md:min-h-9 max-md:whitespace-normal"
              :variant="cover === c ? 'default' : 'outline'"
              :aria-pressed="cover === c"
              :data-cover="c"
              @click="cover = c"
            >
              {{ coverLabel(c) }}
            </Button>
          </div>
          <p class="text-xs text-muted-foreground" data-cover-help>
            {{ hasPlaylist ? t('cover_help_playlist') : t('cover_help') }}
          </p>
          <p v-if="cover === 'folder' && videos.length" class="text-xs text-muted-foreground" data-cover-folder-video>
            {{ t('cover_help_folder_video') }}
          </p>
        </section>

        <section v-if="items.length" class="min-w-0 space-y-2">
          <h3 class="text-sm font-medium">{{ t('names_label') }}</h3>
          <div v-for="i in items" :key="i.preset" class="space-y-1 text-sm">
            <label class="block space-y-1">
              <span class="block truncate text-muted-foreground">{{ i.title }}</span>
              <Input
                v-model="names[String(i.preset)]"
                :data-name="i.preset"
                :placeholder="i.kind === 'video' ? t('name_video_hint') : t('name_playlist_hint')"
                :title="i.kind === 'video' ? t('name_video_hint') : t('name_playlist_hint')"
              />
            </label>
            <!-- A single video only: a playlist is never cut. -->
            <div v-if="i.kind === 'video' && cuts[String(i.preset)]" class="flex min-w-0 flex-wrap items-center gap-2" :data-trim="i.preset">
              <span class="shrink-0 text-muted-foreground">{{ t('trim_from') }}</span>
              <Input
                v-model="cuts[String(i.preset)]!.start"
                class="w-24 max-md:w-28"
                :data-trim-start="i.preset"
                :disabled="!ffmpeg"
                :placeholder="t('trim_start_placeholder')"
                :aria-label="`${t('trim_from')} (${i.title})`"
              />
              <span class="shrink-0 text-muted-foreground">{{ t('trim_to') }}</span>
              <Input
                v-model="cuts[String(i.preset)]!.end"
                class="w-24 max-md:w-28"
                :data-trim-end="i.preset"
                :disabled="!ffmpeg"
                :placeholder="t('trim_end_placeholder')"
                :aria-label="`${t('trim_to')} (${i.title})`"
              />
            </div>
            <p
              v-if="cutOf[String(i.preset)] === 'invalid' || cutOf[String(i.preset)] === 'order'"
              class="text-xs text-destructive"
              role="alert"
              :data-trim-error="i.preset"
            >
              {{ cutOf[String(i.preset)] === 'invalid' ? t('trim_invalid') : t('trim_order') }}
            </p>
          </div>
          <template v-if="videos.length">
            <p v-if="ffmpeg" class="text-xs text-muted-foreground" data-trim-help>{{ t('trim_help') }}</p>
            <p v-else class="text-xs text-muted-foreground" data-trim-unavailable>
              {{ t('trim_unavailable', { command: ffmpegHint ?? '' }) }}
            </p>
          </template>
        </section>
      </div>

      <div class="flex min-w-0 flex-wrap justify-end gap-2">
        <template v-if="step === 'where'">
          <Button variant="ghost" data-cancel @click="emit('update:open', false)">{{ t('btn_cancel') }}</Button>
          <Button data-next :disabled="!root" @click="step = 'options'">{{ t('btn_next') }}</Button>
        </template>
        <template v-else>
          <Button variant="ghost" data-back @click="step = 'where'">{{ t('btn_back') }}</Button>
          <Button data-download-here :disabled="!root || !cutsValid" @click="confirm">
            {{ t('btn_download_here') }}
          </Button>
        </template>
      </div>
    </DialogContent>
  </Dialog>
</template>
