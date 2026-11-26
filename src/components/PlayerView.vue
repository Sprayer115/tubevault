<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
import {
  AlertTriangle,
  ArrowLeft,
  AudioLines,
  Check,
  ChevronLeft,
  ExternalLink,
  FolderOpen,
  ListVideo,
  Maximize,
  Minimize2,
  Pause,
  Play,
  RefreshCw,
  Volume2,
  VolumeX,
  X,
  LoaderCircle,
} from 'lucide-vue-next'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'
import type { Chapter, Video } from '../types/tubevault'
import { formatDuration } from '../composables/useFormatters'
import { clampTime, HUD_IDLE_MS, shouldHideHud, shouldIgnorePlayerShortcut } from '../utils/player'
import MiniPlayer from './MiniPlayer.vue'

const props = withDefaults(defineProps<{
  video: Video
  mini?: boolean
}>(), { mini: false })

const vault = useTubeVault()
const emit = defineEmits<{
  minimize: []
  restore: []
  close: []
  progress: [video: Video]
}>()

const media = useTemplateRef<HTMLMediaElement>('media')
const stage = useTemplateRef<HTMLElement>('stage')
const chaptersDrawer = useTemplateRef<HTMLElement>('chaptersDrawer')
const chaptersBtn = useTemplateRef<HTMLButtonElement>('chaptersBtn')
const currentTime = ref(0)
const duration = ref(props.video.durationSec || 0)
const isPlaying = ref(false)
const volume = ref(1)
const muted = ref(false)
const playbackRate = ref(1)
const mediaError = ref(false)
const optimizing = ref(false)
const optimizePct = computed(() => Math.round(vault.optimizeProgress.value[props.video.id] ?? 0))
const chaptersOpen = ref(false)
const hoveredChapter = ref<Chapter | null>(null)
const hoverPosition = ref(0)
const hoverTime = ref(0)
const isFullscreen = ref(false)
const hudIdle = ref(false)
const hudFocused = ref(false)
let hudTimer: ReturnType<typeof setTimeout> | null = null
let lastProgressSave = 0
let saving = false
let pendingSave = false
let playerClosed = false
let hasUserSeeked = false
let activeSavePromise: Promise<void> | null = null

const hudHidden = computed(() => !props.mini && shouldHideHud({
  fullscreen: isFullscreen.value,
  playing: isPlaying.value,
  chaptersOpen: chaptersOpen.value,
  focusInside: hudFocused.value,
  idle: hudIdle.value,
}))

const hudClass = computed(() => hudHidden.value
  ? 'pointer-events-none opacity-0 transition-opacity duration-300 motion-reduce:transition-none'
  : 'opacity-100 transition-opacity duration-150 motion-reduce:transition-none')

const speeds = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2]
const progressPercent = computed(() => duration.value > 0 ? Math.min(100, (currentTime.value / duration.value) * 100) : 0)
const watchedPercent = computed(() => props.video.durationSec > 0 ? Math.min(100, (props.video.watchPositionSec / props.video.durationSec) * 100) : 0)
const activeChapter = computed(() => props.video.chapters.find((chapter) => currentTime.value >= chapter.startSec && currentTime.value < chapter.endSec))

function element(): HTMLMediaElement | null {
  return media.value
}

async function togglePlayback(): Promise<void> {
  const mediaElement = element()
  if (!mediaElement || mediaError.value) return
  if (mediaElement.paused) {
    try {
      await mediaElement.play()
    } catch {
      isPlaying.value = mediaElement.paused ? false : isPlaying.value
    }
  } else {
    mediaElement.pause()
    isPlaying.value = false
  }
}

function seekTo(seconds: number): void {
  const mediaElement = element()
  const next = clampTime(seconds, duration.value)
  hasUserSeeked = true
  currentTime.value = next
  if (mediaElement) mediaElement.currentTime = next
}

function seekBy(delta: number): void {
  seekTo((element()?.currentTime ?? currentTime.value) + delta)
}

