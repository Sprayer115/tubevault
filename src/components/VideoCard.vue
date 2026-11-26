<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import {
  AudioLines,
  Check,
  CheckCircle2,
  ChevronRight,
  Circle,
  ExternalLink,
  FileVideo,
  FolderOpen,
  Link2,
  ListPlus,
  MoreHorizontal,
  Play,
  RefreshCw,
  Trash2,
} from 'lucide-vue-next'
import type { Video } from '../types/tubevault'
import { formatBytes, formatDuration } from '../composables/useFormatters'

const props = withDefaults(defineProps<{
  video: Video
  layout?: 'grid' | 'list'
}>(), { layout: 'grid' })

const emit = defineEmits<{
  play: [video: Video]
  watched: [video: Video, watched: boolean]
  collections: [video: Video]
  link: [video: Video]
  optimize: [video: Video]
  reveal: [video: Video]
  external: [video: Video]
  delete: [video: Video]
}>()

const menuOpen = ref(false)
const root = useTemplateRef<HTMLElement>('root')
const triggerBtn = useTemplateRef<HTMLButtonElement>('triggerBtn')
const watchPercent = computed(() => props.video.durationSec > 0
  ? Math.min(100, (props.video.watchPositionSec / props.video.durationSec) * 100)
  : 0)
// Spiegelt die Regel aus ADR-0004: Nicht-MP4-Container oder Codecs ohne Hardware-/Systemdecoder (AV1) brauchen Umwandlung.
const needsOptimization = computed(() => {
  if (props.video.mediaType !== 'video') return false
  const path = props.video.filePath.toLowerCase()
  const codec = (props.video.videoCodec ?? '').toLowerCase()
  return !path.endsWith('.mp4') || codec.startsWith('av01') || codec === 'av1'
})

function action(callback: () => void): void {
  menuOpen.value = false
  callback()
}

async function toggleMenuFromTrigger(event: MouseEvent): Promise<void> {
  menuOpen.value = !menuOpen.value
  if (menuOpen.value && event.detail === 0) {
    await nextTick()
    root.value?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus()
  }
}

function onCardFocusOut(event: FocusEvent): void {
  if (menuOpen.value && root.value && !root.value.contains(event.relatedTarget as Node | null)) {
    menuOpen.value = false
  }
}

function onMenuKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    event.preventDefault()
    menuOpen.value = false
    triggerBtn.value?.focus()
    return
  }
  if (event.key === 'Tab') {
    menuOpen.value = false
    return
  }
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return
  event.preventDefault()
  const buttons = Array.from(root.value?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])
  if (buttons.length === 0) return
  const current = buttons.indexOf(document.activeElement as HTMLButtonElement)
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1 : event.key === 'ArrowDown' ? (current + 1) % buttons.length : (current - 1 + buttons.length) % buttons.length
  buttons.forEach((button, index) => { button.tabIndex = index === next ? 0 : -1 })
  buttons[next]?.focus()
}

function onTriggerKeydown(event: KeyboardEvent): void {
  if (event.key !== 'ArrowDown' && event.key !== 'F10' && event.key !== 'ContextMenu') return
  if (event.key === 'F10' && !event.shiftKey) return
  event.preventDefault()
  menuOpen.value = true
  requestAnimationFrame(() => root.value?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus())
}

function outsideClick(event: PointerEvent): void {
  if (menuOpen.value && root.value && !root.value.contains(event.target as Node)) menuOpen.value = false
}

onMounted(() => document.addEventListener('pointerdown', outsideClick))
onBeforeUnmount(() => document.removeEventListener('pointerdown', outsideClick))
</script>

