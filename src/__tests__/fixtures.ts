import type { DownloadJob, KnownNetworkRule, NetworkStatus, Settings, Video } from '../types/tubevault'

export function makeVideo(overrides: Partial<Video> = {}): Video {
  return {
    id: 'video-1',
    youtubeId: 'abc123',
    sourceUrl: 'https://www.youtube.com/watch?v=abc123',
    title: 'Ein ruhiger Tag in den Alpen',
    channel: 'Bergblick',
    description: 'Naturaufnahmen',
    durationSec: 600,
    filePath: 'Bergblick/alpen.mp4',
    resolvedPath: '/Users/simon/Movies/TubeVault/Bergblick/alpen.mp4',
    fileExists: true,
    isManagedFile: true,
    fileSizeBytes: 150_000_000,
    width: 1920,
    height: 1080,
    fps: 30,
    videoCodec: 'avc1',
    audioCodec: 'mp4a',
    mediaType: 'video',
    qualityLabel: '1080p',
    thumbnailPath: null,
    thumbnailUrl: null,
    streamUrl: 'http://127.0.0.1:12345/video/video-1?token=test',
    chapters: [],
    watchPositionSec: 0,
    watched: false,
    origin: 'downloaded',
    collectionIds: [],
    createdAt: '2026-11-26T10:00:00Z',
    lastWatchedAt: null,
    ...overrides,
  }
}

export const testSettings: Settings = {
  libraryDir: '/Users/simon/Movies/TubeVault',
  cookieSource: 'firefox',
  firefoxProfile: null,
  cookiesTxtPath: null,
  defaultQuality: 'best4k',
  maxConcurrentDownloads: 2,
  sponsorblockEnabled: false,
  theme: 'system',
  ytdlpPath: '/opt/homebrew/bin/yt-dlp',
  ffmpegPath: '/opt/homebrew/bin/ffmpeg',
  ffprobePath: '/opt/homebrew/bin/ffprobe',
  networkPolicyMode: 'allowAll',
  unknownNetworkBehavior: 'pause',
}

export function makeDownloadJob(overrides: Partial<DownloadJob> = {}): DownloadJob {
  return {
    id: 'job-1',
    url: 'https://www.youtube.com/watch?v=abc123',
    youtubeId: 'abc123',
    title: 'Alpenvideo',
    channel: 'Bergblick',
    localThumbnailPath: null,
    thumbnailUrl: null,
    formatSelector: 'best',
    qualityLabel: '1080p',
    mediaType: 'video',
    keepOriginalCodec: false,
    includeSponsorblock: false,
    needsTranscode: false,
    tempDir: '/tmp/job-1',
    status: 'paused',
    progressPct: 0,
    speedBytesPerSec: null,
    etaSec: null,
    downloadedBytes: 0,
    totalBytes: null,
    errorMessage: null,
    videoId: null,
    chapters: [],
    collectionIds: [],
    createdAt: '2026-11-26T10:00:00Z',
    updatedAt: '2026-11-26T10:00:00Z',
    pauseReason: null,
    manualOverride: false,
    retryCount: 0,
    nextRetryAt: null,
    ...overrides,
  }
}

export function makeNetworkStatus(overrides: Partial<NetworkStatus> = {}): NetworkStatus {
  return {
    isOnline: true,
    ssid: 'Heimnetz',
    ssidRedacted: false,
    interfaceName: 'en0',
    isHotspot: false,
    downloadsAllowed: true,
    blockReason: null,
    matchedRuleId: null,
    ...overrides,
  }
}

export function makeKnownNetwork(overrides: Partial<KnownNetworkRule> = {}): KnownNetworkRule {
  return {
    id: 'rule-1',
    name: 'Heimnetz',
    ssid: 'Heimnetz',
    interfaceName: 'en0',
    isHotspot: false,
    allowed: true,
    createdAt: '2026-11-26T10:00:00Z',
    updatedAt: '2026-11-26T10:00:00Z',
    ...overrides,
  }
}
