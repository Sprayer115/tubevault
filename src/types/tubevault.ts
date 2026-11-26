export type MediaType = 'video' | 'audio'
export type VideoOrigin = 'downloaded' | 'imported'
export type DownloadStatus =
  | 'queued'
  | 'probing'
  | 'downloading'
  | 'processing'
  | 'paused'
  | 'completed'
  | 'failed'
  | 'cancelled'

export type QualityPreset = 'best4k' | 'p1080' | 'p720' | 'p480' | 'audioOnly'
export type ImportMode = 'copy' | 'move' | 'link'
export type CookieSource = 'firefox' | 'chrome' | 'safari' | 'cookiesTxt' | 'none'
export type ThemeMode = 'system' | 'dark' | 'light'
export type LibraryFilter = 'all' | 'unwatched' | 'inProgress' | 'watched' | 'audioOnly' | 'imported'
export type LibrarySort = 'newest' | 'title' | 'duration' | 'size'

export interface Chapter {
  title: string
  startSec: number
  endSec: number
}

export interface Video {
  id: string
  youtubeId: string | null
  sourceUrl: string | null
  title: string
  channel: string
  description: string
  durationSec: number
  filePath: string
  resolvedPath: string
  fileExists: boolean
  isManagedFile: boolean
  fileSizeBytes: number
  width: number | null
  height: number | null
  fps: number | null
  videoCodec: string | null
  audioCodec: string | null
  mediaType: MediaType
  qualityLabel: string
  thumbnailPath: string | null
  thumbnailUrl: string | null
  streamUrl: string
  chapters: Chapter[]
  watchPositionSec: number
  watched: boolean
  origin: VideoOrigin
  collectionIds: string[]
  createdAt: string
  lastWatchedAt: string | null
}

export interface Collection {
  id: string
  name: string
  videoCount: number
  createdAt: string
}

export type NetworkPolicyMode = 'allowAll' | 'allowlist' | 'blocklist'
export type UnknownNetworkBehavior = 'pause' | 'allow'
export type PauseReason = 'manual' | 'networkBlocked' | 'offline' | 'errorBackoff'

export interface KnownNetworkRule {
  id: string
  name: string
  ssid: string | null
  interfaceName: string | null
  isHotspot: boolean
  allowed: boolean
  createdAt: string
  updatedAt: string
}

export interface NetworkStatus {
  isOnline: boolean
  ssid: string | null
  ssidRedacted: boolean
  interfaceName: string | null
  isHotspot: boolean
  downloadsAllowed: boolean
  blockReason: string | null
  matchedRuleId: string | null
}

export interface DownloadJob {
  id: string
  url: string
  youtubeId: string | null
  title: string
  channel: string
  localThumbnailPath: string | null
  thumbnailUrl: string | null
  formatSelector: string
  qualityLabel: string
  mediaType: MediaType
  keepOriginalCodec: boolean
  includeSponsorblock: boolean
  needsTranscode: boolean
  tempDir: string
  status: DownloadStatus
  progressPct: number
  speedBytesPerSec: number | null
  etaSec: number | null
  downloadedBytes: number
  totalBytes: number | null
  errorMessage: string | null
  videoId: string | null
  chapters?: Chapter[]
  collectionIds: string[]
  createdAt: string
  updatedAt: string
  pauseReason: PauseReason | null
  manualOverride: boolean
  retryCount: number
  nextRetryAt: string | null
}

export interface QualityPresetOption {
  preset: QualityPreset
  label: string
  formatSelector: string
  qualityLabel: string
  mediaType: MediaType
  estimatedBytes: number | null
  needsTranscode: boolean
  available: boolean
}

export interface FormatStream {
  formatId: string
  ext: string
  resolution: string
  width: number | null
  height: number | null
  fps: number | null
  vcodec: string | null
  acodec: string | null
  filesizeBytes: number | null
  tbrKbps: number | null
  hasVideo: boolean
  hasAudio: boolean
  formatNote: string
}

export interface ProbeResult {
  url: string
  youtubeId: string | null
  title: string
  channel: string
  durationSec: number
  thumbnailUrl: string | null
  chapters: Chapter[]
  presets: QualityPresetOption[]
  formats: FormatStream[]
  existingVideos: Video[]
}

export interface StartDownloadRequest {
  url: string
  youtubeId: string | null
  title: string | null
  channel: string | null
  thumbnailUrl: string | null
  formatSelector: string
  qualityLabel: string
  mediaType: MediaType
  keepOriginalCodec: boolean
  needsTranscode: boolean
  chapters?: Chapter[]
  collectionIds: string[]
  allowDeferredProbe?: boolean
}

export interface ImportFileRequest {
  sourcePath: string
  mode: ImportMode
  youtubeUrl: string | null
  fetchOnlineMetadata: boolean
  titleOverride: string | null
  channelOverride: string | null
  collectionIds: string[]
}

export interface Settings {
  libraryDir: string
  cookieSource: CookieSource
  firefoxProfile: string | null
  cookiesTxtPath: string | null
  defaultQuality: QualityPreset
  maxConcurrentDownloads: number
  sponsorblockEnabled: boolean
  theme: ThemeMode
  ytdlpPath: string
  ffmpegPath: string
  ffprobePath: string
  networkPolicyMode: NetworkPolicyMode
  unknownNetworkBehavior: UnknownNetworkBehavior
}

export interface FirefoxProfile {
  name: string
  path: string
  isDefault: boolean
}

export type FirefoxAccessStatus =
  | { status: 'ok'; profiles: FirefoxProfile[]; selectedProfile: string | null; cookieCount: number }
  | { status: 'permissionDenied'; message: string }
  | { status: 'notInstalled'; message: string }
  | { status: 'error'; message: string }

export interface BinaryHealth {
  ytdlpOk: boolean
  ytdlpVersion: string | null
  ytdlpPath: string
  ffmpegOk: boolean
  ffmpegVersion: string | null
  ffmpegPath: string
  ffprobeOk: boolean
  ffprobePath: string
}

export interface DiskUsage {
  managedBytes: number
  linkedBytes: number
  tempBytes: number
  thumbnailBytes: number
  totalVideos: number
  watchedBytes: number
}

export interface AppBootstrap {
  serverBaseUrl: string
  serverToken: string
  settings: Settings
  binaryHealth: BinaryHealth
  diskUsage: DiskUsage
}

export interface OptimizeProgressEvent {
  videoId: string
  progressPct: number
}

export interface DownloadProgressEvent {
  id: string
  status: DownloadStatus
  progressPct: number
  speedBytesPerSec: number | null
  etaSec: number | null
  downloadedBytes: number
  totalBytes: number | null
}

export interface DownloadStatusEvent {
  job: DownloadJob
}

export interface OnlineUrlEvent {
  url: string
  youtubeId: string | null
  isVideoPage: boolean
  matchingVideos: Video[]
}

export interface ListVideosQuery {
  search: string | null
  filter: LibraryFilter
  sort: LibrarySort
  collectionId: string | null
}

export interface WebviewBounds {
  x: number
  y: number
  width: number
  height: number
}
