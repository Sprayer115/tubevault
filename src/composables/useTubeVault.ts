import { computed, ref, watch } from 'vue'
import {
  api,
  isTauriRuntime,
  onDownloadProgress,
  onDownloadStatus,
  onLibraryChanged,
  onNetworkStatusChanged,
  onOptimizeProgress,
  onOnlineUrlChanged,
} from '../api/client'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppBootstrap,
  Collection,
  DiskUsage,
  DownloadJob,
  KnownNetworkRule,
  LibraryFilter,
  LibrarySort,
  NetworkStatus,
  OnlineUrlEvent,
  Settings,
  Video,
} from '../types/tubevault'

export type AppMode = 'online' | 'offline'
export type OfflineView = 'library' | 'inProgress' | 'downloads' | 'cleanup' | 'collection'
export type ModalName = 'download' | 'import' | 'settings' | null

const activeMode = ref<AppMode>('online')
const activeView = ref<OfflineView>('library')
const activeCollectionId = ref<string | null>(null)
const activeModal = ref<ModalName>(null)
const isPreparingOverlay = ref(false)
const modalUrl = ref('')
const activePlayerVideo = ref<Video | null>(null)
const isMiniPlayer = ref(false)
const bootstrap = ref<AppBootstrap | null>(null)
const settings = ref<Settings | null>(null)
const videos = ref<Video[]>([])
const collections = ref<Collection[]>([])
const downloads = ref<DownloadJob[]>([])
const diskUsage = ref<DiskUsage | null>(null)
const onlineState = ref<OnlineUrlEvent | null>(null)
const firefoxAccessWarning = ref<string | null>(null)
const offlineFallbackBanner = ref(false)
const isCheckingConnectivity = ref(false)
let startupResumeDone = false
const startupError = ref<string | null>(null)
const isLoading = ref(true)
const search = ref('')
const filter = ref<LibraryFilter>('all')
const sort = ref<LibrarySort>('newest')
const droppedFilePath = ref<string | null>(null)
const isDraggingFile = ref(false)
const toast = ref<string | null>(null)
const networkStatus = ref<NetworkStatus | null>(null)
const knownNetworks = ref<KnownNetworkRule[]>([])
const optimizeProgress = ref<Record<string, number>>({})
let querySequence = 0
let toastTimer: ReturnType<typeof setTimeout> | undefined
let dragDepth = 0
let initialized = false
let initializationOwner = false
let disposed = false
const unlisteners: UnlistenFn[] = []
let localModalCount = 0

const localModalOpen = ref(false)
const anyModalOpen = computed(() => activeModal.value !== null || isPreparingOverlay.value || localModalOpen.value)
const shouldShowOnlineWebview = computed(
  () =>
    activeMode.value === 'online'
    && !anyModalOpen.value
    && !(activePlayerVideo.value && !isMiniPlayer.value)
    && !isDraggingFile.value
    && !startupError.value
    && !isLoading.value,
)
let desiredOnlineVisibility = shouldShowOnlineWebview.value
let appliedOnlineVisibility = false
let syncRunning = false
let syncWaiters: { resolve: () => void; reject: (error: unknown) => void }[] = []

async function setOnlineVisibility(visible: boolean): Promise<void> {
  desiredOnlineVisibility = visible
  if (!isTauriRuntime()) {
    appliedOnlineVisibility = visible
    return
  }
  return new Promise<void>((resolve, reject) => {
    syncWaiters.push({ resolve, reject })
    if (syncRunning) return
    syncRunning = true
    void (async () => {
      try {
        while (appliedOnlineVisibility !== desiredOnlineVisibility) {
          const target = desiredOnlineVisibility
          await api.onlineSetVisible(target)
          appliedOnlineVisibility = target
        }
        const waiters = syncWaiters.splice(0)
        waiters.forEach((waiter) => waiter.resolve())
      } catch (error) {
        const waiters = syncWaiters.splice(0)
        waiters.forEach((waiter) => waiter.reject(error))
      } finally {
        syncRunning = false
        if (appliedOnlineVisibility !== desiredOnlineVisibility && syncWaiters.length > 0) {
          void setOnlineVisibility(desiredOnlineVisibility)
        }
      }
    })()
  })
}

async function prepareOverlay(assignModal: () => void): Promise<boolean> {
  isPreparingOverlay.value = true
  try {
    await setOnlineVisibility(false)
    assignModal()
    return true
  } catch (error) {
    notify(`Einblendung konnte nicht geöffnet werden, weil die YouTube-Ansicht sichtbar bleibt: ${errorMessage(error)}`)
    return false
  } finally {
    isPreparingOverlay.value = false
  }
}
const libraryStats = ref({ total: 0, inProgress: 0, watched: 0 })
const inProgressVideos = computed(() => activeView.value === 'inProgress'
  ? videos.value
  : videos.value.filter((video) => video.watchPositionSec >= 1 && !video.watched))