async function saveProgress(force = false): Promise<void> {
  if (playerClosed) return
  const videoId = props.video.id
  const seconds = currentTime.value
  const mediaDuration = duration.value
  const wasWatched = props.video.watched
  const now = Date.now()
  if (!force && now - lastProgressSave < 5000) return
  if ((seconds <= 0 && !hasUserSeeked) || videoId.length === 0) return
  if (saving) {
    pendingSave = true
    return
  }
  saving = true
  lastProgressSave = now
  const run = (async () => {
    try {
      const updated = await api.updateWatchProgress(videoId, seconds)
      if (props.video.id === videoId) emit('progress', updated)
      if (mediaDuration > 0 && seconds / mediaDuration >= 0.9 && !wasWatched) {
        const watched = await api.setVideoWatched(videoId, true)
        if (props.video.id === videoId) emit('progress', watched)
      }
    } catch {
      // Ein kurzer IPC-Aussetzer darf die Wiedergabe nicht unterbrechen.
    } finally {
      saving = false
      activeSavePromise = null
      if (pendingSave && !playerClosed) {
        pendingSave = false
        void saveProgress(true)
      }
    }
  })()
  activeSavePromise = run
  return run
}

function onLoadedMetadata(): void {
  const mediaElement = element()
  if (!mediaElement) return
  if (props.video.mediaType === 'video' && (props.video.width ?? 0) > 0 && mediaElement.readyState >= 1 && (mediaElement as HTMLVideoElement).videoWidth === 0) mediaError.value = true
  if (Number.isFinite(mediaElement.duration) && mediaElement.duration > 0) duration.value = mediaElement.duration
  if (props.video.watchPositionSec > 0 && props.video.watchPositionSec < duration.value - 1) {
    mediaElement.currentTime = props.video.watchPositionSec
    currentTime.value = props.video.watchPositionSec
  }
  mediaElement.playbackRate = playbackRate.value
  mediaElement.volume = volume.value
  mediaElement.muted = muted.value
  void togglePlayback()
}

function onTimeUpdate(): void {
  const mediaElement = element()
  if (!mediaElement) return
  currentTime.value = Number.isFinite(mediaElement.currentTime) ? mediaElement.currentTime : 0
  void saveProgress()
}

function onPause(): void {
  isPlaying.value = false
  if (!playerClosed) void saveProgress(true)
}

function onPlay(): void {
  isPlaying.value = true
}

function onEnded(): void {
  isPlaying.value = false
  currentTime.value = duration.value
  void saveProgress(true)
}

function onVolumeInput(event: Event): void {
  const mediaElement = element()
  volume.value = Number((event.target as HTMLInputElement).value)
  muted.value = volume.value === 0
  if (mediaElement) {
    mediaElement.volume = volume.value
    mediaElement.muted = muted.value
  }
}

function toggleMute(): void {
  const mediaElement = element()
  muted.value = !muted.value
  if (mediaElement) mediaElement.muted = muted.value
}

function changeSpeed(event: Event): void {
  const mediaElement = element()
  playbackRate.value = Number((event.target as HTMLSelectElement).value)
  if (mediaElement) mediaElement.playbackRate = playbackRate.value
}

function onScrub(event: Event): void {
  seekTo(Number((event.target as HTMLInputElement).value))
}

function clearHudTimer(): void {
  if (hudTimer !== null) {
    clearTimeout(hudTimer)
    hudTimer = null
  }
}

function wakeHud(): void {
  hudIdle.value = false
  clearHudTimer()
  if (isFullscreen.value && isPlaying.value && !chaptersOpen.value && !hudFocused.value) {
    hudTimer = setTimeout(() => {
      hudTimer = null
      hudIdle.value = true
    }, HUD_IDLE_MS)
  }
}

function syncFullscreen(): void {
  const fs = document.fullscreenElement
  isFullscreen.value = !!fs && !!stage.value && (fs === stage.value || stage.value.contains(fs))
}

