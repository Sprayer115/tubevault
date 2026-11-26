<script setup lang="ts">
import { ref } from 'vue'
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Download,
  FolderInput,
  Library,
  LoaderCircle,
  Play,
  RefreshCw,
  RotateCw,
  Settings2,
  Plus,
  ShieldAlert,
  WifiOff,
  X,
  Youtube,
} from 'lucide-vue-next'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'

const vault = useTubeVault()
const sessionFeedback = ref<string | null>(null)

async function syncSession(): Promise<void> {
  sessionFeedback.value = null
  const success = await vault.syncFirefoxSession()
  sessionFeedback.value = success ? 'Session aktualisiert' : 'Firefox-Zugriff prüfen'
  if (success) setTimeout(() => { sessionFeedback.value = null }, 3000)
}
</script>

<template>
  <header class="relative z-20 shrink-0 border-b border-zinc-200 bg-white dark:border-zinc-800 dark:bg-zinc-900">
    <div class="flex h-14 items-center gap-4 px-4">
      <div class="flex shrink-0 items-center gap-2.5">
        <svg class="size-7 shrink-0" viewBox="0 0 1024 1024" fill="none" aria-hidden="true" shape-rendering="geometricPrecision">
          <defs>
            <linearGradient id="topbar-logo-bg" x1="512" y1="100" x2="512" y2="924" gradientUnits="userSpaceOnUse">
              <stop stop-color="#18181B" />
              <stop offset="0.48" stop-color="#111113" />
              <stop offset="1" stop-color="#09090B" />
            </linearGradient>
            <radialGradient id="topbar-logo-top-light" cx="512" cy="128" r="540" gradientUnits="userSpaceOnUse">
              <stop stop-color="#FFFFFF" stop-opacity="0.065" />
              <stop offset="0.52" stop-color="#FFFFFF" stop-opacity="0.014" />
              <stop offset="1" stop-color="#FFFFFF" stop-opacity="0" />
            </radialGradient>
            <linearGradient id="topbar-logo-rim" x1="170" y1="120" x2="854" y2="120" gradientUnits="userSpaceOnUse">
              <stop stop-color="#FFFFFF" stop-opacity="0" />
              <stop offset="0.22" stop-color="#FFFFFF" stop-opacity="0.18" />
              <stop offset="0.5" stop-color="#FFFFFF" stop-opacity="0.4" />
              <stop offset="0.78" stop-color="#FFFFFF" stop-opacity="0.18" />
              <stop offset="1" stop-color="#FFFFFF" stop-opacity="0" />
            </linearGradient>
            <linearGradient id="topbar-logo-silver" x1="404" y1="294" x2="584" y2="690" gradientUnits="userSpaceOnUse">
              <stop stop-color="#FFFFFF" />
              <stop offset="0.52" stop-color="#F4F4F5" />
              <stop offset="1" stop-color="#D4D4D8" />
            </linearGradient>
            <linearGradient id="topbar-logo-coral" x1="524" y1="534" x2="524" y2="786" gradientUnits="userSpaceOnUse">
              <stop stop-color="#EF4444" />
              <stop offset="1" stop-color="#E11D48" />
            </linearGradient>
          </defs>
          <path d="M512 100C605.52 100 757.10 104.19 792.56 112.84C828.03 121.50 851.89 134.55 870.67 153.33C889.45 172.11 902.50 195.97 911.16 231.44C919.81 266.90 924 418.48 924 512C924 605.52 919.81 757.10 911.16 792.56C902.50 828.03 889.45 851.89 870.67 870.67C851.89 889.45 828.03 902.50 792.56 911.16C757.10 919.81 605.52 924 512 924C418.48 924 266.90 919.81 231.44 911.16C195.97 902.50 172.11 889.45 153.33 870.67C134.55 851.89 121.50 828.03 112.84 792.56C104.19 757.10 100 605.52 100 512C100 418.48 104.19 266.90 112.84 231.44C121.50 195.97 134.55 172.11 153.33 153.33C172.11 134.55 195.97 121.50 231.44 112.84C266.90 104.19 418.48 100 512 100Z" fill="url(#topbar-logo-bg)" stroke="#FFFFFF" stroke-opacity="0.075" stroke-width="2.5" />
          <path d="M512 100C605.52 100 757.10 104.19 792.56 112.84C828.03 121.50 851.89 134.55 870.67 153.33C889.45 172.11 902.50 195.97 911.16 231.44C919.81 266.90 924 418.48 924 512C924 605.52 919.81 757.10 911.16 792.56C902.50 828.03 889.45 851.89 870.67 870.67C851.89 889.45 828.03 902.50 792.56 911.16C757.10 919.81 605.52 924 512 924C418.48 924 266.90 919.81 231.44 911.16C195.97 902.50 172.11 889.45 153.33 870.67C134.55 851.89 121.50 828.03 112.84 792.56C104.19 757.10 100 605.52 100 512C100 418.48 104.19 266.90 112.84 231.44C121.50 195.97 134.55 172.11 153.33 153.33C172.11 134.55 195.97 121.50 231.44 112.84C266.90 104.19 418.48 100 512 100Z" fill="url(#topbar-logo-top-light)" />
          <path d="M174 180C235 123 347 104 512 104C677 104 789 123 850 180" stroke="url(#topbar-logo-rim)" stroke-width="4" stroke-linecap="round" />
          <path d="M478 554Q478 534 498 534H550Q570 534 570 554V642H624Q648 642 634 662L534 774Q524 786 514 774L414 662Q400 642 424 642H478V554Z" fill="url(#topbar-logo-coral)" />
          <path d="M365 285Q340 270 340 302V660Q340 692 365 677L690 500Q716 481 690 462L365 285Z" fill="url(#topbar-logo-silver)" />
        </svg>
        <span class="text-[15px] font-semibold tracking-[-0.02em]">TubeVault</span>
      </div>

      <div class="flex min-w-0 flex-1 justify-center">
        <div class="flex rounded-lg bg-zinc-100 p-0.5 dark:bg-zinc-800" aria-label="App-Modus">
          <button
            type="button"
            class="flex min-h-7 items-center gap-1.5 rounded-[6px] px-3 text-[12px] font-medium transition-colors"
            :class="vault.activeMode.value === 'offline' ? 'bg-white text-zinc-950 shadow-sm dark:bg-zinc-700 dark:text-zinc-50' : 'text-zinc-500 hover:text-zinc-800 dark:text-zinc-400 dark:hover:text-zinc-200'"
            :aria-pressed="vault.activeMode.value === 'offline'"
            @click="vault.setMode('offline')"
          >
            <Library :size="14" aria-hidden="true" />
            Offline-Mediathek
          </button>
          <button
            type="button"
            class="flex min-h-7 items-center gap-1.5 rounded-[6px] px-3 text-[12px] font-medium transition-colors"
            :class="vault.activeMode.value === 'online' ? 'bg-white text-zinc-950 shadow-sm dark:bg-zinc-700 dark:text-zinc-50' : 'text-zinc-500 hover:text-zinc-800 dark:text-zinc-400 dark:hover:text-zinc-200'"
            :aria-pressed="vault.activeMode.value === 'online'"
            @click="vault.setMode('online')"
          >
            <Youtube :size="14" aria-hidden="true" />
            Online (YouTube)
          </button>
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <button type="button" class="button-secondary" @click="vault.openDownloads()">
          <Plus :size="14" aria-hidden="true" />
          <span class="hidden xl:inline">URL laden</span><span class="xl:hidden">URL</span>
        </button>
        <button type="button" class="button-secondary" @click="vault.openImport()">
          <FolderInput :size="14" aria-hidden="true" />
          <span class="hidden xl:inline">Import</span><span class="xl:hidden">Import</span>
        </button>
        <button type="button" class="icon-button ml-0.5" aria-label="Einstellungen" title="Einstellungen" @click="vault.openSettings()">
          <Settings2 :size="18" aria-hidden="true" />
        </button>
      </div>
    </div>

    <div v-if="vault.activeMode.value === 'online'" class="flex min-h-11 flex-wrap items-center gap-2 border-t border-zinc-100 bg-zinc-50/80 px-3 py-1.5 dark:border-zinc-800 dark:bg-zinc-900">
      <div class="flex items-center gap-0.5">
        <button type="button" class="icon-button size-7" aria-label="Zurück" title="Zurück" @click="api.onlineGoBack()">
          <ArrowLeft :size="15" aria-hidden="true" />
        </button>
        <button type="button" class="icon-button size-7" aria-label="Vorwärts" title="Vorwärts" @click="api.onlineGoForward()">
          <ArrowRight :size="15" aria-hidden="true" />
        </button>
        <button type="button" class="icon-button size-7" aria-label="Neu laden" title="Neu laden" @click="api.onlineReload()">
          <RotateCw :size="14" aria-hidden="true" />
        </button>
      </div>

      <div class="flex h-7 min-w-0 max-w-[360px] flex-1 items-center gap-2 rounded-md border border-zinc-200 bg-white px-2.5 text-[12px] text-zinc-500 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-400">
        <Youtube :size="13" class="shrink-0" aria-hidden="true" />
        <span class="truncate">{{ vault.onlineState.value?.isVideoPage ? vault.onlineState.value.url : 'YouTube durchsuchen' }}</span>
      </div>

      <div class="ml-auto flex items-center gap-1.5">
        <template v-if="vault.onlineState.value?.isVideoPage && vault.onlineState.value.matchingVideos.length > 0">
          <button type="button" class="button-primary min-h-7 px-2.5 text-[12px]" @click="vault.openPlayer(vault.onlineState.value!.matchingVideos[0]!)">
            <Play :size="13" fill="currentColor" aria-hidden="true" />
            Offline abspielen
          </button>
          <button type="button" class="button-secondary min-h-7 px-2.5 text-[12px]" @click="vault.openDownloads(vault.onlineState.value?.url ?? '')">
            <Download :size="13" aria-hidden="true" />
            Weitere Qualität laden
          </button>
        </template>
        <button
          v-else-if="vault.onlineState.value?.isVideoPage"
          type="button"
          class="button-primary min-h-7 px-2.5 text-[12px]"
          @click="vault.openDownloads(vault.onlineState.value?.url ?? '')"
        >
          <Download :size="13" aria-hidden="true" />
          Dieses Video laden
        </button>
        <span v-if="sessionFeedback" class="flex items-center gap-1 text-[11px] text-zinc-500 dark:text-zinc-400" role="status">
          <CheckCircle2 v-if="!vault.firefoxAccessWarning.value" :size="13" class="text-emerald-600" aria-hidden="true" />
          {{ sessionFeedback }}
        </span>
        <button
          v-if="vault.firefoxAccessWarning.value"
          type="button"
          class="button-ghost min-h-7 px-2 text-[11px] text-amber-700 dark:text-amber-400"
          :title="vault.firefoxAccessWarning.value"
          @click="vault.openSettings()"
        >
          <ShieldAlert :size="13" aria-hidden="true" /> Zugriff prüfen
        </button>
        <button type="button" class="button-ghost min-h-7 px-2 text-[11px]" @click="syncSession">
          <RefreshCw :size="12" aria-hidden="true" />
          Session neu laden
        </button>
      </div>
    </div>

    <div v-if="vault.toast.value && vault.shouldShowOnlineWebview.value" class="flex items-center justify-center gap-2 border-t border-zinc-200 bg-zinc-900 px-4 py-1.5 text-[12px] text-zinc-100 dark:border-zinc-800" role="status">
      <CheckCircle2 :size="14" class="shrink-0 text-emerald-400" aria-hidden="true" />
      <span>{{ vault.toast.value }}</span>
    </div>

    <div v-if="vault.offlineFallbackBanner.value" class="flex items-center justify-center gap-3 border-t border-amber-200 bg-amber-50 px-4 py-2 text-[12px] text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/50 dark:text-amber-200">
      <WifiOff :size="14" aria-hidden="true" />
      <span>Offline erkannt — Mediathek geöffnet</span>
      <button type="button" class="inline-flex min-h-6 items-center gap-1 rounded-md px-2 font-medium hover:bg-amber-100 dark:hover:bg-amber-900/50" :disabled="vault.isCheckingConnectivity.value" @click="vault.checkConnectivityAndResume()">
        <LoaderCircle v-if="vault.isCheckingConnectivity.value" :size="12" class="animate-spin" aria-hidden="true" />
        <RefreshCw v-else :size="12" aria-hidden="true" />
        Erneut prüfen
      </button>
      <button type="button" class="icon-button size-6 text-amber-700 hover:bg-amber-100 hover:text-amber-950 dark:text-amber-300" aria-label="Hinweis schließen" @click="vault.offlineFallbackBanner.value = false">
        <X :size="13" aria-hidden="true" />
      </button>
    </div>
  </header>
</template>
