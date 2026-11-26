<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { CheckCheck, HardDrive, Trash2 } from 'lucide-vue-next'
import { api } from '../api/client'
import type { Video } from '../types/tubevault'
import { useTubeVault } from '../composables/useTubeVault'
import { formatBytes, formatDuration } from '../composables/useFormatters'
import AppModal from './AppModal.vue'

const vault = useTubeVault()
const items = ref<Video[]>([])
const selected = ref<Set<string>>(new Set())
const loading = ref(true)
const confirming = ref(false)
const deleting = ref(false)
const selectedBytes = computed(() => items.value.filter((video) => selected.value.has(video.id)).reduce((sum, video) => sum + video.fileSizeBytes, 0))
const allSelected = computed(() => items.value.length > 0 && selected.value.size === items.value.length)

async function load(): Promise<void> {
  loading.value = true
  try {
    const result = await api.listWatchedForCleanup()
    items.value = [...result].sort((a, b) => b.fileSizeBytes - a.fileSizeBytes)
    selected.value = new Set()
  } catch (error) {
    vault.notify(`Gesehene Videos konnten nicht geladen werden: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    loading.value = false
  }
}

function toggle(id: string): void {
  const next = new Set(selected.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  selected.value = next
}

function toggleAll(): void {
  selected.value = allSelected.value ? new Set() : new Set(items.value.map((video) => video.id))
}

async function removeSelected(): Promise<void> {
  deleting.value = true
  try {
    await api.deleteVideosBulk([...selected.value])
    vault.notify('Ausgewählte Einträge wurden entfernt.')
    confirming.value = false
    await load()
    await vault.refreshLibrary()
  } catch (error) {
    vault.notify(`Löschen fehlgeschlagen: ${error instanceof Error ? error.message : String(error)}`)
  } finally {
    deleting.value = false
  }
}

onMounted(load)
watch(() => vault.activeView.value, (view) => { if (view === 'cleanup') void load() })
watch(confirming, (open, wasOpen) => {
  if (open !== wasOpen) void vault.setLocalModalOpen(open).catch(() => {})
})
watch(() => vault.activeMode.value, (mode) => {
  if (mode === 'online') confirming.value = false
})
onBeforeUnmount(() => {
  if (confirming.value) void vault.setLocalModalOpen(false)
})
</script>

<template>
  <section class="flex min-h-0 flex-1 flex-col bg-white dark:bg-zinc-950" aria-labelledby="cleanup-heading">
    <header class="shrink-0 border-b border-zinc-200 px-5 py-5 dark:border-zinc-800 sm:px-7">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 id="cleanup-heading" class="text-[22px] font-semibold tracking-[-0.025em]">Gesehene aufräumen</h1>
          <p class="mt-1 text-[12px] text-zinc-500 dark:text-zinc-400">Große, bereits gesehene Dateien gezielt freigeben.</p>
        </div>
        <div class="text-right">
          <p class="text-[16px] font-semibold tabular-nums text-rose-600 dark:text-rose-400">{{ formatBytes(selectedBytes) }} freigeben</p>
          <p class="mt-0.5 text-[11px] text-zinc-400">{{ selected.size }} ausgewählt</p>
        </div>
      </div>
      <div class="mt-5 flex items-center justify-between gap-3">
        <label class="inline-flex min-h-8 items-center gap-2 text-[12px] text-zinc-600 dark:text-zinc-300">
          <input type="checkbox" class="size-4 accent-rose-600" :checked="allSelected" :disabled="items.length === 0" @change="toggleAll" />
          Alle auswählen
        </label>
        <button type="button" class="button-primary" :disabled="selected.size === 0" @click="confirming = true"><Trash2 :size="14" /> Ausgewählte löschen</button>
      </div>
    </header>

    <div class="scrollbar-subtle min-h-0 flex-1 overflow-y-auto px-5 py-5 sm:px-7">
      <div v-if="loading" class="space-y-3" aria-label="Gesehene Videos werden geladen">
        <div v-for="index in 5" :key="index" class="h-20 animate-pulse rounded-xl bg-zinc-100 dark:bg-zinc-900" />
      </div>
      <div v-else-if="items.length === 0" class="flex min-h-[360px] items-center justify-center text-center">
        <div>
          <CheckCheck :size="30" class="mx-auto text-emerald-500" aria-hidden="true" />
          <h2 class="mt-4 text-[16px] font-semibold">Alles aufgeräumt</h2>
          <p class="mt-2 text-[13px] text-zinc-500 dark:text-zinc-400">Aktuell gibt es keine gesehenen Videos zum Freigeben.</p>
        </div>
      </div>
      <ul v-else role="list" class="mx-auto max-w-5xl space-y-2">
        <li v-for="video in items" :key="video.id">
          <label class="flex min-h-[76px] cursor-pointer items-center gap-3 rounded-xl border p-3 transition-colors" :class="selected.has(video.id) ? 'border-rose-200 bg-rose-50/50 dark:border-rose-900 dark:bg-rose-950/20' : 'border-zinc-200 bg-white hover:bg-zinc-50 dark:border-zinc-800 dark:bg-zinc-900 dark:hover:bg-zinc-800/70'">
            <input type="checkbox" class="size-4 shrink-0 accent-rose-600" :checked="selected.has(video.id)" :aria-label="`${video.title} auswählen`" @change="toggle(video.id)" />
            <div class="hidden size-12 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-zinc-100 text-zinc-400 dark:bg-zinc-800 sm:flex">
              <img v-if="video.thumbnailUrl" :src="video.thumbnailUrl" alt="" class="size-full object-cover" />
              <HardDrive v-else :size="19" />
            </div>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13px] font-medium text-zinc-900 dark:text-zinc-100">{{ video.title }}</p>
              <p class="mt-1 truncate text-[11px] text-zinc-500 dark:text-zinc-400">{{ video.channel }} · {{ formatDuration(video.durationSec) }} · {{ video.qualityLabel }}</p>
              <p v-if="!video.isManagedFile" class="mt-1 text-[10px] text-amber-700 dark:text-amber-400">Verlinkt · Quelldatei bleibt erhalten</p>
            </div>
            <span class="shrink-0 text-[13px] font-semibold tabular-nums text-zinc-700 dark:text-zinc-300">{{ formatBytes(video.fileSizeBytes) }}</span>
          </label>
        </li>
      </ul>
    </div>

    <AppModal v-if="confirming" title="Ausgewählte löschen?" width="500px" :busy="deleting" @close="!deleting && (confirming = false)">
      <p class="text-[14px] font-medium text-zinc-900 dark:text-zinc-100">{{ selected.size }} Einträge · {{ formatBytes(selectedBytes) }}</p>
      <p class="mt-3 text-[13px] leading-6 text-zinc-600 dark:text-zinc-400">Verwaltete Dateien werden in den macOS-Papierkorb gelegt. Bei verlinkten Importen wird nur der Mediathek-Eintrag entfernt; die Originaldateien bleiben erhalten.</p>
      <template #footer>
        <button type="button" class="button-secondary" autofocus :disabled="deleting" @click="confirming = false">Abbrechen</button>
        <button type="button" class="button-primary" :disabled="deleting" @click="removeSelected">{{ deleting ? 'Wird gelöscht…' : 'Ausgewählte löschen' }}</button>
      </template>
    </AppModal>
  </section>
</template>