function onHudFocusIn(): void {
  hudFocused.value = true
}

function onHudFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget
  if (next instanceof Node && (event.currentTarget as HTMLElement).contains(next)) return
  hudFocused.value = false
}

async function toggleFullscreen(): Promise<void> {
  const target = stage.value
  if (!target) return
  try {
    if (document.fullscreenElement) await document.exitFullscreen()
    else if (target.requestFullscreen) await target.requestFullscreen()
  } catch {
    // WKWebView kann Vollbild ablehnen; die Bühne bleibt fensterfüllend nutzbar.
  }
}

function onTimelineHover(event: MouseEvent): void {
  const target = event.currentTarget as HTMLElement
  const rect = target.getBoundingClientRect()
  if (rect.width <= 0 || duration.value <= 0) return
  const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width))
  hoverPosition.value = ratio * 100
  hoverTime.value = ratio * duration.value
  hoveredChapter.value = props.video.chapters.find((chapter) => hoverTime.value >= chapter.startSec && hoverTime.value < chapter.endSec) ?? null
}

function clearTimelineHover(): void {
  hoveredChapter.value = null
}

async function markWatched(): Promise<void> {
  try {
    const updated = await api.setVideoWatched(props.video.id, !props.video.watched)
    emit('progress', updated)
  } catch (error) {
    vault.notify(`Gesehen-Status konnte nicht geändert werden: ${error instanceof Error ? error.message : String(error)}`)
  }
}

async function reveal(): Promise<void> {
  await vault.revealVideo(props.video)
}

async function external(): Promise<void> {
  await vault.openExternal(props.video)
}

