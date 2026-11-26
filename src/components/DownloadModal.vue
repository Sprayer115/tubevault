<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  Check,
  ChevronDown,
  CircleAlert,
  Cpu,
  Download,
  FileVideo2,
  LoaderCircle,
  Search,
} from 'lucide-vue-next'
import { api } from '../api/client'
import type { Collection, FormatStream, ProbeResult, QualityPreset } from '../types/tubevault'
import { formatBytes, formatDuration } from '../composables/useFormatters'
import AppModal from './AppModal.vue'
import CollectionCheckboxes from './CollectionCheckboxes.vue'

const defaultQualityPresets: Record<QualityPreset, { formatSelector: string; qualityLabel: string; mediaType: 'video' | 'audio'; needsTranscode: boolean }> = {
  best4k: { formatSelector: 'bestvideo[height<=2160]+bestaudio/best', qualityLabel: 'Beste (bis 4K)', mediaType: 'video', needsTranscode: true },
  p1080: { formatSelector: 'bestvideo[height<=1080]+bestaudio/best[height<=1080]', qualityLabel: '1080p', mediaType: 'video', needsTranscode: false },
  p720: { formatSelector: 'bestvideo[height<=720]+bestaudio/best[height<=720]', qualityLabel: '720p', mediaType: 'video', needsTranscode: false },
  p480: { formatSelector: 'bestvideo[height<=480]+bestaudio/best[height<=480]', qualityLabel: '480p', mediaType: 'video', needsTranscode: false },
  audioOnly: { formatSelector: 'bestaudio[ext=m4a]/bestaudio', qualityLabel: 'Nur Audio (M4A)', mediaType: 'audio', needsTranscode: false },
}

const props = withDefaults(defineProps<{
  initialUrl?: string
  collections?: Collection[]
  defaultQuality?: QualityPreset
}>(), {
  initialUrl: '',
  collections: () => [],
  defaultQuality: 'best4k',
})

const emit = defineEmits<{ close: []; started: [] }>()
const url = ref(props.initialUrl)
const probing = ref(false)
const probeResult = ref<ProbeResult | null>(null)
const selectedPreset = ref<QualityPreset>(props.defaultQuality)
const selectedFormatId = ref<string | null>(null)
const expertOpen = ref(false)
const keepOriginalCodec = ref(false)
const selectedCollections = ref<string[]>([])
const submitting = ref(false)
const deferring = ref(false)
const error = ref<string | null>(null)
let probeSequence = 0
let disposed = false
onBeforeUnmount(() => { disposed = true })

const selectedOption = computed(() => probeResult.value?.presets.find((option) => option.preset === selectedPreset.value))
const canStart = computed(() => !!probeResult.value && !submitting.value && (selectedOption.value?.available || !!selectedFormatId.value))
const safeProbeThumbnailUrl = computed(() => {
  const thumb = probeResult.value?.thumbnailUrl
  return thumb && /^https?:\/\//i.test(thumb) ? thumb : null
})

watch(() => props.initialUrl, (value) => { url.value = value })
watch(url, (value) => {
  if (probeResult.value && value.trim() !== probeResult.value.url) {
    probeResult.value = null
    selectedFormatId.value = null
    error.value = null
  }
})

function message(errorValue: unknown): string {
  return errorValue instanceof Error ? errorValue.message : String(errorValue)
}

async function loadInfo(): Promise<void> {
  const trimmed = url.value.trim()
  if (!trimmed) return
  const sequence = ++probeSequence
  probing.value = true
  error.value = null
  probeResult.value = null
  selectedFormatId.value = null
  try {
    const result = await api.probeUrl(trimmed)
    if (disposed || sequence !== probeSequence) return
    probeResult.value = result
    const preferred = result.presets.find((option) => option.preset === selectedPreset.value && option.available)
    const firstAvailable = result.presets.find((option) => option.available)
    selectedPreset.value = preferred?.preset ?? firstAvailable?.preset ?? props.defaultQuality
  } catch (errorValue) {
    if (!disposed && sequence === probeSequence) error.value = `Video-Infos konnten nicht geladen werden: ${message(errorValue)}`
  } finally {
    if (!disposed && sequence === probeSequence) probing.value = false
  }
}