const activeDownloads = computed(() => downloads.value.filter((job) => ['queued', 'probing', 'downloading', 'processing', 'paused'].includes(job.status)))
const watchedVideos = computed(() => activeView.value === 'cleanup'
  ? videos.value
  : videos.value.filter((video) => video.watched))
const visibleVideos = computed(() => {
  if (activeView.value === 'inProgress') return inProgressVideos.value
  return videos.value
})

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function notify(message: string, durationMs = 3600): void {
  toast.value = message
  if (toastTimer) clearTimeout(toastTimer)
  if (durationMs <= 0) return
  toastTimer = setTimeout(() => {
    toast.value = null
  }, durationMs)
}

function replaceVideo(video: Video): void {
  const index = videos.value.findIndex((item) => item.id === video.id)
  if (index >= 0) videos.value[index] = video
  else videos.value.unshift(video)
  if (activePlayerVideo.value?.id === video.id) {
    activePlayerVideo.value = { ...video, streamUrl: activePlayerVideo.value.streamUrl }
  }
}

async function refreshVideos(): Promise<void> {
  const sequence = ++querySequence
  const query = {
    search: search.value.trim() || null,
    filter: activeView.value === 'cleanup' ? 'watched' : filter.value,
    sort: sort.value,
    collectionId: activeCollectionId.value,
  }
  try {
    const [result, all] = await Promise.all([
      api.listVideos(query),
      api.listVideos({ search: null, filter: 'all', sort: 'newest', collectionId: null }),
    ])
    if (sequence === querySequence) {
      videos.value = result
      libraryStats.value = {
        total: all.length,
        inProgress: all.filter((video) => video.watchPositionSec >= 1 && !video.watched).length,
        watched: all.filter((video) => video.watched).length,
      }
    }
  } catch (error) {
    if (isTauriRuntime()) notify(`Mediathek konnte nicht geladen werden: ${errorMessage(error)}`)
  }
}

async function refreshCollections(): Promise<void> {
  try {
    collections.value = await api.listCollections()
  } catch (error) {
    if (isTauriRuntime()) notify(`Sammlungen konnten nicht geladen werden: ${errorMessage(error)}`)
  }
}

async function refreshDownloads(): Promise<void> {
  try {
    downloads.value = await api.listDownloads()
  } catch (error) {
    if (isTauriRuntime()) notify(`Downloads konnten nicht geladen werden: ${errorMessage(error)}`)
  }
}

async function refreshNetworkState(): Promise<void> {
  try {
    const [status, networks] = await Promise.all([
      api.getNetworkStatus(),
      api.listKnownNetworks(),
    ])
    networkStatus.value = status
    knownNetworks.value = networks
  } catch (error) {
    if (isTauriRuntime()) notify(`Netzwerk-Status konnte nicht geladen werden: ${errorMessage(error)}`)
  }
}

async function refreshDiskUsage(): Promise<void> {
  try {
    diskUsage.value = await api.getDiskUsage()
  } catch {
    // Die Sidebar zeigt den letzten bekannten Stand, bis eine Aktualisierung möglich ist.
  }
}

async function refreshLibrary(): Promise<void> {
  await Promise.all([refreshVideos(), refreshCollections(), refreshDiskUsage()])
  if (activePlayerVideo.value) {
    try {
      replaceVideo(await api.getVideo(activePlayerVideo.value.id))
    } catch {
      // Wiedergabe und zwischengespeicherter Stream bleiben bei einem refresh-Fehler aktiv.
    }
  }
}

async function syncFirefoxSession(): Promise<boolean> {
  try {
    await api.onlineSyncFirefoxCookies()
    firefoxAccessWarning.value = null
    notify('Firefox-Session wurde aktualisiert.')
    return true
  } catch (error) {
    const message = errorMessage(error)
    const denied = /permission|operation not permitted|festplattenvollzugriff|denied/i.test(message)
    firefoxAccessWarning.value = denied
      ? 'Firefox-Cookies sind durch den macOS-Datenschutz gesperrt. Erlaube TubeVault den Festplattenvollzugriff in den Einstellungen.'
      : `Firefox-Session konnte nicht geladen werden: ${message}`
    return false
  }
}

