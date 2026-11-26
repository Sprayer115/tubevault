<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from 'vue'
import { ShieldAlert, Youtube } from 'lucide-vue-next'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'

const host = useTemplateRef<HTMLDivElement>('host')
const vault = useTubeVault()
let observer: ResizeObserver | null = null
let frame = 0

function updateBounds(): void {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    const element = host.value
    if (!element || vault.activeMode.value !== 'online') return
    const rect = element.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return
    void api.onlineSetBounds({
      x: rect.x,
      y: rect.y,
      width: rect.width,
      height: rect.height,
    }).catch((error) => console.warn('Online-WebView-Größe konnte nicht gesetzt werden:', error))
  })
}

onMounted(() => {
  updateBounds()
  if (typeof ResizeObserver !== 'undefined' && host.value) {
    observer = new ResizeObserver(updateBounds)
    observer.observe(host.value)
  }
  window.addEventListener('resize', updateBounds)
})

onBeforeUnmount(() => {
  observer?.disconnect()
  window.removeEventListener('resize', updateBounds)
  cancelAnimationFrame(frame)
})
</script>

<template>
  <div ref="host" class="relative min-h-0 min-w-0 flex-1 overflow-hidden bg-zinc-100 dark:bg-zinc-950">
    <div class="absolute inset-0 flex items-center justify-center p-8 text-center">
      <div class="max-w-sm">
        <span class="mx-auto mb-4 flex size-12 items-center justify-center rounded-2xl border border-zinc-200 bg-white text-rose-600 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
          <ShieldAlert v-if="vault.firefoxAccessWarning.value" :size="22" class="text-amber-500" aria-hidden="true" />
          <Youtube v-else :size="23" aria-hidden="true" />
        </span>
        <h1 class="text-[16px] font-semibold text-zinc-800 dark:text-zinc-200">
          {{ vault.firefoxAccessWarning.value ? 'Firefox-Zugriff erforderlich' : 'YouTube wird geladen…' }}
        </h1>
        <p v-if="vault.firefoxAccessWarning.value" class="mt-2 text-[13px] leading-6 text-zinc-500 dark:text-zinc-400">
          {{ vault.firefoxAccessWarning.value }}
        </p>
        <p v-else class="mt-2 text-[13px] text-zinc-500 dark:text-zinc-400">
          Deine YouTube-Session bleibt in der geschützten WebView.
        </p>
        <button v-if="vault.firefoxAccessWarning.value" type="button" class="button-secondary mt-4" @click="vault.openSettings()">
          Einstellungen öffnen
        </button>
      </div>
    </div>
  </div>
</template>
