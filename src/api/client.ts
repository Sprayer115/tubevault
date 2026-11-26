import { invoke } from '@tauri-apps/api/core'
import { type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type {
  AppBootstrap,
  BinaryHealth,
  Collection,
  DiskUsage,
  DownloadJob,
  DownloadProgressEvent,
  DownloadStatusEvent,
  OptimizeProgressEvent,
  FirefoxAccessStatus,
  FirefoxProfile,
  ImportFileRequest,
  KnownNetworkRule,
  ListVideosQuery,
  NetworkStatus,
  OnlineUrlEvent,
  ProbeResult,
  Settings,
  StartDownloadRequest,
  Video,
  WebviewBounds,
} from '../types/tubevault'

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error(`Tauri IPC unavailable outside desktop runtime (${cmd})`)
  }
  return invoke<T>(cmd, args)
}

export const api = {
  getBootstrap: () => call<AppBootstrap>('get_bootstrap'),
  checkConnectivity: () => call<boolean>('check_connectivity'),
  resumePendingDownloadsOnStartup: () => call<number>('resume_pending_downloads_on_startup'),

  listVideos: (query: ListVideosQuery) => call<Video[]>('list_videos', { query }),
  getVideo: (id: string) => call<Video>('get_video', { id }),
  updateWatchProgress: (id: string, positionSec: number) =>
    call<Video>('update_watch_progress', { id, positionSec }),
  setVideoWatched: (id: string, watched: boolean) =>
    call<Video>('set_video_watched', { id, watched }),
  deleteVideo: (id: string) => call<void>('delete_video', { id }),
  deleteVideosBulk: (ids: string[]) => call<number>('delete_videos_bulk', { ids }),
  listWatchedForCleanup: () => call<Video[]>('list_watched_for_cleanup'),

  listCollections: () => call<Collection[]>('list_collections'),
  createCollection: (name: string) => call<Collection>('create_collection', { name }),
  renameCollection: (id: string, name: string) => call<Collection>('rename_collection', { id, name }),
  deleteCollection: (id: string) => call<void>('delete_collection', { id }),
  setVideoCollections: (videoId: string, collectionIds: string[]) =>
    call<Video>('set_video_collections', { videoId, collectionIds }),

  probeUrl: (url: string) => call<ProbeResult>('probe_url', { url }),
  startDownload: (request: StartDownloadRequest) => call<DownloadJob>('start_download', { request }),
  listDownloads: () => call<DownloadJob[]>('list_downloads'),
  pauseDownload: (id: string) => call<DownloadJob>('pause_download', { id }),
  resumeDownload: (id: string) => call<DownloadJob>('resume_download', { id }),
  cancelDownload: (id: string) => call<void>('cancel_download', { id }),
  retryDownload: (id: string) => call<DownloadJob>('retry_download', { id }),
  clearFinishedDownloads: () => call<number>('clear_finished_downloads'),

  importLocalFile: (request: ImportFileRequest) => call<Video>('import_local_file', { request }),
  enrichVideoFromUrl: (videoId: string, url: string) =>
    call<Video>('enrich_video_from_url', { videoId, url }),
  optimizeVideoToMp4: (videoId: string) => call<Video>('optimize_video_to_mp4', { videoId }),

  getSettings: () => call<Settings>('get_settings'),
  updateSettings: (settings: Settings) => call<Settings>('update_settings', { settings }),
  checkBinaries: () => call<BinaryHealth>('check_binaries'),
  getDiskUsage: () => call<DiskUsage>('get_disk_usage'),
  checkFirefoxAccess: (profileOverride?: string | null) =>
    call<FirefoxAccessStatus>('check_firefox_access', { profileOverride: profileOverride ?? null }),
  listFirefoxProfiles: () => call<FirefoxProfile[]>('list_firefox_profiles'),
  openFullDiskAccessSettings: () => call<void>('open_full_disk_access_settings'),

  revealInFinder: (path: string) => call<void>('reveal_in_finder', { path }),
  openInExternalPlayer: (path: string) => call<void>('open_in_external_player', { path }),

  onlineSetVisible: (visible: boolean) => call<void>('online_set_visible', { visible }),
  onlineSetBounds: (bounds: WebviewBounds) => call<void>('online_set_bounds', { bounds }),
  onlineNavigate: (url: string) => call<void>('online_navigate', { url }),
  onlineGoBack: () => call<void>('online_go_back'),
  onlineGoForward: () => call<void>('online_go_forward'),
  onlineReload: () => call<void>('online_reload'),
  onlineSyncFirefoxCookies: () => call<number>('online_sync_firefox_cookies'),

  getNetworkStatus: () => call<NetworkStatus>('get_network_status'),
  listKnownNetworks: () => call<KnownNetworkRule[]>('list_known_networks'),
  upsertKnownNetwork: (rule: KnownNetworkRule) => call<KnownNetworkRule>('upsert_known_network', { rule }),
  deleteKnownNetwork: (id: string) => call<void>('delete_known_network', { id }),
  overrideDownloadNetwork: (id: string) => call<DownloadJob>('override_download_network', { id }),
  resumeAllDownloads: () => call<number>('resume_all_downloads'),
}

export async function onDownloadProgress(
  handler: (payload: DownloadProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen<DownloadProgressEvent>('download-progress', (e) => handler(e.payload))
}

export async function onOptimizeProgress(
  handler: (payload: OptimizeProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen<OptimizeProgressEvent>('optimize-progress', (e) => handler(e.payload))
}

export async function onDownloadStatus(
  handler: (payload: DownloadStatusEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen<DownloadStatusEvent>('download-status', (e) => handler(e.payload))
}

export async function onOnlineUrlChanged(
  handler: (payload: OnlineUrlEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen<OnlineUrlEvent>('online-url-changed', (e) => handler(e.payload))
}

export async function onLibraryChanged(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen('library-changed', () => handler())
}

export async function onNetworkStatusChanged(
  handler: (payload: NetworkStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {}
  return getCurrentWebview().listen<NetworkStatus>('network-status-changed', (e) => handler(e.payload))
}
