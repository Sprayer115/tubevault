<script setup lang="ts">
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import {
  CheckCheck,
  ChevronRight,
  Download,
  Folder,
  HardDrive,
  History,
  Library,
  Pencil,
  Plus,
  Trash2,
  X,
} from 'lucide-vue-next'
import { useTubeVault } from '../composables/useTubeVault'
import { formatBytes } from '../composables/useFormatters'
import type { OfflineView } from '../composables/useTubeVault'

const vault = useTubeVault()
const creating = ref(false)
const newName = ref('')
const newInput = useTemplateRef<HTMLInputElement>('newInput')
const renameInput = useTemplateRef<HTMLInputElement[]>('renameInput')
const editingId = ref<string | null>(null)
const editingName = ref('')
const confirmDeleteId = ref<string | null>(null)
const totalBytes = computed(() => (vault.diskUsage.value?.managedBytes ?? 0) + (vault.diskUsage.value?.tempBytes ?? 0))
const storagePercent = computed(() => {
  const disk = vault.diskUsage.value
  if (!disk) return 0
  const total = disk.managedBytes + disk.linkedBytes + disk.tempBytes + disk.thumbnailBytes
  return total > 0 ? Math.min(100, (totalBytes.value / total) * 100) : 0
})

const navigation = computed(() => [
  { id: 'library' as const, label: 'Mediathek', icon: Library, count: vault.libraryStats.value.total },
  { id: 'inProgress' as const, label: 'Weiterschauen', icon: History, count: vault.libraryStats.value.inProgress },
  { id: 'downloads' as const, label: 'Downloads', icon: Download, count: vault.activeDownloads.value.length },
  { id: 'cleanup' as const, label: 'Gesehene aufräumen', icon: CheckCheck, count: vault.libraryStats.value.watched },
])

function isActive(id: Exclude<OfflineView, 'collection'>): boolean {
  return vault.activeMode.value === 'offline' && vault.activeView.value === id
}

async function startCreate(): Promise<void> {
  creating.value = true
  newName.value = ''
  await nextTick()
  newInput.value?.focus()
}

async function submitCreate(): Promise<void> {
  if (!newName.value.trim()) return
  await vault.createCollection(newName.value)
  creating.value = false
}

async function startRename(id: string, name: string): Promise<void> {
  editingId.value = id
  editingName.value = name
  confirmDeleteId.value = null
  await nextTick()
  renameInput.value?.[0]?.focus()
}

async function submitRename(): Promise<void> {
  if (!editingId.value || !editingName.value.trim()) return
  await vault.renameCollection(editingId.value, editingName.value)
  editingId.value = null
}

async function confirmDelete(): Promise<void> {
  if (!confirmDeleteId.value) return
  await vault.deleteCollection(confirmDeleteId.value)
  confirmDeleteId.value = null
}
</script>