async function resumePersistedDownloads(): Promise<void> {
  if (startupResumeDone || !isTauriRuntime()) return
  startupResumeDone = true
  try {
    await api.resumePendingDownloadsOnStartup()
    await refreshDownloads()
  } catch (error) {
    notify(`Offene Downloads konnten nicht fortgesetzt werden: ${errorMessage(error)}`)
  }
}

async function checkConnectivityAndResume(): Promise<void> {
  if (isCheckingConnectivity.value) return
  isCheckingConnectivity.value = true
  try {
    const online = await api.checkConnectivity()
    if (online) {
      activeMode.value = 'online'
      if (shouldShowOnlineWebview.value) await setOnlineVisibility(true)
      offlineFallbackBanner.value = false
      void syncFirefoxSession()
    } else {
      await setOnlineVisibility(false)
      activeMode.value = 'offline'
      activeView.value = 'library'
      offlineFallbackBanner.value = true
    }
  } catch (error) {
    if (isTauriRuntime()) {
      await setOnlineVisibility(false).catch(() => {})
      activeMode.value = 'offline'
      offlineFallbackBanner.value = true
      notify(`Verbindungsprüfung fehlgeschlagen: ${errorMessage(error)}`)
    }
  } finally {
    isCheckingConnectivity.value = false
  }
}

async function setMode(mode: AppMode): Promise<void> {
  if (mode === 'offline') await setOnlineVisibility(false)
  activeMode.value = mode
  if (mode === 'offline') offlineFallbackBanner.value = false
  else if (shouldShowOnlineWebview.value) await setOnlineVisibility(true)
}

async function openDownloads(url = ''): Promise<void> {
  await prepareOverlay(() => {
    modalUrl.value = url
    activeModal.value = 'download'
  })
}

async function openImport(filePath?: string): Promise<void> {
  await prepareOverlay(() => {
    droppedFilePath.value = filePath ?? null
    activeModal.value = 'import'
  })
}

async function openSettings(): Promise<void> {
  await prepareOverlay(() => {
    activeModal.value = 'settings'
  })
}

async function setLocalModalOpen(open: boolean): Promise<void> {
  const nextCount = Math.max(0, localModalCount + (open ? 1 : -1))
  const wasOpen = localModalCount > 0
  localModalCount = nextCount
  localModalOpen.value = nextCount > 0
  if (open && !wasOpen) {
    try {
      await setOnlineVisibility(false)
    } catch (error) {
      localModalCount = Math.max(0, localModalCount - 1)
      localModalOpen.value = localModalCount > 0
      notify(`Dialog konnte nicht geöffnet werden: ${errorMessage(error)}`)
      throw error
    }
  }
}

function closeModal(): void {
  activeModal.value = null
  modalUrl.value = ''
  droppedFilePath.value = null
}

async function openPlayer(video: Video): Promise<void> {
  await setOnlineVisibility(false)
  activeMode.value = 'offline'
  activePlayerVideo.value = video
  isMiniPlayer.value = false
}

function minimizePlayer(): void {
  if (activePlayerVideo.value) isMiniPlayer.value = true
}

function restorePlayer(): void {
  if (activePlayerVideo.value) isMiniPlayer.value = false
}

function closePlayer(): void {
  activePlayerVideo.value = null
  isMiniPlayer.value = false
}

function selectView(view: Exclude<OfflineView, 'collection'>): void {
  void setOnlineVisibility(false).catch((error) => notify(`Online-Ansicht konnte nicht ausgeblendet werden: ${errorMessage(error)}`))
  activeMode.value = 'offline'
  activeView.value = view
  activeCollectionId.value = null
  filter.value = view === 'inProgress' ? 'inProgress' : 'all'
  void refreshVideos()
}

function selectCollection(id: string | null): void {
  void setOnlineVisibility(false).catch((error) => notify(`Online-Ansicht konnte nicht ausgeblendet werden: ${errorMessage(error)}`))
  activeMode.value = 'offline'
  activeCollectionId.value = id
  activeView.value = id ? 'collection' : 'library'
  filter.value = 'all'
  void refreshVideos()
}

async function setVideoWatched(video: Video, watched: boolean): Promise<void> {
  try {
    replaceVideo(await api.setVideoWatched(video.id, watched))
    await refreshLibrary()
  } catch (error) {
    notify(`Status konnte nicht geändert werden: ${errorMessage(error)}`)
  }
}

async function deleteVideo(video: Video): Promise<void> {
  try {
    await api.deleteVideo(video.id)
    if (activePlayerVideo.value?.id === video.id) closePlayer()
    await refreshLibrary()
    notify(video.isManagedFile ? 'Video wurde in den Papierkorb gelegt.' : 'Eintrag entfernt — die verlinkte Datei bleibt erhalten.')
  } catch (error) {
    notify(`Löschen fehlgeschlagen: ${errorMessage(error)}`)
  }
}

