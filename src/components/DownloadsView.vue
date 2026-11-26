<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  AlertCircle,
  Ban,
  CheckCircle2,
  Download,
  FileAudio,
  LoaderCircle,
  Pause,
  Play,
  PlayCircle,
  RotateCcw,
  Trash2,
  WifiOff,
} from 'lucide-vue-next'
import { api } from '../api/client'
import type { DownloadJob, DownloadStatus, PauseReason } from '../types/tubevault'
import { useTubeVault } from '../composables/useTubeVault'
import { formatBytes, formatEta, formatPercent, formatSpeed } from '../composables/useFormatters'

const emit = defineEmits<{ play: [videoId: string] }>()
const vault = useTubeVault()
const busyId = ref<string | null>(null)
const clearing = ref(false)
const statusLabels: Record<DownloadStatus, string> = {
  queued: 'Warteschlange',
  probing: 'Analysiere',
  downloading: 'Lädt',
  processing: 'Bereite auf',
  paused: 'Pausiert',
  completed: 'Fertig',
  failed: 'Fehler',
  cancelled: 'Abgebrochen',
}
const hasFinished = computed(() => vault.downloads.value.some((job) => ['completed', 'cancelled'].includes(job.status)))
const hasResumable = computed(() => vault.downloads.value.some((job) => ['paused', 'failed'].includes(job.status)))
const resumingAll = ref(false)
const networkStatus = computed(() => vault.networkStatus.value)
const networkBanner = computed(() => {
  const status = networkStatus.value
  if (!status) return null
  const hasNetworkPaused = vault.downloads.value.some((job) => job.status === 'paused' && (job.pauseReason === 'networkBlocked' || job.pauseReason === 'offline'))
  if (!hasNetworkPaused && status.downloadsAllowed) return null
  if (!status.isOnline) return 'Offline – Downloads warten auf eine Netzwerkverbindung.'
  if (!status.downloadsAllowed) {
    const name = status.ssid ?? status.interfaceName ?? 'aktuelles Netzwerk'
    return `Wartet auf erlaubtes Netzwerk (${name}). ${status.blockReason ?? ''}`.trim()
  }
  if (hasNetworkPaused) {
    const name = status.ssid ?? status.interfaceName ?? 'aktuelles Netzwerk'
    return `Wartet auf erlaubtes Netzwerk (${name}).`
  }
  return null
})

const pauseReasonLabels: Record<PauseReason, string> = {
  manual: 'Manuell pausiert',
  networkBlocked: 'Wartet auf erlaubtes Netzwerk',
  offline: 'Offline pausiert',
  errorBackoff: 'Nächster Versuch folgt…',
}

function pauseReasonText(job: DownloadJob): string | null {
  if (job.pauseReason === 'errorBackoff' && job.nextRetryAt) {
    const date = new Date(job.nextRetryAt)
    return `Nächster Versuch um ${date.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' })}`
  }
  return job.pauseReason ? pauseReasonLabels[job.pauseReason] : null
}

