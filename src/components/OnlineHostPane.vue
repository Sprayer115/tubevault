<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from 'vue'
import { ShieldAlert, Youtube } from 'lucide-vue-next'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'

const host = useTemplateRef<HTMLDivElement>('host')
const vault = useTubeVault()
let observer: ResizeObserver | null = null
let frame = 0
let poll: ReturnType<typeof setInterval> | undefined
let lastSent = ''

// Die native YouTube-WebView liegt über dem HTML. Rutscht die Kopfzeile (Buttons, Toast, Banner),
// ändert sich die Position des Hosts, ohne dass sich zwingend seine Größe ändert. Deshalb wird die
// Position bei jeder Layoutänderung und zusätzlich per Polling gegen den zuletzt gesendeten Wert geprüft.
function updateBounds(force = false): void {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    const element = host.value
    if (!element || vault.activeMode.value !== 'online') return
    const rect = element.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return
    const bounds = {
      x: Math.round(rect.x),
      y: Math.round(rect.y),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
    }
    const key = `${bounds.x},${bounds.y},${bounds.width},${bounds.height}`
    if (!force && key === lastSent) return
    lastSent = key
    void api.onlineSetBounds(bounds).catch((error) => {
      lastSent = ''
      console.warn('Online-WebView-Größe konnte nicht gesetzt werden:', error)
    })
  })
}

onMounted(() => {
  updateBounds(true)
  if (typeof ResizeObserver !== 'undefined' && host.value) {
    observer = new ResizeObserver(() => updateBounds())
    observer.observe(host.value)
    observer.observe(document.body)
  }
  window.addEventListener('resize', onResize)
  poll = setInterval(() => updateBounds(), 250)
})

function onResize(): void {
  // Vollbild/Titelleiste ändern den nativen Inset, ohne dass sich das DOM-Rechteck ändert.
  updateBounds(true)
}

onBeforeUnmount(() => {
  observer?.disconnect()
  if (poll) clearInterval(poll)
  window.removeEventListener('resize', onResize)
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