<template>
  <article
    ref="root"
    class="group relative min-w-0"
    :class="layout === 'list' ? 'flex items-center gap-4 rounded-xl border border-zinc-200 bg-white p-2.5 hover:border-zinc-300 dark:border-zinc-800 dark:bg-zinc-900 dark:hover:border-zinc-700' : ''"
    @contextmenu.prevent="menuOpen = !menuOpen"
    @focusout="onCardFocusOut"
  >
    <button
      type="button"
      class="relative block shrink-0 overflow-hidden rounded-xl bg-zinc-200 text-left shadow-sm ring-1 ring-zinc-950/5 transition-transform duration-150 group-hover:-translate-y-0.5 dark:bg-zinc-800 dark:ring-white/10"
      :class="layout === 'list' ? 'aspect-video w-40 rounded-lg group-hover:translate-y-0' : 'aspect-video w-full'"
      :aria-label="`${video.title} abspielen`"
      data-testid="play-video"
      @click="emit('play', video)"
    >
      <img v-if="video.thumbnailUrl" :src="video.thumbnailUrl" alt="" class="absolute inset-0 size-full object-cover" loading="lazy" />
      <span v-else class="absolute inset-0 flex items-center justify-center bg-gradient-to-br from-zinc-700 via-zinc-800 to-zinc-950 text-zinc-400">
        <AudioLines v-if="video.mediaType === 'audio'" :size="layout === 'list' ? 24 : 34" aria-hidden="true" />
        <FileVideo v-else :size="layout === 'list' ? 24 : 34" aria-hidden="true" />
      </span>
      <span class="absolute inset-0 bg-gradient-to-t from-black/45 via-transparent to-black/5 opacity-70" />
      <span class="absolute inset-0 flex items-center justify-center opacity-0 transition-opacity duration-150 group-hover:opacity-100">
        <span class="flex size-10 items-center justify-center rounded-full bg-white/95 text-zinc-950 shadow-lg"><Play :size="17" fill="currentColor" class="ml-0.5" aria-hidden="true" /></span>
      </span>
      <span class="absolute bottom-2 right-2 flex items-center gap-1">
        <span class="badge bg-black/75 text-white backdrop-blur-sm">{{ formatDuration(video.durationSec) }}</span>
      </span>
      <span class="absolute left-2 top-2 flex flex-wrap gap-1">
        <span class="badge bg-black/75 uppercase text-white backdrop-blur-sm">{{ video.qualityLabel }}</span>
        <span v-if="!video.isManagedFile" class="badge bg-white/90 text-zinc-700"><Link2 :size="9" aria-hidden="true" /> Verlinkt</span>
      </span>
      <span v-if="video.watched" class="absolute right-2 top-2 flex size-5 items-center justify-center rounded-full bg-emerald-500 text-white shadow-sm" title="Gesehen">
        <Check :size="12" stroke-width="3" aria-hidden="true" /><span class="sr-only">Gesehen</span>
      </span>
      <span class="absolute inset-x-0 bottom-0 h-[3px] bg-black/25">
        <span class="block h-full bg-rose-500" data-testid="watch-progress" :style="{ width: `${watchPercent}%` }" />
      </span>
    </button>

    <div class="relative min-w-0" :class="layout === 'grid' ? 'px-0.5 pb-2 pt-3' : 'flex-1 py-1'">
      <div class="flex items-start gap-1">
        <div class="min-w-0 flex-1">
          <h3 class="line-clamp-2 text-[13px] font-medium leading-[1.35] tracking-[-0.005em] text-zinc-900 dark:text-zinc-100" :title="video.title">{{ video.title }}</h3>
          <p class="mt-1 truncate text-[11px] text-zinc-500 dark:text-zinc-400">{{ video.channel }}</p>
          <p v-if="layout === 'list'" class="mt-2 text-[11px] tabular-nums text-zinc-400 dark:text-zinc-500">{{ formatBytes(video.fileSizeBytes) }}<span v-if="!video.fileExists"> · Datei nicht gefunden</span></p>
        </div>
        <button ref="triggerBtn" type="button" class="icon-button -mr-1 -mt-1 size-7 shrink-0 opacity-60 hover:opacity-100 group-hover:opacity-100" :aria-label="`Aktionen für ${video.title}`" :aria-expanded="menuOpen" aria-haspopup="menu" @click.stop="toggleMenuFromTrigger" @keydown="onTriggerKeydown">
          <MoreHorizontal :size="17" aria-hidden="true" />
        </button>
      </div>

      <div v-if="menuOpen" class="absolute right-0 top-8 z-30 w-64 rounded-xl border border-zinc-200 bg-white p-1.5 text-[12px] shadow-xl dark:border-zinc-700 dark:bg-zinc-800" role="menu" :aria-label="`Aktionen für ${video.title}`" @keydown="onMenuKeydown">
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('play', video))"><Play :size="14" aria-hidden="true" /> Abspielen</button>
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('watched', video, !video.watched))">
          <CheckCircle2 v-if="!video.watched" :size="14" aria-hidden="true" /><Circle v-else :size="14" aria-hidden="true" />
          Als {{ video.watched ? 'ungesehen' : 'gesehen' }} markieren
        </button>
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('collections', video))"><ListPlus :size="14" aria-hidden="true" /> Sammlungen zuweisen</button>
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('link', video))"><Link2 :size="14" aria-hidden="true" /> YouTube-URL {{ video.sourceUrl ? 'aktualisieren' : 'verknüpfen' }}</button>
        <button v-if="needsOptimization" type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('optimize', video))"><RefreshCw :size="14" aria-hidden="true" /> Als MP4 optimieren</button>
        <div class="my-1 border-t border-zinc-100 dark:border-zinc-700" />
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('reveal', video))"><FolderOpen :size="14" aria-hidden="true" /> Im Finder zeigen</button>
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-zinc-100 dark:hover:bg-zinc-700" role="menuitem" @click="action(() => emit('external', video))"><ExternalLink :size="14" aria-hidden="true" /> In externem Player öffnen</button>
        <div class="my-1 border-t border-zinc-100 dark:border-zinc-700" />
        <button type="button" class="flex min-h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-rose-600 hover:bg-rose-50 dark:text-rose-400 dark:hover:bg-rose-950/40" role="menuitem" data-testid="delete-video" @click="action(() => emit('delete', video))"><Trash2 :size="14" aria-hidden="true" /> Löschen <ChevronRight :size="12" class="ml-auto" aria-hidden="true" /></button>
      </div>
    </div>
  </article>
</template>