function safeThumbnail(url: string | null): string | null {
  if (!url) return null
  if (url.startsWith('http://127.0.0.1:')) return url
  return vault.activeMode.value === 'offline' ? null : (/^https?:\/\//i.test(url) ? url : null)
}

function statusClass(status: DownloadStatus): string {
  if (status === 'completed') return 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950 dark:text-emerald-300'
  if (status === 'failed') return 'bg-rose-50 text-rose-700 dark:bg-rose-950 dark:text-rose-300'
  if (status === 'downloading' || status === 'processing' || status === 'probing') return 'bg-blue-50 text-blue-700 dark:bg-blue-950 dark:text-blue-300'
  return 'bg-zinc-100 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-300'
}

async function run(job: DownloadJob, action: 'pause' | 'resume' | 'retry' | 'cancel' | 'override'): Promise<void> {
  busyId.value = job.id
  try {
    if (action === 'cancel') await api.cancelDownload(job.id)
    else {
      const updated = action === 'pause'
        ? await api.pauseDownload(job.id)
        : action === 'resume'
          ? await api.resumeDownload(job.id)
          : action === 'override'
            ? await api.overrideDownloadNetwork(job.id)
            : await api.retryDownload(job.id)
      const index = vault.downloads.value.findIndex((item) => item.id === job.id)
      if (index >= 0) vault.downloads.value[index] = updated
    }
    await vault.refreshDownloads()
  } catch (error) {
    vault.notify(`Aktion fehlgeschlagen: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    busyId.value = null
  }
}

async function resumeAll(): Promise<void> {
  resumingAll.value = true
  try {
    await api.resumeAllDownloads()
    await vault.refreshDownloads()
  } catch (error) {
    vault.notify(`Downloads konnten nicht fortgesetzt werden: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    resumingAll.value = false
  }
}

async function clearFinished(): Promise<void> {
  clearing.value = true
  try {
    await api.clearFinishedDownloads()
    await vault.refreshDownloads()
  } catch (error) {
    vault.notify(`Fertige Downloads konnten nicht geleert werden: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    clearing.value = false
  }
}
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col bg-white dark:bg-zinc-950" aria-labelledby="downloads-heading">
    <header class="flex shrink-0 items-center justify-between gap-4 border-b border-zinc-200 px-5 py-5 dark:border-zinc-800 sm:px-7">
      <div>
        <h1 id="downloads-heading" class="text-[22px] font-semibold tracking-[-0.025em] text-zinc-950 dark:text-zinc-50">Downloads</h1>
        <p class="mt-1 text-[12px] text-zinc-500 dark:text-zinc-400">{{ vault.activeDownloads.value.length }} aktiv · {{ vault.downloads.value.length }} gesamt</p>
      </div>
      <div class="flex items-center gap-2">
        <button v-if="hasResumable" type="button" class="button-primary" :disabled="resumingAll" data-testid="resume-all-downloads" @click="resumeAll">
          <PlayCircle :size="14" aria-hidden="true" /> {{ resumingAll ? 'Wird fortgesetzt…' : 'Alle fortsetzen' }}
        </button>
        <button type="button" class="button-secondary" :disabled="!hasFinished || clearing" @click="clearFinished">
          <Trash2 :size="14" aria-hidden="true" /> {{ clearing ? 'Wird geleert…' : 'Fertige leeren' }}
        </button>
      </div>
    </header>

    <div class="scrollbar-subtle min-h-0 flex-1 overflow-y-auto px-5 py-5 sm:px-7">
      <div v-if="networkBanner" class="mx-auto mb-4 flex max-w-5xl items-start gap-3 rounded-xl border border-amber-200 bg-amber-50 px-4 py-3 text-[12px] leading-5 text-amber-900 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-200" role="status" data-testid="network-banner">
        <WifiOff :size="16" class="mt-0.5 shrink-0" aria-hidden="true" />
        <span>{{ networkBanner }}</span>
      </div>

      <div v-if="vault.downloads.value.length === 0" class="flex min-h-[380px] items-center justify-center text-center">
        <div class="max-w-sm">
          <span class="mx-auto flex size-12 items-center justify-center rounded-2xl bg-zinc-100 text-zinc-500 dark:bg-zinc-900 dark:text-zinc-400"><Download :size="22" aria-hidden="true" /></span>
          <h2 class="mt-4 text-[16px] font-semibold">Keine Downloads</h2>
          <p class="mt-2 text-[13px] leading-6 text-zinc-500 dark:text-zinc-400">Füge eine YouTube-URL hinzu. Fortschritt, Tempo und Warteschlange erscheinen hier live.</p>
          <button type="button" class="button-primary mt-5" @click="vault.openDownloads()">URL herunterladen</button>
        </div>
      </div>

      <ul v-else role="list" class="mx-auto max-w-5xl space-y-3">
        <li v-for="job in vault.downloads.value" :key="job.id" class="rounded-xl border border-zinc-200 bg-white p-4 dark:border-zinc-800 dark:bg-zinc-900">
          <div class="flex gap-4">
            <div class="relative hidden aspect-video w-32 shrink-0 overflow-hidden rounded-lg bg-zinc-100 dark:bg-zinc-800 sm:block">
              <img v-if="safeThumbnail(job.thumbnailUrl)" :src="safeThumbnail(job.thumbnailUrl)!" alt="" class="size-full object-cover" />
              <div v-else class="flex size-full items-center justify-center text-zinc-400"><FileAudio v-if="job.mediaType === 'audio'" :size="24" /><Download v-else :size="24" /></div>
            </div>
            <div class="min-w-0 flex-1">
              <div class="flex items-start justify-between gap-3">
                <div class="min-w-0">
                  <h2 class="line-clamp-2 text-[13px] font-medium leading-5 text-zinc-900 dark:text-zinc-100">{{ job.title || job.url }}</h2>
                  <p class="mt-1 truncate text-[11px] text-zinc-500 dark:text-zinc-400">{{ job.channel || 'YouTube' }} · {{ job.qualityLabel }}</p>
                </div>
                <span class="badge shrink-0" :class="statusClass(job.status)">
                  <LoaderCircle v-if="['probing', 'processing'].includes(job.status)" :size="10" class="animate-spin" aria-hidden="true" />
                  <CheckCircle2 v-else-if="job.status === 'completed'" :size="10" aria-hidden="true" />
                  <AlertCircle v-else-if="job.status === 'failed'" :size="10" aria-hidden="true" />
                  {{ statusLabels[job.status] }}
                </span>
              </div>

              <div class="mt-3 flex items-center gap-3">
                <div class="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-zinc-100 dark:bg-zinc-700" role="progressbar" :aria-label="`Fortschritt ${job.title}`" :aria-valuenow="Math.round(job.progressPct)" aria-valuemin="0" aria-valuemax="100">
                  <div class="h-full rounded-full transition-[width] duration-200" :class="job.status === 'failed' ? 'bg-rose-500' : job.status === 'completed' ? 'bg-emerald-500' : 'bg-rose-500'" :style="{ width: `${Math.min(100, job.progressPct)}%` }" />
                </div>
                <span class="w-12 text-right text-[11px] font-medium tabular-nums text-zinc-600 dark:text-zinc-300">{{ formatPercent(job.progressPct) }}</span>
              </div>
              <div class="mt-1.5 flex flex-wrap gap-x-3 text-[10px] tabular-nums text-zinc-400 dark:text-zinc-500">
                <span>{{ formatBytes(job.downloadedBytes) }}<template v-if="job.totalBytes"> / {{ formatBytes(job.totalBytes) }}</template></span>
                <span>{{ formatSpeed(job.speedBytesPerSec) }}</span>
                <span v-if="['downloading', 'processing'].includes(job.status)">{{ formatEta(job.etaSec) }}</span>
              </div>

              <p v-if="pauseReasonText(job)" class="mt-2 text-[11px] leading-5 text-amber-700 dark:text-amber-400" data-testid="pause-reason">{{ pauseReasonText(job) }}</p>

              <p v-if="job.errorMessage" class="mt-2 text-[11px] leading-5 text-rose-600 dark:text-rose-400" role="alert">{{ job.errorMessage }}</p>

              <div class="mt-3 flex flex-wrap items-center gap-1.5">
                <button v-if="['queued', 'probing', 'downloading', 'processing'].includes(job.status)" type="button" class="button-secondary min-h-7 px-2.5 text-[11px]" :disabled="busyId === job.id" @click="run(job, 'pause')"><Pause :size="12" /> Pausieren</button>
                <button v-if="job.status === 'paused' && job.pauseReason !== 'networkBlocked' && job.pauseReason !== 'offline'" type="button" class="button-primary min-h-7 px-2.5 text-[11px]" :disabled="busyId === job.id" @click="run(job, 'resume')"><Play :size="12" /> Fortsetzen</button>
                <button v-if="job.status === 'paused' && (job.pauseReason === 'networkBlocked' || job.pauseReason === 'offline')" type="button" class="button-primary min-h-7 px-2.5 text-[11px]" :disabled="busyId === job.id" data-testid="override-network" @click="run(job, 'override')"><Play :size="12" /> Trotzdem jetzt laden</button>
                <button v-if="['failed', 'cancelled'].includes(job.status)" type="button" class="button-primary min-h-7 px-2.5 text-[11px]" :disabled="busyId === job.id" @click="run(job, 'retry')"><RotateCcw :size="12" /> Neu versuchen</button>
                <button v-if="job.status === 'completed' && job.videoId" type="button" class="button-primary min-h-7 px-2.5 text-[11px]" @click="emit('play', job.videoId)"><Play :size="12" fill="currentColor" /> Fertiges Video abspielen</button>
                <button v-if="job.status !== 'completed'" type="button" class="button-ghost min-h-7 px-2.5 text-[11px] text-rose-600 hover:text-rose-700 dark:text-rose-400" :disabled="busyId === job.id" @click="run(job, 'cancel')"><Ban :size="12" /> Abbrechen & löschen</button>
              </div>
            </div>
          </div>
        </li>
      </ul>
    </div>
  </section>
</template>