async function optimize(): Promise<void> {
  if (optimizing.value) return
  optimizing.value = true
  vault.optimizeProgress.value = { ...vault.optimizeProgress.value, [props.video.id]: 0 }
  try {
    const updated = await api.optimizeVideoToMp4(props.video.id)
    emit('progress', updated)
    mediaError.value = false
    vault.notify('MP4-Optimierung abgeschlossen. Das Video wird neu geladen.')
  } catch (error) {
    vault.notify(`Optimierung fehlgeschlagen: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    optimizing.value = false
    const { [props.video.id]: _done, ...rest } = vault.optimizeProgress.value
    vault.optimizeProgress.value = rest
  }
}

function handleShortcut(event: KeyboardEvent): void {
  if (props.mini || event.defaultPrevented || event.isComposing || shouldIgnorePlayerShortcut(event.target) || event.metaKey || event.ctrlKey || event.altKey) return
  const key = event.key.toLowerCase()
  if (chaptersOpen.value) {
    if (key === 'escape') {
      event.preventDefault()
      chaptersOpen.value = false
    }
    return
  }
  const target = event.target instanceof Element ? event.target : null
  if (key === ' ' && target?.closest('button, a')) return
  if (event.repeat && [' ', 'k', 'f', 'm'].includes(key)) return
  if (key === ' ' || key === 'k') {
    event.preventDefault()
    void togglePlayback()
  } else if (key === 'j' || event.key === 'ArrowLeft') {
    event.preventDefault()
    seekBy(-10)
  } else if (key === 'l' || event.key === 'ArrowRight') {
    event.preventDefault()
    seekBy(10)
  } else if (key === 'f') {
    event.preventDefault()
    void toggleFullscreen()
  } else if (key === 'm') {
    event.preventDefault()
    toggleMute()
  }
}

async function exitFullscreenIfNeeded(): Promise<void> {
  const fs = document.fullscreenElement
  if (fs && stage.value && (fs === stage.value || stage.value.contains(fs))) {
    try {
      await document.exitFullscreen()
    } catch {
      // Ignore fullscreen exit errors during teardown.
    }
  }
}

async function minimize(): Promise<void> {
  await exitFullscreenIfNeeded()
  await saveProgress(true)
  emit('minimize')
}

async function close(): Promise<void> {
  await exitFullscreenIfNeeded()
  element()?.pause()
  const finalPos = currentTime.value
  const videoId = props.video.id
  if (activeSavePromise) await activeSavePromise
  if ((finalPos > 0 || hasUserSeeked) && videoId.length > 0 && !playerClosed) {
    try {
      const updated = await api.updateWatchProgress(videoId, finalPos)
      emit('progress', updated)
    } catch {
      // Ignore transient save failure on close.
    }
  }
  playerClosed = true
  pendingSave = false
  emit('close')
}

watch(chaptersOpen, async (open, wasOpen) => {
  if (open === wasOpen) return
  await nextTick()
  if (open) chaptersDrawer.value?.focus()
  else chaptersBtn.value?.focus()
})

watch([isFullscreen, isPlaying, chaptersOpen, hudFocused], wakeHud)

onMounted(async () => {
  document.addEventListener('keydown', handleShortcut)
  document.addEventListener('keydown', wakeHud)
  document.addEventListener('fullscreenchange', syncFullscreen)
  syncFullscreen()
  await nextTick()
  if (!props.mini) stage.value?.focus()
  const mediaElement = element()
  if (mediaElement) {
    mediaElement.volume = volume.value
    mediaElement.muted = muted.value
    mediaElement.playbackRate = playbackRate.value
  }
})

watch(() => props.video.id, (id, previousId) => {
  if (id === previousId) return
  currentTime.value = 0
  duration.value = props.video.durationSec || 0
  mediaError.value = false
  isPlaying.value = false
  hasUserSeeked = false
})

onBeforeUnmount(() => {
  playerClosed = true
  pendingSave = false
  document.removeEventListener('keydown', handleShortcut)
  document.removeEventListener('keydown', wakeHud)
  document.removeEventListener('fullscreenchange', syncFullscreen)
  clearHudTimer()
  element()?.pause()
  void exitFullscreenIfNeeded()
})
</script>

<template>
  <div
    ref="stage"
    tabindex="-1"
    :class="mini ? 'pointer-events-none fixed bottom-20 right-0 -z-10 size-px overflow-hidden opacity-0' : ['fixed inset-0 z-40 flex flex-col bg-zinc-950 text-zinc-100 outline-none', hudHidden ? 'cursor-none' : '']"
    :data-hud-hidden="hudHidden ? 'true' : 'false'"
    data-testid="player-stage"
    @mousemove="wakeHud"
    @pointerdown="wakeHud"
    @touchstart.passive="wakeHud"
  >
    <header v-if="!mini" :class="[hudClass, isFullscreen ? 'absolute inset-x-0 top-0 bg-gradient-to-b from-zinc-950/90 to-transparent' : 'relative bg-zinc-950', 'z-20 flex shrink-0 items-center gap-3 border-b border-white/10 px-4 py-3']" data-testid="player-header" @focusin="onHudFocusIn" @focusout="onHudFocusOut">
      <button type="button" class="icon-button text-zinc-300 hover:bg-white/10 hover:text-white dark:text-zinc-300 dark:hover:bg-white/10" aria-label="Zurück zur Mediathek" @click="minimize"><ArrowLeft :size="19" /></button>
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-[14px] font-medium text-zinc-100">{{ video.title }}</h1>
        <p class="mt-0.5 truncate text-[11px] text-zinc-400">{{ video.channel }} · {{ video.qualityLabel }}</p>
      </div>
      <button type="button" class="button-ghost text-zinc-300 hover:bg-white/10 hover:text-white dark:text-zinc-300 dark:hover:bg-white/10" @click="minimize"><Minimize2 :size="14" /> <span class="hidden sm:inline">Als Mini-Player</span></button>
    </header>

    <div :class="mini ? 'hidden' : 'relative min-h-0 flex-1 overflow-hidden'">
      <div v-if="video.mediaType === 'audio'" class="absolute inset-0 flex items-center justify-center bg-[radial-gradient(circle_at_center,#3f3f46_0%,#18181b_45%,#09090b_100%)]">
        <div class="text-center">
          <img v-if="video.thumbnailUrl" :src="video.thumbnailUrl" alt="" class="mx-auto aspect-square max-h-[44vh] rounded-2xl object-cover shadow-2xl" />
          <span v-else class="mx-auto flex size-40 items-center justify-center rounded-3xl bg-white/5 text-zinc-500"><AudioLines :size="64" /></span>
          <p class="mt-5 text-[13px] text-zinc-400">{{ activeChapter?.title ?? 'Nur Audio' }}</p>
        </div>
      </div>

      <video
        v-if="video.mediaType === 'video'"
        ref="media"
        :key="`v-${video.filePath}`"
        class="size-full bg-black object-contain"
        :src="video.streamUrl"
        :poster="video.thumbnailUrl ?? undefined"
        preload="metadata"
        data-testid="player-media"
        @loadedmetadata="onLoadedMetadata"
        @timeupdate="onTimeUpdate"
        @pause="onPause"
        @play="onPlay"
        @ended="onEnded"
        @error="mediaError = true"
        @click="togglePlayback"
      />
      <audio
        v-else
        ref="media"
        :key="`a-${video.filePath}`"
        :src="video.streamUrl"
        preload="metadata"
        data-testid="player-media"
        @loadedmetadata="onLoadedMetadata"
        @timeupdate="onTimeUpdate"
        @pause="onPause"
        @play="onPlay"
        @ended="onEnded"
        @error="mediaError = true"
      />

      <div v-if="mediaError" class="absolute inset-x-4 top-4 z-30 mx-auto max-w-2xl rounded-xl border border-amber-500/30 bg-zinc-900/95 p-4 shadow-xl sm:inset-x-8" role="alert">
        <div class="flex items-start gap-3">
          <AlertTriangle :size="20" class="mt-0.5 shrink-0 text-amber-400" />
          <div class="min-w-0 flex-1">
            <h2 class="text-[14px] font-semibold">Dieses Format kann WKWebView nicht zuverlässig abspielen</h2>
            <p class="mt-1.5 text-[12px] leading-5 text-zinc-400">AV1 (auf Macs ohne AV1-Decoder), MKV/WebM-Container oder Opus-Ton können zu schwarzem Bild, fehlendem Ton oder fehlerhaftem Seeking führen. Öffne die Originaldatei extern oder optimiere sie als MP4 (bei passendem Video-Codec dauert das nur Sekunden).</p>
            <div class="mt-3 flex flex-wrap gap-2">
              <button type="button" class="button-secondary border-white/15 bg-white/10 text-white hover:bg-white/20 dark:border-white/15 dark:bg-white/10 dark:text-white" @click="external"><ExternalLink :size="13" /> In externem Player öffnen</button>
              <button type="button" class="button-primary" @click="optimize" :disabled="optimizing"><LoaderCircle v-if="optimizing" :size="13" class="animate-spin" /><RefreshCw v-else :size="13" /> {{ optimizing ? `Optimiere … ${optimizePct} %` : 'Als MP4 optimieren' }}</button>
            </div>
            <div v-if="optimizing" class="mt-3" role="status">
              <div class="h-1.5 overflow-hidden rounded-full bg-white/10" role="progressbar" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="optimizePct" aria-label="MP4-Optimierung">
                <div class="h-full rounded-full bg-emerald-400 transition-[width] duration-300" :style="{ width: `${optimizePct}%` }" />
              </div>
              <p class="mt-1.5 text-[11px] text-zinc-400">{{ optimizePct }} % — die Datei wird umgewandelt, bitte warten.</p>
            </div>
          </div>
          <button type="button" class="shrink-0 rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-white" aria-label="Hinweis schließen" @click="mediaError = false"><X :size="16" /></button>
        </div>
      </div>

      <aside v-if="chaptersOpen" ref="chaptersDrawer" tabindex="-1" class="scrollbar-subtle absolute inset-y-0 right-0 z-20 w-[min(340px,90vw)] overflow-y-auto border-l border-white/10 bg-zinc-950/95 p-4 shadow-2xl outline-none" aria-label="Kapitel">
        <div class="mb-4 flex items-center justify-between">
          <h2 class="text-[14px] font-semibold">Kapitel</h2>
          <button type="button" class="icon-button text-zinc-400 hover:bg-white/10 hover:text-white dark:text-zinc-400" aria-label="Kapitel schließen" @click="chaptersOpen = false"><ChevronLeft :size="17" /></button>
        </div>
        <ol class="space-y-1">
          <li v-for="chapter in video.chapters" :key="`${chapter.startSec}-${chapter.title}`">
            <button type="button" class="flex min-h-12 w-full items-start gap-3 rounded-lg px-3 py-2.5 text-left hover:bg-white/10" :class="activeChapter === chapter ? 'bg-white/10 text-white' : 'text-zinc-400'" :aria-current="activeChapter === chapter ? 'true' : undefined" @click="seekTo(chapter.startSec)">
              <span class="mt-0.5 shrink-0 text-[11px] tabular-nums text-zinc-500">{{ formatDuration(chapter.startSec) }}</span>
              <span class="text-[12px] leading-5">{{ chapter.title }}</span>
            </button>
          </li>
        </ol>
      </aside>
    </div>

    <div v-if="!mini" :class="[hudClass, isFullscreen ? 'absolute inset-x-0 bottom-0 bg-gradient-to-t from-zinc-950/90 to-transparent' : 'relative bg-zinc-950', 'z-20 shrink-0 px-4 pb-3 pt-1 sm:px-5']" data-testid="player-controls" role="group" aria-label="Wiedergabesteuerung" @focusin="onHudFocusIn" @focusout="onHudFocusOut">
      <div class="relative" @mousemove="onTimelineHover" @mouseleave="clearTimelineHover">
        <div v-if="hoveredChapter" class="pointer-events-none absolute bottom-8 z-30 max-w-[280px] -translate-x-1/2 rounded-lg border border-white/10 bg-zinc-800 px-3 py-2 text-[11px] shadow-xl" :style="{ left: `${hoverPosition}%` }" data-testid="chapter-tooltip">
          <span class="mr-2 tabular-nums text-zinc-400">{{ formatDuration(hoverTime) }}</span>{{ hoveredChapter.title }}
        </div>
        <div class="pointer-events-none absolute inset-x-0 top-[6px] z-20 h-3">
          <span
            v-for="chapter in video.chapters"
            :key="`${chapter.startSec}-${chapter.title}`"
            class="absolute top-0 h-3 w-1 -translate-x-1/2 rounded-full bg-white/70 ring-1 ring-zinc-950"
            :style="{ left: `${duration > 0 ? (chapter.startSec / duration) * 100 : 0}%` }"
            aria-hidden="true"
            data-testid="chapter-marker"
          />
        </div>
        <label class="block">
          <span class="sr-only">Wiedergabeposition</span>
          <input type="range" class="player-range relative z-10" min="0" :max="Math.max(duration, 1)" step="0.1" :value="currentTime" :style="{ '--range-progress': `${progressPercent}%` }" :aria-valuetext="`${formatDuration(currentTime)} von ${formatDuration(duration)}`" data-testid="player-scrubber" @input="onScrub" @change="saveProgress(true)" />
        </label>
      </div>

      <div class="flex flex-wrap items-center gap-1.5">
        <button type="button" class="icon-button text-zinc-200 hover:bg-white/10 hover:text-white dark:text-zinc-200 dark:hover:bg-white/10" :aria-label="isPlaying ? 'Pause' : 'Abspielen'" @click="togglePlayback">
          <Pause v-if="isPlaying" :size="19" fill="currentColor" /><Play v-else :size="19" fill="currentColor" />
        </button>
        <span class="ml-1 text-[11px] tabular-nums text-zinc-400"><span class="text-zinc-200">{{ formatDuration(currentTime) }}</span> / {{ formatDuration(duration) }}</span>
        <span v-if="activeChapter" class="ml-3 hidden max-w-xs truncate text-[11px] text-zinc-500 lg:inline">{{ activeChapter.title }}</span>

        <div class="ml-auto flex items-center gap-1">
          <label class="sr-only" for="playback-speed">Wiedergabetempo</label>
          <select id="playback-speed" class="min-h-8 rounded-lg border border-transparent bg-transparent px-1.5 text-[11px] font-medium text-zinc-300 hover:bg-white/10" :value="playbackRate" @change="changeSpeed">
            <option v-for="speed in speeds" :key="speed" :value="speed" class="bg-zinc-900">{{ speed.toLocaleString('de-DE', { minimumFractionDigits: speed === 1 ? 1 : 0 }) }}×</option>
          </select>
          <button type="button" class="icon-button text-zinc-300 hover:bg-white/10 hover:text-white dark:text-zinc-300 dark:hover:bg-white/10" :aria-label="muted ? 'Ton einschalten' : 'Stummschalten'" @click="toggleMute"><VolumeX v-if="muted" :size="17" /><Volume2 v-else :size="17" /></button>
          <label class="hidden w-20 sm:block"><span class="sr-only">Lautstärke</span><input type="range" class="player-range" min="0" max="1" step="0.05" :value="muted ? 0 : volume" :style="{ '--range-progress': `${(muted ? 0 : volume) * 100}%` }" @input="onVolumeInput" /></label>
          <button v-if="video.chapters.length > 0" ref="chaptersBtn" type="button" class="icon-button text-zinc-300 hover:bg-white/10 hover:text-white dark:text-zinc-300 dark:hover:bg-white/10" :class="chaptersOpen ? 'bg-white/10 text-rose-400' : ''" aria-label="Kapitel anzeigen" :aria-expanded="chaptersOpen" @click="chaptersOpen = !chaptersOpen"><ListVideo :size="18" /></button>
          <button type="button" class="icon-button text-zinc-300 hover:bg-white/10 hover:text-white dark:text-zinc-300 dark:hover:bg-white/10" aria-label="Vollbild" @click="toggleFullscreen"><Maximize :size="17" /></button>
        </div>
      </div>

      <div class="mt-1 flex flex-wrap items-center gap-1 border-t border-white/5 pt-1.5">
        <button type="button" class="button-ghost min-h-7 px-2 text-[11px] text-zinc-400 hover:bg-white/10 hover:text-white dark:text-zinc-400 dark:hover:bg-white/10" @click="markWatched"><Check :size="13" /> {{ video.watched ? 'Als ungesehen markieren' : 'Als gesehen markieren' }}</button>
        <button type="button" class="button-ghost min-h-7 px-2 text-[11px] text-zinc-400 hover:bg-white/10 hover:text-white dark:text-zinc-400 dark:hover:bg-white/10" @click="reveal"><FolderOpen :size="13" /> Im Finder zeigen</button>
        <button type="button" class="button-ghost min-h-7 px-2 text-[11px] text-zinc-400 hover:bg-white/10 hover:text-white dark:text-zinc-400 dark:hover:bg-white/10" @click="external"><ExternalLink :size="13" /> In externem Player öffnen</button>
        <span class="ml-auto hidden text-[10px] text-zinc-600 xl:inline">Leertaste Wiedergabe · J/L ±10 s · F Vollbild · M Ton</span>
      </div>
      <div class="sr-only" data-testid="stored-watch-progress">{{ watchedPercent }}</div>
    </div>
  </div>

  <MiniPlayer
    v-if="mini"
    :video="video"
    :current-time="currentTime"
    :duration="duration"
    :is-playing="isPlaying"
    @toggle="togglePlayback"
    @expand="emit('restore')"
    @seek="seekTo"
    @close="close"
  />
</template>
