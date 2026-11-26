<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, watch } from 'vue'
import { CheckCircle2, FileUp, LoaderCircle, TriangleAlert } from 'lucide-vue-next'
import { useTubeVault } from './composables/useTubeVault'
import { useTheme } from './composables/useTheme'
import { api } from './api/client'
import TopBar from './components/TopBar.vue'
import OnlineHostPane from './components/OnlineHostPane.vue'
import Sidebar from './components/Sidebar.vue'
import LibraryView from './components/LibraryView.vue'
import DownloadsView from './components/DownloadsView.vue'
import CleanupView from './components/CleanupView.vue'
import PlayerView from './components/PlayerView.vue'
import DownloadModal from './components/DownloadModal.vue'
import ImportModal from './components/ImportModal.vue'
import SettingsModal from './components/SettingsModal.vue'

const vault = useTubeVault()
const theme = useTheme()
const miniPadding = computed(() => vault.activePlayerVideo.value && vault.isMiniPlayer.value ? 'pb-[68px]' : '')
const playerBlockingBackground = computed(() => Boolean(vault.activePlayerVideo.value && !vault.isMiniPlayer.value))

watch(() => vault.settings.value?.theme, (mode) => {
  if (mode) theme.setTheme(mode)
}, { immediate: true })

watch(() => vault.activeModal.value, (modal) => {
  if (modal && vault.activePlayerVideo.value && !vault.isMiniPlayer.value) vault.minimizePlayer()
})

onMounted(() => {
  void vault.initialize()
})

onBeforeUnmount(() => {
  vault.dispose()
})

async function playCompleted(videoId: string): Promise<void> {
  let video = vault.videos.value.find((item) => item.id === videoId)
  if (!video) {
    try {
      video = await api.getVideo(videoId)
    } catch (error) {
      vault.notify(`Video konnte nicht geöffnet werden: ${error instanceof Error ? error.message : String(error)}`)
      return
    }
  }
  await vault.openPlayer(video)
}

async function downloadStarted(): Promise<void> {
  vault.selectView('downloads')
  await vault.refreshDownloads()
}

async function imported(): Promise<void> {
  vault.selectView('library')
  await vault.refreshLibrary()
}
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col overflow-hidden bg-white text-zinc-950 antialiased dark:bg-zinc-950 dark:text-zinc-50"
    @dragenter="vault.onDragEnter"
    @dragover="vault.onDragOver"
    @dragleave="vault.onDragLeave"
    @drop="vault.onDrop"
  >
    <a href="#main-content" class="fixed left-3 top-3 z-[100] -translate-y-20 rounded-lg bg-rose-600 px-3 py-2 text-[12px] font-medium text-white focus:translate-y-0">Zum Inhalt springen</a>
    <TopBar :inert="playerBlockingBackground" />

    <div v-if="vault.startupError.value" class="flex min-h-0 flex-1 items-center justify-center p-8 text-center" role="alert" :inert="playerBlockingBackground">
      <div class="max-w-md">
        <TriangleAlert :size="28" class="mx-auto text-amber-500" aria-hidden="true" />
        <h1 class="mt-4 text-[17px] font-semibold">Start nicht möglich</h1>
        <p class="mt-2 text-[13px] leading-6 text-zinc-500 dark:text-zinc-400">{{ vault.startupError.value }}</p>
        <button type="button" class="button-primary mt-5" @click="vault.checkConnectivityAndResume()">Erneut versuchen</button>
      </div>
    </div>

    <main v-else id="main-content" class="flex min-h-0 min-w-0 flex-1" :class="miniPadding" :inert="playerBlockingBackground" tabindex="-1">
      <OnlineHostPane v-if="vault.activeMode.value === 'online'" />
      <template v-else>
        <Sidebar />
        <CleanupView v-if="vault.activeView.value === 'cleanup'" />
        <DownloadsView v-else-if="vault.activeView.value === 'downloads'" @play="playCompleted" />
        <LibraryView v-else :videos="vault.visibleVideos.value" :loading="vault.isLoading.value" @play="vault.openPlayer" />
      </template>
    </main>

    <PlayerView
      v-if="vault.activePlayerVideo.value"
      :key="vault.activePlayerVideo.value.id"
      :video="vault.activePlayerVideo.value"
      :mini="vault.isMiniPlayer.value"
      @minimize="vault.minimizePlayer"
      @restore="vault.restorePlayer"
      @close="vault.closePlayer"
      @progress="vault.replaceVideo"
    />

    <DownloadModal
      v-if="vault.activeModal.value === 'download'"
      :initial-url="vault.modalUrl.value"
      :collections="vault.collections.value"
      :default-quality="vault.settings.value?.defaultQuality ?? 'best4k'"
      @close="vault.closeModal"
      @started="downloadStarted"
    />
    <ImportModal
      v-if="vault.activeModal.value === 'import'"
      :initial-path="vault.droppedFilePath.value"
      :collections="vault.collections.value"
      @close="vault.closeModal"
      @imported="imported"
    />
    <SettingsModal
      v-if="vault.activeModal.value === 'settings' && vault.settings.value"
      :settings="vault.settings.value"
      @close="vault.closeModal"
    />

    <div v-if="vault.isDraggingFile.value" class="pointer-events-none fixed inset-3 z-[80] flex items-center justify-center rounded-2xl border-2 border-dashed border-rose-400 bg-white/95 text-zinc-900 shadow-2xl dark:bg-zinc-950/95 dark:text-zinc-100">
      <div class="text-center">
        <FileUp :size="36" class="mx-auto text-rose-500" aria-hidden="true" />
        <p class="mt-4 text-[18px] font-semibold">Datei zum Importieren ablegen</p>
        <p class="mt-2 text-[13px] text-zinc-500 dark:text-zinc-400">Kopieren, Verschieben oder nur verlinken wählst du im nächsten Schritt.</p>
      </div>
    </div>

    <div v-if="vault.toast.value && !vault.shouldShowOnlineWebview.value" class="fixed bottom-5 left-1/2 z-[90] flex max-w-[min(560px,90vw)] -translate-x-1/2 items-center gap-2.5 rounded-xl border border-zinc-700 bg-zinc-900 px-4 py-3 text-[12px] leading-5 text-zinc-100 shadow-xl dark:border-zinc-600" :class="vault.isMiniPlayer.value ? 'bottom-[84px]' : ''" role="status">
      <CheckCircle2 :size="16" class="shrink-0 text-emerald-400" aria-hidden="true" />
      <span>{{ vault.toast.value }}</span>
    </div>

    <div v-if="vault.isLoading.value && !vault.startupError.value && vault.videos.value.length === 0 && vault.activeMode.value === 'online'" class="pointer-events-none fixed bottom-5 left-1/2 z-20 flex -translate-x-1/2 items-center gap-2 rounded-full border border-zinc-200 bg-white px-3 py-2 text-[11px] text-zinc-500 shadow-sm dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-400">
      <LoaderCircle :size="13" class="animate-spin" aria-hidden="true" /> Mediathek wird vorbereitet…
    </div>
  </div>
</template>