function selectPreset(preset: QualityPreset): void {
  selectedPreset.value = preset
  selectedFormatId.value = null
}

function selectFormat(format: FormatStream): void {
  selectedFormatId.value = format.formatId
}

async function deferProbe(): Promise<void> {
  const trimmed = url.value.trim()
  if (!trimmed || deferring.value || submitting.value) return
  const preset = defaultQualityPresets[selectedPreset.value]
  deferring.value = true
  error.value = null
  try {
    await api.startDownload({
      url: trimmed,
      youtubeId: null,
      title: null,
      channel: null,
      thumbnailUrl: null,
      formatSelector: preset.formatSelector,
      qualityLabel: preset.qualityLabel,
      mediaType: preset.mediaType,
      keepOriginalCodec: false,
      needsTranscode: preset.needsTranscode,
      collectionIds: selectedCollections.value,
      allowDeferredProbe: true,
    })
    emit('started')
    emit('close')
  } catch (errorValue) {
    error.value = `Download konnte nicht in die Warteschlange gelegt werden: ${message(errorValue)}`
  } finally {
    deferring.value = false
  }
}

async function start(): Promise<void> {
  const result = probeResult.value
  const option = selectedOption.value
  if (!result || submitting.value) return
  if (!selectedFormatId.value && !option) return

  const expertFormat = result.formats.find((format) => format.formatId === selectedFormatId.value)
  const hasVideo = expertFormat?.hasVideo ?? option?.mediaType !== 'audio'
  const formatSelector = expertFormat?.formatId ?? option?.formatSelector
  if (!formatSelector) return

  submitting.value = true
  error.value = null
  try {
    await api.startDownload({
      url: result.url,
      youtubeId: result.youtubeId,
      title: result.title,
      channel: result.channel,
      thumbnailUrl: result.thumbnailUrl,
      formatSelector,
      qualityLabel: expertFormat ? `${expertFormat.resolution} · ${expertFormat.ext.toUpperCase()}` : option?.qualityLabel ?? 'Benutzerdefiniert',
      mediaType: hasVideo ? 'video' : 'audio',
      keepOriginalCodec: keepOriginalCodec.value,
      needsTranscode: keepOriginalCodec.value ? false : (expertFormat
        ? /vp9|av01|av1|opus/i.test(`${expertFormat.vcodec ?? ''} ${expertFormat.acodec ?? ''}`)
          || ['webm', 'mkv'].includes(expertFormat.ext.toLowerCase())
          || (expertFormat.height ?? 0) > 1080
        : option?.needsTranscode ?? false),
      chapters: result.chapters,
      collectionIds: selectedCollections.value,
    })
    emit('started')
    emit('close')
  } catch (errorValue) {
    error.value = `Download konnte nicht gestartet werden: ${message(errorValue)}`
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <AppModal title="Video herunterladen" width="700px" :busy="submitting" @close="emit('close')">
    <form id="download-form" class="space-y-5" @submit.prevent="probeResult ? start() : loadInfo()">
      <div>
        <label for="download-url" class="field-label">YouTube-URL</label>
        <div class="flex gap-2">
          <input id="download-url" v-model="url" type="url" class="field min-w-0 flex-1" placeholder="https://www.youtube.com/watch?v=…" required autofocus :disabled="probing || submitting" />
          <button type="button" class="button-secondary" :disabled="!url.trim() || probing || submitting" data-testid="probe-url" @click="loadInfo">
            <LoaderCircle v-if="probing" :size="14" class="animate-spin" aria-hidden="true" />
            <Search v-else :size="14" aria-hidden="true" />
            {{ probing ? 'Wird geladen…' : 'Infos laden' }}
          </button>
        </div>
      </div>

      <p v-if="error" class="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2.5 text-[12px] leading-5 text-rose-700 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-300" role="alert">{{ error }}</p>

      <div v-if="error && !probeResult" class="rounded-xl border border-amber-200 bg-amber-50 p-4 dark:border-amber-900 dark:bg-amber-950/40">
        <p class="text-[12px] leading-5 text-amber-900 dark:text-amber-200">Keine Video-Infos verfügbar (offline oder Netzwerk blockiert?). Du kannst die URL trotzdem mit der Standardqualität speichern – TubeVault lädt die Infos später automatisch nach.</p>
        <button type="button" class="button-secondary mt-3" :disabled="deferring || !url.trim()" data-testid="defer-download" @click="deferProbe">
          <LoaderCircle v-if="deferring" :size="14" class="animate-spin" aria-hidden="true" />
          <Download v-else :size="14" aria-hidden="true" />
          {{ deferring ? 'Wird gespeichert…' : 'Offline in Warteschlange legen' }}
        </button>
      </div>

      <template v-if="probeResult">
        <section class="rounded-xl border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-900/70" aria-label="Video-Informationen">
          <div class="flex gap-3">
            <img v-if="safeProbeThumbnailUrl" :src="safeProbeThumbnailUrl" alt="" class="hidden aspect-video w-28 rounded-lg object-cover sm:block" />
            <div class="min-w-0 flex-1">
              <h2 class="line-clamp-2 text-[14px] font-semibold leading-5 text-zinc-900 dark:text-zinc-100">{{ probeResult.title }}</h2>
              <p class="mt-1 text-[12px] text-zinc-500 dark:text-zinc-400">{{ probeResult.channel }} · {{ formatDuration(probeResult.durationSec) }}</p>
              <p v-if="probeResult.existingVideos.length > 0" class="mt-2 inline-flex items-center gap-1.5 rounded-md bg-amber-100 px-2 py-1 text-[11px] font-medium text-amber-900 dark:bg-amber-950 dark:text-amber-200" data-testid="duplicate-badge">
                <CircleAlert :size="13" aria-hidden="true" /> Bereits in Mediathek ({{ probeResult.existingVideos.length }} {{ probeResult.existingVideos.length === 1 ? 'Version' : 'Versionen' }})
              </p>
            </div>
          </div>
        </section>

        <fieldset>
          <legend class="mb-2.5 text-[12px] font-medium text-zinc-600 dark:text-zinc-400">Qualitäts-Preset</legend>
          <div class="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
            <label
              v-for="option in probeResult.presets"
              :key="option.preset"
              class="relative flex min-h-[82px] cursor-pointer rounded-xl border p-3 transition-colors"
              :class="[
                selectedPreset === option.preset && !selectedFormatId ? 'border-rose-400 bg-rose-50/70 dark:border-rose-700 dark:bg-rose-950/30' : 'border-zinc-200 bg-white hover:border-zinc-300 dark:border-zinc-700 dark:bg-zinc-900 dark:hover:border-zinc-600',
                !option.available ? 'cursor-not-allowed opacity-45' : '',
              ]"
              data-testid="quality-preset"
            >
              <input type="radio" name="quality" class="mt-0.5 size-4 shrink-0 accent-rose-600" :value="option.preset" :checked="selectedPreset === option.preset && !selectedFormatId" :disabled="!option.available" @change="selectPreset(option.preset)" />
              <span class="ml-2.5 min-w-0">
                <span class="block text-[12px] font-semibold text-zinc-900 dark:text-zinc-100">{{ option.label }}</span>
                <span class="mt-1 block text-[11px] tabular-nums text-zinc-500 dark:text-zinc-400">{{ option.estimatedBytes ? `ca. ${formatBytes(option.estimatedBytes)}` : 'Größe unbekannt' }}</span>
                <span v-if="option.needsTranscode" class="mt-1.5 inline-flex items-center gap-1 text-[9px] font-medium text-zinc-500 dark:text-zinc-400"><Cpu :size="10" aria-hidden="true" /> Hardware-Transcoding</span>
              </span>
            </label>
          </div>
        </fieldset>

        <div class="rounded-xl border border-zinc-200 dark:border-zinc-800">
          <button type="button" class="flex min-h-11 w-full items-center justify-between px-3.5 text-left text-[12px] font-medium text-zinc-700 dark:text-zinc-300" :aria-expanded="expertOpen" @click="expertOpen = !expertOpen">
            <span class="flex items-center gap-2"><FileVideo2 :size="15" aria-hidden="true" /> Experten-Formatwahl</span>
            <ChevronDown :size="15" class="transition-transform" :class="expertOpen ? 'rotate-180' : ''" aria-hidden="true" />
          </button>
          <div v-if="expertOpen" class="scrollbar-subtle max-h-64 overflow-auto border-t border-zinc-200 dark:border-zinc-800">
            <table class="w-full border-collapse text-left text-[10px]">
              <thead class="sticky top-0 bg-zinc-100 text-zinc-500 dark:bg-zinc-800 dark:text-zinc-400">
                <tr><th scope="col" class="px-3 py-2 font-medium">Format</th><th scope="col" class="px-2 py-2 font-medium">Auflösung</th><th scope="col" class="px-2 py-2 font-medium">FPS</th><th scope="col" class="px-2 py-2 font-medium">Codecs</th><th scope="col" class="px-3 py-2 text-right font-medium">Größe</th></tr>
              </thead>
              <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                <tr v-for="format in probeResult.formats" :key="format.formatId" class="cursor-pointer hover:bg-zinc-50 dark:hover:bg-zinc-800/50" :class="selectedFormatId === format.formatId ? 'bg-rose-50 dark:bg-rose-950/30' : ''" @click="selectFormat(format)">
                  <td class="px-3 py-2"><label class="flex cursor-pointer items-center gap-2"><input type="radio" name="format" class="accent-rose-600" :checked="selectedFormatId === format.formatId" :aria-label="`Format ${format.formatId} wählen`" @change="selectFormat(format)" /><span class="font-medium">{{ format.formatId }}</span><span class="uppercase text-zinc-400">{{ format.ext }}</span></label></td>
                  <td class="px-2 py-2">{{ format.resolution }}</td>
                  <td class="px-2 py-2 tabular-nums">{{ format.fps ?? '—' }}</td>
                  <td class="max-w-40 truncate px-2 py-2 text-zinc-500" :title="`${format.vcodec ?? ''} ${format.acodec ?? ''}`">{{ format.vcodec ?? '—' }} / {{ format.acodec ?? '—' }}</td>
                  <td class="px-3 py-2 text-right tabular-nums">{{ format.filesizeBytes ? formatBytes(format.filesizeBytes) : '—' }}</td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-if="selectedFormatId" class="flex items-center justify-between gap-3 border-t border-zinc-200 px-3.5 py-2 text-[11px] text-rose-600 dark:border-zinc-800 dark:text-rose-400">
            <span>Expertenformat {{ selectedFormatId }} ausgewählt.</span>
            <button type="button" class="button-ghost min-h-6 px-2 text-[11px]" @click="selectedFormatId = null">Zurück zum Preset</button>
          </div>
        </div>

        <label class="flex min-h-8 cursor-pointer items-start gap-2.5 text-[12px] leading-5 text-zinc-700 dark:text-zinc-300">
          <input v-model="keepOriginalCodec" type="checkbox" class="mt-0.5 size-4 shrink-0 accent-rose-600" />
          <span>Original-Codec behalten (kein Transcoding)<span class="mt-0.5 block text-[11px] text-zinc-500 dark:text-zinc-400">VP9, AV1 und Opus können im integrierten Player inkompatibel sein.</span></span>
        </label>

        <CollectionCheckboxes v-model="selectedCollections" :collections="collections" />
      </template>
    </form>

    <template #footer>
      <button type="button" class="button-secondary" :disabled="submitting" @click="emit('close')">Abbrechen</button>
      <button v-if="probeResult" type="button" class="button-primary" :disabled="!canStart" data-testid="start-download" @click="start">
        <LoaderCircle v-if="submitting" :size="14" class="animate-spin" aria-hidden="true" />
        <Download v-else :size="14" aria-hidden="true" />
        {{ submitting ? 'Wird gestartet…' : 'Download starten' }}
      </button>
      <button v-else type="button" class="button-primary" :disabled="!url.trim() || probing" @click="loadInfo">
        <Check :size="14" aria-hidden="true" /> Infos laden
      </button>
    </template>
  </AppModal>
</template>