async function revealVideo(video: Video): Promise<void> {
  try {
    await api.revealInFinder(video.resolvedPath)
  } catch (error) {
    notify(`Finder konnte nicht geöffnet werden: ${errorMessage(error)}`)
  }
}

async function openExternal(video: Video): Promise<void> {
  try {
    await api.openInExternalPlayer(video.resolvedPath)
  } catch (error) {
    notify(`Externer Player konnte nicht geöffnet werden: ${errorMessage(error)}`)
  }
}

async function optimizeVideo(video: Video): Promise<void> {
  if (video.id in optimizeProgress.value) return
  optimizeProgress.value = { ...optimizeProgress.value, [video.id]: 0 }
  notify(`MP4-Optimierung „${video.title}“: 0 %`, 0)
  try {
    replaceVideo(await api.optimizeVideoToMp4(video.id))
    await refreshLibrary()
    notify('MP4-Optimierung abgeschlossen.')
  } catch (error) {
    notify(`Optimierung fehlgeschlagen: ${errorMessage(error)}`)
  } finally {
    const { [video.id]: _done, ...rest } = optimizeProgress.value
    optimizeProgress.value = rest
  }
}

async function linkVideoUrl(video: Video, url: string): Promise<void> {
  try {
    replaceVideo(await api.enrichVideoFromUrl(video.id, url))
    await refreshLibrary()
    notify('YouTube-URL wurde verknüpft.')
  } catch (error) {
    notify(`Verknüpfung fehlgeschlagen: ${errorMessage(error)}`)
  }
}

async function setCollections(video: Video, collectionIds: string[]): Promise<void> {
  try {
    replaceVideo(await api.setVideoCollections(video.id, collectionIds))
    await refreshLibrary()
  } catch (error) {
    notify(`Sammlungen konnten nicht zugewiesen werden: ${errorMessage(error)}`)
  }
}

async function createCollection(name: string): Promise<void> {
  const trimmed = name.trim()
  if (!trimmed) return
  try {
    await api.createCollection(trimmed)
    await refreshCollections()
  } catch (error) {
    notify(`Sammlung konnte nicht erstellt werden: ${errorMessage(error)}`)
  }
}

async function renameCollection(id: string, name: string): Promise<void> {
  const trimmed = name.trim()
  if (!trimmed) return
  try {
    await api.renameCollection(id, trimmed)
    await refreshCollections()
  } catch (error) {
    notify(`Sammlung konnte nicht umbenannt werden: ${errorMessage(error)}`)
  }
}

async function deleteCollection(id: string): Promise<void> {
  try {
    await api.deleteCollection(id)
    if (activeCollectionId.value === id) selectCollection(null)
    await refreshCollections()
  } catch (error) {
    notify(`Sammlung konnte nicht gelöscht werden: ${errorMessage(error)}`)
  }
}

function extractDroppedPaths(event: DragEvent): string[] {
  const files = Array.from(event.dataTransfer?.files ?? [])
  return files
    .map((file) => (file as File & { path?: string }).path)
    .filter((path): path is string => typeof path === 'string' && path.length > 0)
}

function onDragEnter(event: DragEvent): void {
  if (!event.dataTransfer?.types.includes('Files')) return
  event.preventDefault()
  dragDepth += 1
  isDraggingFile.value = true
}

function onDragOver(event: DragEvent): void {
  if (!event.dataTransfer?.types.includes('Files')) return
  event.preventDefault()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy'
}

function onDragLeave(event: DragEvent): void {
  if (!event.dataTransfer?.types.includes('Files')) return
  dragDepth = Math.max(0, dragDepth - 1)
  if (dragDepth === 0) isDraggingFile.value = false
}

function onDrop(event: DragEvent): void {
  if (!event.dataTransfer?.types.includes('Files')) return
  event.preventDefault()
  dragDepth = 0
  isDraggingFile.value = false
  const [filePath] = extractDroppedPaths(event)
  if (filePath) void openImport(filePath)
}

function registerUnlistener(unlisten: UnlistenFn): void {
  if (disposed) unlisten()
  else unlisteners.push(unlisten)
}

function dispose(): void {
  if (!initializationOwner) return
  disposed = true
  initializationOwner = false
  initialized = false
  for (const unlisten of unlisteners.splice(0)) unlisten()
  if (toastTimer) clearTimeout(toastTimer)
}

