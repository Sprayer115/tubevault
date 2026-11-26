<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  ArrowDownWideNarrow,
  Download,
  FolderInput,
  Grid2X2,
  Library,
  List,
  Search,
  SlidersHorizontal,
  Trash2,
  X,
} from 'lucide-vue-next'
import type { LibraryFilter, Video } from '../types/tubevault'
import { useTubeVault } from '../composables/useTubeVault'
import VideoCard from './VideoCard.vue'
import AppModal from './AppModal.vue'
import CollectionCheckboxes from './CollectionCheckboxes.vue'

const props = withDefaults(defineProps<{
  videos: Video[]
  loading?: boolean
}>(), { loading: false })

const emit = defineEmits<{
  play: [video: Video]
  delete: [video: Video]
}>()

const vault = useTubeVault()
const layout = ref<'grid' | 'list'>('grid')
const collectionVideo = ref<Video | null>(null)
const selectedCollections = ref<string[]>([])
const linkVideo = ref<Video | null>(null)
const linkUrl = ref('')
const deleteTarget = ref<Video | null>(null)
const deleting = ref(false)

const filters: { id: LibraryFilter; label: string }[] = [
  { id: 'all', label: 'Alle' },
  { id: 'unwatched', label: 'Ungesehen' },
  { id: 'inProgress', label: 'Angefangen' },
  { id: 'watched', label: 'Gesehen' },
  { id: 'audioOnly', label: 'Nur Audio' },
  { id: 'imported', label: 'Importiert' },
]

const visibleItems = computed(() => {
  const needle = vault.search.value.trim().toLocaleLowerCase('de')
  let result = props.videos.filter((video) => {
    if (needle && !`${video.title} ${video.channel}`.toLocaleLowerCase('de').includes(needle)) return false
    switch (vault.filter.value) {
      case 'unwatched': return !video.watched && video.watchPositionSec < 1
      case 'inProgress': return !video.watched && video.watchPositionSec >= 1
      case 'watched': return video.watched
      case 'audioOnly': return video.mediaType === 'audio'
      case 'imported': return video.origin === 'imported'
      default: return true
    }
  })
  result = [...result].sort((a, b) => {
    switch (vault.sort.value) {
      case 'title': return a.title.localeCompare(b.title, 'de')
      case 'duration': return b.durationSec - a.durationSec
      case 'size': return b.fileSizeBytes - a.fileSizeBytes
      default: return new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
    }
  })
  return result
})

const hasLocalModal = computed(() => !!collectionVideo.value || !!linkVideo.value || !!deleteTarget.value)
watch(hasLocalModal, (open, wasOpen) => {
  if (open !== wasOpen) void vault.setLocalModalOpen(open).catch(() => {})
})
watch(() => vault.activeMode.value, (mode) => {
  if (mode === 'online') {
    collectionVideo.value = null
    linkVideo.value = null
    deleteTarget.value = null
  }
})
onBeforeUnmount(() => {
  if (hasLocalModal.value) void vault.setLocalModalOpen(false)
})

const heading = computed(() => {
  if (vault.activeView.value === 'inProgress') return 'Weiterschauen'
  const collection = vault.collections.value.find((item) => item.id === vault.activeCollectionId.value)
  return collection?.name ?? 'Mediathek'
})

function openCollections(video: Video): void {
  collectionVideo.value = video
  selectedCollections.value = [...video.collectionIds]
}

async function saveCollections(): Promise<void> {
  if (!collectionVideo.value) return
  await vault.setCollections(collectionVideo.value, selectedCollections.value)
  collectionVideo.value = null
}

function openLink(video: Video): void {
  linkVideo.value = video
  linkUrl.value = video.sourceUrl ?? ''
}

async function saveLink(): Promise<void> {
  if (!linkVideo.value || !linkUrl.value.trim()) return
  await vault.linkVideoUrl(linkVideo.value, linkUrl.value.trim())
  linkVideo.value = null
}