<template>
  <aside class="flex w-[218px] shrink-0 flex-col border-r border-zinc-200 bg-zinc-50 dark:border-zinc-800 dark:bg-zinc-900/70" aria-label="Mediathek-Navigation">
    <nav class="scrollbar-subtle min-h-0 flex-1 overflow-y-auto px-2.5 py-4" aria-label="Offline-Mediathek">
      <ul role="list" class="space-y-0.5">
        <li v-for="item in navigation" :key="item.id">
          <button
            type="button"
            class="group flex min-h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] transition-colors"
            :class="isActive(item.id) ? 'bg-zinc-200/75 font-medium text-zinc-950 dark:bg-zinc-800 dark:text-zinc-50' : 'text-zinc-600 hover:bg-zinc-100 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-200'"
            :aria-current="isActive(item.id) ? 'page' : undefined"
            @click="vault.selectView(item.id)"
          >
            <component :is="item.icon" :size="16" class="shrink-0 text-zinc-500 dark:text-zinc-400" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate">{{ item.label }}</span>
            <span
              class="rounded-md px-1.5 py-0.5 text-[10px] tabular-nums"
              :class="item.id === 'downloads' && item.count > 0 ? 'bg-rose-100 font-semibold text-rose-700 dark:bg-rose-950 dark:text-rose-300' : 'text-zinc-400 dark:text-zinc-500'"
            >{{ item.count }}</span>
          </button>
        </li>
      </ul>

      <div class="mb-2 mt-7 flex items-center justify-between px-2.5">
        <h2 class="text-[11px] font-semibold uppercase tracking-[0.08em] text-zinc-400 dark:text-zinc-500">Sammlungen</h2>
        <button type="button" class="icon-button size-6" aria-label="Neue Sammlung" title="Neue Sammlung" @click="startCreate">
          <Plus :size="14" aria-hidden="true" />
        </button>
      </div>

      <form v-if="creating" class="mb-2 px-1.5" @submit.prevent="submitCreate">
        <label for="new-collection" class="sr-only">Name der neuen Sammlung</label>
        <input id="new-collection" ref="newInput" v-model="newName" class="field min-h-8 px-2 text-[12px]" placeholder="Neue Sammlung" required @keydown.esc="creating = false" />
        <div class="mt-1.5 flex justify-end gap-1">
          <button type="button" class="button-ghost min-h-6 px-2 text-[11px]" @click="creating = false">Abbrechen</button>
          <button type="submit" class="button-primary min-h-6 px-2 text-[11px]">Erstellen</button>
        </div>
      </form>

      <p v-if="vault.collections.value.length === 0 && !creating" class="px-2.5 text-[12px] leading-5 text-zinc-400 dark:text-zinc-500">
        Videos hier übersichtlich gruppieren.
      </p>
      <ul role="list" class="space-y-0.5">
        <li v-for="collection in vault.collections.value" :key="collection.id" class="group relative">
          <form v-if="editingId === collection.id" class="px-1.5 py-1" @submit.prevent="submitRename">
            <label :for="`rename-${collection.id}`" class="sr-only">Sammlung umbenennen</label>
            <input :id="`rename-${collection.id}`" ref="renameInput" v-model="editingName" class="field min-h-8 px-2 text-[12px]" required @keydown.esc="editingId = null" />
            <div class="mt-1.5 flex justify-end gap-1">
              <button type="button" class="button-ghost min-h-6 px-2 text-[11px]" @click="editingId = null">Abbrechen</button>
              <button type="submit" class="button-primary min-h-6 px-2 text-[11px]">Sichern</button>
            </div>
          </form>
          <template v-else>
            <button
              type="button"
              class="flex min-h-8 w-full items-center gap-2 rounded-lg px-2.5 text-left text-[12px] transition-colors"
              :class="vault.activeCollectionId.value === collection.id && vault.activeMode.value === 'offline' ? 'bg-zinc-200/75 font-medium text-zinc-950 dark:bg-zinc-800 dark:text-zinc-50' : 'text-zinc-600 hover:bg-zinc-100 dark:text-zinc-400 dark:hover:bg-zinc-800/70'"
              :aria-current="vault.activeCollectionId.value === collection.id && vault.activeMode.value === 'offline' ? 'page' : undefined"
              @click="vault.selectCollection(collection.id)"
            >
              <Folder :size="14" class="shrink-0 text-zinc-400" aria-hidden="true" />
              <span class="min-w-0 flex-1 truncate">{{ collection.name }}</span>
              <span class="text-[10px] tabular-nums text-zinc-400 group-hover:hidden">{{ collection.videoCount }}</span>
              <ChevronRight :size="12" class="hidden text-zinc-400 group-hover:block" aria-hidden="true" />
            </button>
            <div class="absolute right-7 top-1 hidden rounded-md bg-white shadow-sm group-focus-within:flex group-hover:flex dark:bg-zinc-800">
              <button type="button" class="icon-button size-6" :aria-label="`Sammlung ${collection.name} umbenennen`" @click="startRename(collection.id, collection.name)">
                <Pencil :size="11" aria-hidden="true" />
              </button>
              <button type="button" class="icon-button size-6 hover:text-rose-600" :aria-label="`Sammlung ${collection.name} löschen`" @click="confirmDeleteId = confirmDeleteId === collection.id ? null : collection.id">
                <Trash2 :size="11" aria-hidden="true" />
              </button>
            </div>
            <div v-if="confirmDeleteId === collection.id" class="mx-1.5 mb-2 rounded-lg border border-zinc-200 bg-white p-2.5 text-[11px] shadow-sm dark:border-zinc-700 dark:bg-zinc-800">
              <p class="leading-4 text-zinc-600 dark:text-zinc-300">Sammlung löschen? Die Videos bleiben in der Mediathek.</p>
              <div class="mt-2 flex justify-end gap-1">
                <button type="button" class="button-ghost min-h-6 size-6 px-0" aria-label="Löschen abbrechen" @click="confirmDeleteId = null"><X :size="12" /></button>
                <button type="button" class="button-primary min-h-6 px-2 text-[11px]" @click="confirmDelete">Löschen</button>
              </div>
            </div>
          </template>
        </li>
      </ul>
    </nav>

    <footer class="border-t border-zinc-200 px-4 py-4 dark:border-zinc-800">
      <div class="flex items-center gap-2 text-[11px] font-medium text-zinc-500 dark:text-zinc-400">
        <HardDrive :size="13" aria-hidden="true" />
        Speicherbelegung
      </div>
      <div class="mt-2.5 h-1 overflow-hidden rounded-full bg-zinc-200 dark:bg-zinc-700" role="progressbar" aria-label="Belegter Mediathek-Speicher" :aria-valuenow="Math.round(storagePercent)" aria-valuemin="0" aria-valuemax="100">
        <div class="h-full rounded-full bg-zinc-400 dark:bg-zinc-500" :style="{ width: `${storagePercent}%` }" />
      </div>
      <p class="mt-2 text-[11px] tabular-nums text-zinc-500 dark:text-zinc-400">{{ formatBytes(totalBytes) }}</p>
      <p class="mt-0.5 text-[10px] text-zinc-400 dark:text-zinc-500">{{ vault.diskUsage.value?.totalVideos ?? vault.videos.value.length }} Videos · inkl. Arbeitsordner</p>
    </footer>
  </aside>
</template>