async function initialize(): Promise<void> {
  if (initialized) return
  initialized = true
  disposed = false
  initializationOwner = true

  watch([search, filter, sort], () => void refreshVideos())
  watch(shouldShowOnlineWebview, (visible) => {
    void setOnlineVisibility(visible).catch((error) => {
      notify(`Online-Ansicht konnte nicht ausgeblendet werden: ${errorMessage(error)}`)
    })
  }, { flush: 'sync' })

  if (isTauriRuntime()) {
    registerUnlistener(await onDownloadProgress((progress) => {
      const job = downloads.value.find((item) => item.id === progress.id)
      if (job) Object.assign(job, progress)
    }))
    registerUnlistener(await onOptimizeProgress(({ videoId, progressPct }) => {
      if (!(videoId in optimizeProgress.value)) return
      optimizeProgress.value = { ...optimizeProgress.value, [videoId]: progressPct }
      const title = videos.value.find((item) => item.id === videoId)?.title
      if (title) notify(`MP4-Optimierung „${title}“: ${Math.round(progressPct)} %`, 0)
    }))
    registerUnlistener(await onDownloadStatus(({ job }) => {
      const index = downloads.value.findIndex((item) => item.id === job.id)
      if (index >= 0) downloads.value[index] = job
      else downloads.value.unshift(job)
      if (job.status === 'completed') void refreshLibrary()
    }))
    registerUnlistener(await onOnlineUrlChanged((event) => {
      onlineState.value = event
    }))
    registerUnlistener(await onLibraryChanged(() => {
      void refreshLibrary()
      void refreshDownloads()
    }))
    registerUnlistener(await onNetworkStatusChanged((status) => {
      networkStatus.value = status
    }))
    const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow')
    registerUnlistener(await getCurrentWebviewWindow().onDragDropEvent((event) => {
      if (event.payload.type === 'enter' || event.payload.type === 'over') {
        isDraggingFile.value = true
      } else if (event.payload.type === 'leave') {
        isDraggingFile.value = false
        dragDepth = 0
      } else {
        isDraggingFile.value = false
        dragDepth = 0
        const [filePath] = event.payload.paths
        if (filePath) void openImport(filePath)
      }
    }))
  }

  try {
    const [appBootstrap, collectionResult, downloadResult] = await Promise.all([
      api.getBootstrap(),
      api.listCollections(),
      api.listDownloads(),
    ])
    if (disposed) return
    bootstrap.value = appBootstrap
    settings.value = appBootstrap.settings
    diskUsage.value = appBootstrap.diskUsage
    collections.value = collectionResult
    downloads.value = downloadResult
    void refreshNetworkState()
    await refreshVideos()
    // Resume persisted jobs regardless of the connectivity check: the queue pauses
    // itself when the network is missing and continues once it is back.
    await resumePersistedDownloads()
    if (!disposed) {
      isLoading.value = false
      void checkConnectivityAndResume()
    }
  } catch (error) {
    startupError.value = isTauriRuntime()
      ? `TubeVault konnte nicht gestartet werden: ${errorMessage(error)}`
      : null
  } finally {
    isLoading.value = false
  }
}

export function useTubeVault() {
  return {
    optimizeProgress,
    activeMode,
    activeView,
    activeCollectionId,
    activeModal,
    isPreparingOverlay,
    modalUrl,
    activePlayerVideo,
    isMiniPlayer,
    bootstrap,
    settings,
    videos,
    visibleVideos,
    collections,
    libraryStats,
    downloads,
    activeDownloads,
    watchedVideos,
    diskUsage,
    onlineState,
    firefoxAccessWarning,
    offlineFallbackBanner,
    isCheckingConnectivity,
    startupError,
    isLoading,
    search,
    filter,
    sort,
    droppedFilePath,
    isDraggingFile,
    toast,
    anyModalOpen,
    shouldShowOnlineWebview,
    initialize,
    dispose,
    refreshVideos,
    refreshLibrary,
    refreshCollections,
    refreshDownloads,
    refreshDiskUsage,
    networkStatus,
    knownNetworks,
    refreshNetworkState,
    checkConnectivityAndResume,
    syncFirefoxSession,
    setMode,
    openDownloads,
    openImport,
    openSettings,
    closeModal,
    setLocalModalOpen,
    openPlayer,
    minimizePlayer,
    restorePlayer,
    closePlayer,
    selectView,
    selectCollection,
    setVideoWatched,
    deleteVideo,
    revealVideo,
    openExternal,
    optimizeVideo,
    linkVideoUrl,
    setCollections,
    createCollection,
    renameCollection,
    deleteCollection,
    replaceVideo,
    notify,
    onDragEnter,
    onDragOver,
    onDragLeave,
    onDrop,
  }
}
