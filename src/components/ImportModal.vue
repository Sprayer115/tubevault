<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { FileUp, FolderOpen, Link2, LoaderCircle, Upload } from 'lucide-vue-next'
import { open } from '@tauri-apps/plugin-dialog'
import { api, isTauriRuntime } from '../api/client'
import type { Collection, ImportMode } from '../types/tubevault'
import AppModal from './AppModal.vue'
import CollectionCheckboxes from './CollectionCheckboxes.vue'

const props = withDefaults(defineProps<{
  initialPath?: string | null
  collections?: Collection[]
}>(), { initialPath: null, collections: () => [] })
const emit = defineEmits<{ close: []; imported: [] }>()

const sourcePath = ref(props.initialPath ?? '')
watch(() => props.initialPath, (value) => {
  if (value) sourcePath.value = value
})
const mode = ref<ImportMode>('copy')
const youtubeUrl = ref('')
const fetchOnlineMetadata = ref(false)
const titleOverride = ref('')
const channelOverride = ref('')
const selectedCollections = ref<string[]>([])
const submitting = ref(false)
const error = ref<string | null>(null)
const dragActive = ref(false)

const modes: { id: ImportMode; title: string; description: string }[] = [
  { id: 'copy', title: 'Kopieren (Empfohlen)', description: 'Original bleibt unverändert' },
  { id: 'move', title: 'Verschieben', description: 'Datei in Mediathek bewegen' },
  { id: 'link', title: 'Nur verlinken', description: 'Quelldatei bleibt am Ort' },
]
const fileName = computed(() => sourcePath.value.split('/').filter(Boolean).pop() ?? sourcePath.value)

async function chooseFile(): Promise<void> {
  error.value = null
  if (!isTauriRuntime()) return
  try {
    const result = await open({
      multiple: false,
      filters: [{ name: 'Mediendateien', extensions: ['mp4', 'm4v', 'mov', 'mkv', 'webm', 'm4a', 'mp3', 'opus', 'wav'] }],
    })
    if (typeof result === 'string') sourcePath.value = result
  } catch (errorValue) {
    error.value = `Dateidialog konnte nicht geöffnet werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  }
}

function dropped(event: DragEvent): void {
  dragActive.value = false
  const file = event.dataTransfer?.files[0] as (File & { path?: string }) | undefined
  if (file?.path) sourcePath.value = file.path
  else error.value = 'Der Dateipfad ist im Browser nicht verfügbar. Bitte unten manuell eingeben.'
}

async function importFile(): Promise<void> {
  if (!sourcePath.value.trim() || submitting.value) return
  submitting.value = true
  error.value = null
  try {
    await api.importLocalFile({
      sourcePath: sourcePath.value.trim(),
      mode: mode.value,
      youtubeUrl: youtubeUrl.value.trim() || null,
      fetchOnlineMetadata: fetchOnlineMetadata.value && !!youtubeUrl.value.trim(),
      titleOverride: titleOverride.value.trim() || null,
      channelOverride: channelOverride.value.trim() || null,
      collectionIds: selectedCollections.value,
    })
    emit('imported')
    emit('close')
  } catch (errorValue) {
    error.value = `Import fehlgeschlagen: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <AppModal title="Lokale Datei importieren" width="620px" :busy="submitting" @close="emit('close')">
    <form id="import-form" class="space-y-5" @submit.prevent="importFile">
      <div
        class="rounded-xl border border-dashed p-5 text-center transition-colors"
        :class="dragActive ? 'border-rose-400 bg-rose-50 dark:bg-rose-950/30' : 'border-zinc-300 bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900/60'"
        @dragenter.prevent="dragActive = true"
        @dragover.prevent="dragActive = true"
        @dragleave.prevent="dragActive = false"
        @drop.prevent.stop="dropped"
      >
        <Upload :size="24" class="mx-auto text-zinc-400" aria-hidden="true" />
        <p class="mt-2 text-[13px] font-medium text-zinc-700 dark:text-zinc-300">{{ fileName || 'Mediendatei hier ablegen' }}</p>
        <p class="mt-1 text-[11px] text-zinc-500 dark:text-zinc-400">MP4, MOV, MKV, WebM, M4A, MP3, Opus oder WAV</p>
        <button type="button" class="button-secondary mt-3" :disabled="!isTauriRuntime()" @click="chooseFile"><FolderOpen :size="14" /> Datei auswählen</button>
      </div>

      <div>
        <label for="import-path" class="field-label">Dateipfad</label>
        <input id="import-path" v-model="sourcePath" class="field" placeholder="/Pfad/zur/Datei.mp4" required autofocus />
      </div>

      <fieldset>
        <legend class="mb-2 text-[12px] font-medium text-zinc-600 dark:text-zinc-400">Importmodus</legend>
        <div class="grid gap-2 sm:grid-cols-3">
          <label v-for="item in modes" :key="item.id" class="flex min-h-[86px] cursor-pointer rounded-xl border p-3" :class="mode === item.id ? 'border-rose-400 bg-rose-50/60 dark:border-rose-700 dark:bg-rose-950/30' : 'border-zinc-200 dark:border-zinc-700'">
            <input v-model="mode" type="radio" name="import-mode" class="mt-0.5 size-4 shrink-0 accent-rose-600" :value="item.id" />
            <span class="ml-2"><span class="block text-[11px] font-semibold leading-4 text-zinc-900 dark:text-zinc-100">{{ item.title }}</span><span class="mt-1 block text-[10px] leading-4 text-zinc-500 dark:text-zinc-400">{{ item.description }}</span></span>
          </label>
        </div>
        <p v-if="mode === 'link'" class="mt-2 text-[11px] leading-5 text-amber-700 dark:text-amber-400">Beim Entfernen aus TubeVault bleibt die verlinkte Originaldatei immer erhalten.</p>
      </fieldset>

      <div class="border-t border-zinc-100 pt-4 dark:border-zinc-800">
        <label for="import-url" class="field-label"><span class="inline-flex items-center gap-1.5"><Link2 :size="12" /> YouTube-URL (optional)</span></label>
        <input id="import-url" v-model="youtubeUrl" type="url" class="field" placeholder="https://www.youtube.com/watch?v=…" />
        <label class="mt-2.5 flex min-h-6 items-center gap-2 text-[12px] text-zinc-600 dark:text-zinc-300">
          <input v-model="fetchOnlineMetadata" type="checkbox" class="size-4 accent-rose-600" :disabled="!youtubeUrl.trim()" /> Metadaten & Thumbnail online laden
        </label>
      </div>

      <div class="grid gap-3 sm:grid-cols-2">
        <div><label for="import-title" class="field-label">Titel (optional)</label><input id="import-title" v-model="titleOverride" class="field" placeholder="Aus Dateinamen übernehmen" /></div>
        <div><label for="import-channel" class="field-label">Kanal (optional)</label><input id="import-channel" v-model="channelOverride" class="field" placeholder="Kanalname" /></div>
      </div>

      <CollectionCheckboxes v-model="selectedCollections" :collections="collections" />
      <p v-if="error" class="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2.5 text-[12px] leading-5 text-rose-700 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-300" role="alert">{{ error }}</p>
    </form>
    <template #footer>
      <button type="button" class="button-secondary" :disabled="submitting" @click="emit('close')">Abbrechen</button>
      <button type="submit" form="import-form" class="button-primary" :disabled="!sourcePath.trim() || submitting">
        <LoaderCircle v-if="submitting" :size="14" class="animate-spin" /><FileUp v-else :size="14" /> {{ submitting ? 'Wird importiert…' : 'Import starten' }}
      </button>
    </template>
  </AppModal>
</template>