async function confirmDelete(): Promise<void> {
  if (!deleteTarget.value) return
  deleting.value = true
  const video = deleteTarget.value
  try {
    await vault.deleteVideo(video)
    emit('delete', video)
    deleteTarget.value = null
  } finally {
    deleting.value = false
  }
}
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col bg-white dark:bg-zinc-950" aria-labelledby="library-heading">
    <div class="shrink-0 border-b border-zinc-200 px-5 pb-4 pt-5 dark:border-zinc-800 sm:px-7">
      <div class="flex items-center justify-between gap-4">
        <div>
          <h1 id="library-heading" class="text-[22px] font-semibold tracking-[-0.025em] text-zinc-950 dark:text-zinc-50">{{ heading }}</h1>
          <p class="mt-1 text-[12px] text-zinc-500 dark:text-zinc-400">{{ visibleItems.length }} {{ visibleItems.length === 1 ? 'Eintrag' : 'Einträge' }}</p>
        </div>
        <div class="flex rounded-lg border border-zinc-200 bg-zinc-50 p-0.5 dark:border-zinc-800 dark:bg-zinc-900" aria-label="Darstellung">
          <button type="button" class="icon-button size-7" :class="layout === 'grid' ? 'bg-white text-zinc-900 shadow-sm dark:bg-zinc-700 dark:text-zinc-100' : ''" aria-label="Rasteransicht" :aria-pressed="layout === 'grid'" @click="layout = 'grid'"><Grid2X2 :size="14" aria-hidden="true" /></button>
          <button type="button" class="icon-button size-7" :class="layout === 'list' ? 'bg-white text-zinc-900 shadow-sm dark:bg-zinc-700 dark:text-zinc-100' : ''" aria-label="Listenansicht" :aria-pressed="layout === 'list'" @click="layout = 'list'"><List :size="15" aria-hidden="true" /></button>
        </div>
      </div>

      <div class="mt-5 flex flex-wrap items-center gap-2.5">
        <div class="relative min-w-[190px] flex-1 sm:max-w-sm">
          <Search :size="15" class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-zinc-400" aria-hidden="true" />
          <label for="library-search" class="sr-only">Mediathek durchsuchen</label>
          <input id="library-search" v-model="vault.search.value" type="search" class="field pl-9 pr-8" placeholder="Titel oder Kanal suchen…" />
          <button v-if="vault.search.value" type="button" class="icon-button absolute right-1 top-1/2 size-7 -translate-y-1/2" aria-label="Suche leeren" @click="vault.search.value = ''"><X :size="13" /></button>
        </div>
        <div class="relative">
          <ArrowDownWideNarrow :size="13" class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-zinc-400" aria-hidden="true" />
          <label for="library-sort" class="sr-only">Sortierung</label>
          <select id="library-sort" v-model="vault.sort.value" class="field w-[132px] appearance-none pl-8 pr-7">
            <option value="newest">Neueste</option>
            <option value="title">Titel</option>
            <option value="duration">Dauer</option>
            <option value="size">Größe</option>
          </select>
          <SlidersHorizontal :size="11" class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-zinc-400" aria-hidden="true" />
        </div>
      </div>

      <div class="scrollbar-subtle -mx-1 mt-3 flex gap-1 overflow-x-auto px-1 pb-0.5" aria-label="Mediathek-Filter">
        <button
          v-for="item in filters"
          :key="item.id"
          type="button"
          class="min-h-7 shrink-0 rounded-full px-3 text-[11px] font-medium transition-colors"
          :class="vault.filter.value === item.id ? 'bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-900' : 'bg-zinc-100 text-zinc-600 hover:bg-zinc-200 dark:bg-zinc-800 dark:text-zinc-400 dark:hover:bg-zinc-700'"
          :aria-pressed="vault.filter.value === item.id"
          @click="vault.filter.value = item.id"
        >{{ item.label }}</button>
      </div>
    </div>

    <div class="scrollbar-subtle min-h-0 flex-1 overflow-y-auto px-5 py-5 sm:px-7 sm:py-6">
      <div v-if="loading" class="grid grid-cols-1 gap-x-5 gap-y-6 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4" aria-label="Mediathek wird geladen">
        <div v-for="index in 8" :key="index" class="animate-pulse">
          <div class="aspect-video rounded-xl bg-zinc-100 dark:bg-zinc-900" />
          <div class="mt-3 h-3 w-4/5 rounded bg-zinc-100 dark:bg-zinc-900" />
          <div class="mt-2 h-2.5 w-2/5 rounded bg-zinc-100 dark:bg-zinc-900" />
        </div>
      </div>

      <div v-else-if="visibleItems.length === 0" class="flex min-h-[360px] items-center justify-center text-center">
        <div class="max-w-sm">
          <span class="mx-auto flex size-12 items-center justify-center rounded-2xl bg-zinc-100 text-zinc-500 dark:bg-zinc-900 dark:text-zinc-400"><Library :size="23" aria-hidden="true" /></span>
          <h2 class="mt-4 text-[16px] font-semibold text-zinc-900 dark:text-zinc-100">{{ vault.search.value || vault.filter.value !== 'all' ? 'Keine Treffer' : 'Deine Mediathek ist bereit' }}</h2>
          <p class="mt-2 text-[13px] leading-6 text-zinc-500 dark:text-zinc-400">
            {{ vault.search.value || vault.filter.value !== 'all' ? 'Passe Suche oder Filter an, um andere Einträge zu sehen.' : 'Lade ein YouTube-Video herunter oder importiere eine lokale Datei für unterwegs.' }}
          </p>
          <div v-if="!vault.search.value && vault.filter.value === 'all'" class="mt-5 flex justify-center gap-2">
            <button type="button" class="button-primary" @click="vault.openDownloads()"><Download :size="14" /> URL herunterladen</button>
            <button type="button" class="button-secondary" @click="vault.openImport()"><FolderInput :size="14" /> Lokale Datei importieren</button>
          </div>
          <button v-else type="button" class="button-secondary mt-5" @click="vault.search.value = ''; vault.filter.value = 'all'">Filter zurücksetzen</button>
        </div>
      </div>

      <div v-else :class="layout === 'grid' ? 'grid grid-cols-1 gap-x-5 gap-y-6 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4' : 'space-y-2.5'">
        <VideoCard
          v-for="video in visibleItems"
          :key="video.id"
          :video="video"
          :layout="layout"
          @play="emit('play', $event)"
          @watched="vault.setVideoWatched"
          @collections="openCollections"
          @link="openLink"
          @optimize="vault.optimizeVideo"
          @reveal="vault.revealVideo"
          @external="vault.openExternal"
          @delete="deleteTarget = $event"
        />
      </div>
    </div>

    <AppModal v-if="collectionVideo" title="Sammlungen zuweisen" width="460px" @close="collectionVideo = null">
      <p class="mb-5 line-clamp-2 text-[13px] text-zinc-600 dark:text-zinc-400">{{ collectionVideo.title }}</p>
      <CollectionCheckboxes v-model="selectedCollections" :collections="vault.collections.value" />
      <template #footer>
        <button type="button" class="button-secondary" @click="collectionVideo = null">Abbrechen</button>
        <button type="button" class="button-primary" @click="saveCollections">Zuweisung sichern</button>
      </template>
    </AppModal>

    <AppModal v-if="linkVideo" title="YouTube-URL verknüpfen" width="520px" @close="linkVideo = null">
      <form id="link-form" @submit.prevent="saveLink">
        <label for="video-link" class="field-label">YouTube-URL</label>
        <input id="video-link" v-model="linkUrl" type="url" class="field" placeholder="https://www.youtube.com/watch?v=…" required autofocus />
        <p class="mt-2 text-[12px] leading-5 text-zinc-500 dark:text-zinc-400">Metadaten und Thumbnail werden online geladen. Die lokale Datei bleibt unverändert.</p>
      </form>
      <template #footer>
        <button type="button" class="button-secondary" @click="linkVideo = null">Abbrechen</button>
        <button type="submit" form="link-form" class="button-primary">Verknüpfen</button>
      </template>
    </AppModal>

    <AppModal v-if="deleteTarget" title="Eintrag löschen?" width="480px" :busy="deleting" @close="!deleting && (deleteTarget = null)">
      <div class="flex items-start gap-3">
        <span class="flex size-10 shrink-0 items-center justify-center rounded-full bg-rose-50 text-rose-600 dark:bg-rose-950 dark:text-rose-400"><Trash2 :size="19" aria-hidden="true" /></span>
        <div>
          <p class="text-[14px] font-medium text-zinc-900 dark:text-zinc-100">{{ deleteTarget.title }}</p>
          <p class="mt-3 text-[13px] leading-6 text-zinc-600 dark:text-zinc-400">
            {{ deleteTarget.isManagedFile ? 'Die verwaltete Datei wird in den macOS-Papierkorb gelegt und der Eintrag aus der Mediathek entfernt.' : 'Nur aus Mediathek entfernen — Datei bleibt erhalten. Der verlinkte Import wird nicht von deiner Festplatte gelöscht.' }}
          </p>
        </div>
      </div>
      <template #footer>
        <button type="button" class="button-secondary" :disabled="deleting" autofocus @click="deleteTarget = null">Behalten</button>
        <button type="button" class="button-primary" :disabled="deleting" @click="confirmDelete">{{ deleting ? 'Wird gelöscht…' : 'Endgültig löschen' }}</button>
      </template>
    </AppModal>
  </section>
</template>
