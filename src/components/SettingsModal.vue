<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  Check,
  CheckCircle2,
  ChevronDown,
  CircleAlert,
  FolderOpen,
  HardDrive,
  LoaderCircle,
  Plus,
  RefreshCw,
  Settings2,
  ShieldAlert,
  TerminalSquare,
  Trash2,
  Wifi,
  XCircle,
} from 'lucide-vue-next'
import { open } from '@tauri-apps/plugin-dialog'
import { api, isTauriRuntime } from '../api/client'
import type {
  CookieSource,
  FirefoxAccessStatus,
  KnownNetworkRule,
  NetworkPolicyMode,
  QualityPreset,
  Settings,
  ThemeMode,
  UnknownNetworkBehavior,
} from '../types/tubevault'
import { useTubeVault } from '../composables/useTubeVault'
import { useTheme } from '../composables/useTheme'
import AppModal from './AppModal.vue'

const props = defineProps<{ settings: Settings }>()
const emit = defineEmits<{ close: []; saved: [settings: Settings] }>()
const vault = useTubeVault()
const theme = useTheme()
const draft = ref<Settings>({ ...props.settings })
const firefoxStatus = ref<FirefoxAccessStatus | null>(null)
const checkingFirefox = ref(false)
const saving = ref(false)
const checkingBinaries = ref(false)
const error = ref<string | null>(null)
const cookieOptions: { value: CookieSource; label: string }[] = [
  { value: 'firefox', label: 'Firefox (Empfohlen)' },
  { value: 'chrome', label: 'Chrome' },
  { value: 'safari', label: 'Safari' },
  { value: 'cookiesTxt', label: 'cookies.txt' },
  { value: 'none', label: 'Aus' },
]
const qualityOptions: { value: QualityPreset; label: string }[] = [
  { value: 'best4k', label: 'Beste (bis 4K)' },
  { value: 'p1080', label: '1080p' },
  { value: 'p720', label: '720p' },
  { value: 'p480', label: '480p' },
  { value: 'audioOnly', label: 'Nur Audio (M4A)' },
]
const themeOptions: { value: ThemeMode; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'dark', label: 'Dunkel' },
  { value: 'light', label: 'Hell' },
]
const binaryHealth = computed(() => vault.bootstrap.value?.binaryHealth)

const policyOptions: { value: NetworkPolicyMode; label: string }[] = [
  { value: 'allowAll', label: 'Alle erlauben' },
  { value: 'allowlist', label: 'Nur erlaubte Netzwerke (Allowlist)' },
  { value: 'blocklist', label: 'Blockierte Netzwerke ausschließen (Blocklist)' },
]
const unknownBehaviorOptions: { value: UnknownNetworkBehavior; label: string }[] = [
  { value: 'pause', label: 'Pausieren bis erlaubtes Netz verfügbar' },
  { value: 'allow', label: 'Erlauben' },
]
const networkStatus = computed(() => vault.networkStatus.value)
const knownNetworks = computed(() => vault.knownNetworks.value)
const networkBusy = ref(false)
const newAllowedOnAdd = ref(true)
const currentNetworkLabel = computed(() => {
  const status = networkStatus.value
  if (!status) return 'Netzwerk-Status wird geladen…'
  if (!status.isOnline) return 'Offline'
  if (status.ssidRedacted) return status.interfaceName ?? 'WLAN (SSID verborgen)'
  return status.ssid ?? status.interfaceName ?? 'Unbekanntes Netzwerk'
})
const canAddCurrentNetwork = computed(() => {
  const status = networkStatus.value
  return !!status && status.isOnline && !!(status.ssid || status.interfaceName) && !status.ssidRedacted
})

async function addCurrentNetwork(): Promise<void> {
  const status = networkStatus.value
  if (!status || !canAddCurrentNetwork.value || networkBusy.value) return
  const name = status.ssid ?? status.interfaceName ?? 'Netzwerk'
  const now = new Date().toISOString()
  const rule: KnownNetworkRule = {
    id: '',
    name,
    ssid: status.ssid,
    interfaceName: status.interfaceName,
    isHotspot: status.isHotspot,
    allowed: newAllowedOnAdd.value,
    createdAt: now,
    updatedAt: now,
  }
  networkBusy.value = true
  error.value = null
  try {
    await api.upsertKnownNetwork(rule)
    await vault.refreshNetworkState()
  } catch (errorValue) {
    error.value = `Netzwerk konnte nicht gespeichert werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    networkBusy.value = false
  }
}

async function toggleNetworkRule(rule: KnownNetworkRule): Promise<void> {
  if (networkBusy.value) return
  networkBusy.value = true
  error.value = null
  try {
    await api.upsertKnownNetwork({ ...rule, allowed: !rule.allowed, updatedAt: new Date().toISOString() })
    await vault.refreshNetworkState()
  } catch (errorValue) {
    error.value = `Netzwerkregel konnte nicht aktualisiert werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    networkBusy.value = false
  }
}

async function removeNetworkRule(rule: KnownNetworkRule): Promise<void> {
  if (networkBusy.value) return
  networkBusy.value = true
  error.value = null
  try {
    await api.deleteKnownNetwork(rule.id)
    await vault.refreshNetworkState()
  } catch (errorValue) {
    error.value = `Netzwerkregel konnte nicht gelöscht werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    networkBusy.value = false
  }
}

async function checkFirefox(): Promise<void> {
  if (draft.value.cookieSource !== 'firefox' || !isTauriRuntime()) return
  checkingFirefox.value = true
  error.value = null
  try {
    firefoxStatus.value = await api.checkFirefoxAccess(draft.value.firefoxProfile)
  } catch (errorValue) {
    firefoxStatus.value = { status: 'error', message: errorValue instanceof Error ? errorValue.message : String(errorValue) }
  } finally {
    checkingFirefox.value = false
  }
}

async function chooseLibrary(): Promise<void> {
  if (!isTauriRuntime()) return
  const result = await open({ directory: true, multiple: false, defaultPath: draft.value.libraryDir })
  if (typeof result === 'string') draft.value.libraryDir = result
}

async function chooseCookiesTxt(): Promise<void> {
  if (!isTauriRuntime()) return
  const result = await open({ multiple: false, filters: [{ name: 'Cookie-Datei', extensions: ['txt'] }] })
  if (typeof result === 'string') draft.value.cookiesTxtPath = result
}

async function recheckBinaries(): Promise<void> {
  checkingBinaries.value = true
  try {
    const health = await api.checkBinaries()
    if (vault.bootstrap.value) vault.bootstrap.value.binaryHealth = health
  } catch (errorValue) {
    error.value = `Werkzeuge konnten nicht geprüft werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    checkingBinaries.value = false
  }
}

function selectTheme(value: ThemeMode): void {
  draft.value.theme = value
  theme.setTheme(value)
}

async function save(): Promise<void> {
  saving.value = true
  error.value = null
  try {
    const updated = await api.updateSettings(draft.value)
    theme.setTheme(updated.theme)
    vault.settings.value = updated
    if (vault.bootstrap.value) vault.bootstrap.value.settings = updated
    emit('saved', updated)
    emit('close')
  } catch (errorValue) {
    error.value = `Einstellungen konnten nicht gesichert werden: ${errorValue instanceof Error ? errorValue.message : String(errorValue)}`
  } finally {
    saving.value = false
  }
}

function cancel(): void {
  theme.setTheme(props.settings.theme)
  emit('close')
}

watch(() => draft.value.cookieSource, () => {
  firefoxStatus.value = null
  void checkFirefox()
})
watch(() => draft.value.firefoxProfile, () => {
  if (draft.value.cookieSource === 'firefox' && firefoxStatus.value?.status === 'ok') void checkFirefox()
})
onMounted(() => {
  theme.setTheme(props.settings.theme)
  void checkFirefox()
  void vault.refreshNetworkState()
})
</script>

<template>
  <AppModal title="Einstellungen" width="720px" :busy="saving" @close="cancel">
    <form id="settings-form" class="space-y-7" @submit.prevent="save">
      <section aria-labelledby="settings-library">
        <h2 id="settings-library" class="mb-3 flex items-center gap-2 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100"><HardDrive :size="16" class="text-zinc-400" /> Mediathek-Ordner</h2>
        <div class="flex gap-2">
          <label for="library-dir" class="sr-only">Mediathek-Ordner</label>
          <input id="library-dir" v-model="draft.libraryDir" class="field min-w-0 flex-1" required />
          <button type="button" class="button-secondary" :disabled="!isTauriRuntime()" @click="chooseLibrary"><FolderOpen :size="14" /> Auswählen</button>
        </div>
        <p class="mt-2 text-[11px] leading-5 text-zinc-500 dark:text-zinc-400">Verwaltete Pfade werden relativ gespeichert. So lässt sich die komplette Mediathek später einfach auf eine externe SSD verschieben.</p>
      </section>

      <section class="border-t border-zinc-100 pt-5 dark:border-zinc-800" aria-labelledby="settings-cookies">
        <h2 id="settings-cookies" class="mb-3 flex items-center gap-2 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100"><ShieldAlert :size="16" class="text-zinc-400" /> Cookies & Session</h2>
        <label for="cookie-source" class="field-label">Cookie-Quelle für yt-dlp</label>
        <div class="relative">
          <select id="cookie-source" v-model="draft.cookieSource" class="field appearance-none pr-9">
            <option v-for="option in cookieOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
          </select>
          <ChevronDown :size="14" class="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-400" />
        </div>

        <div v-if="draft.cookieSource === 'firefox'" class="mt-3 rounded-xl border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-900/70">
          <div v-if="checkingFirefox" class="flex min-h-16 items-center gap-2 text-[12px] text-zinc-500 dark:text-zinc-400"><LoaderCircle :size="15" class="animate-spin" /> Firefox-Zugriff wird geprüft…</div>
          <template v-else-if="firefoxStatus?.status === 'permissionDenied'">
            <div class="flex items-start gap-3">
              <CircleAlert :size="20" class="mt-0.5 shrink-0 text-amber-500" />
              <div>
                <h3 class="text-[13px] font-semibold text-zinc-900 dark:text-zinc-100">Festplattenvollzugriff erforderlich</h3>
                <p class="mt-1.5 text-[12px] leading-5 text-zinc-600 dark:text-zinc-400">macOS schützt die Firefox-Cookies. Erlaube TubeVault unter <strong>Datenschutz & Sicherheit → Festplattenvollzugriff</strong> den Zugriff. Alternativ kannst du eine exportierte cookies.txt verwenden.</p>
                <p class="mt-1.5 text-[11px] text-zinc-500">{{ firefoxStatus.message }}</p>
                <div class="mt-3 flex flex-wrap gap-2">
                  <button type="button" class="button-primary" @click="api.openFullDiskAccessSettings()">Systemeinstellungen öffnen</button>
                  <button type="button" class="button-secondary" @click="checkFirefox"><RefreshCw :size="13" /> Zugriff erneut prüfen</button>
                </div>
              </div>
            </div>
          </template>
          <template v-else-if="firefoxStatus?.status === 'ok'">
            <div class="flex items-center gap-2 text-[12px] font-medium text-emerald-700 dark:text-emerald-400"><CheckCircle2 :size="16" /> Firefox-Cookie-Bridge ist bereit · {{ firefoxStatus.cookieCount }} Cookies erkannt</div>
            <label for="firefox-profile" class="field-label mt-3">Firefox-Profil</label>
            <select id="firefox-profile" v-model="draft.firefoxProfile" class="field">
              <option :value="null">Standardprofil</option>
              <option v-for="profile in firefoxStatus.profiles" :key="profile.path" :value="profile.name">{{ profile.name }}{{ profile.isDefault ? ' (Standard)' : '' }}</option>
            </select>
          </template>
          <div v-else-if="firefoxStatus" class="text-[12px] leading-5 text-zinc-600 dark:text-zinc-400">
            <p class="font-medium text-zinc-900 dark:text-zinc-100">{{ firefoxStatus.status === 'notInstalled' ? 'Firefox nicht gefunden' : 'Firefox-Zugriff nicht verfügbar' }}</p>
            <p class="mt-1">{{ firefoxStatus.message }}</p>
            <button type="button" class="button-secondary mt-3" @click="checkFirefox"><RefreshCw :size="13" /> Erneut prüfen</button>
          </div>
          <p v-else class="text-[12px] text-zinc-500">Firefox-Profile und Cookie-Zugriff werden beim Öffnen geprüft.</p>
        </div>

        <div v-if="draft.cookieSource === 'cookiesTxt'" class="mt-3">
          <label for="cookies-path" class="field-label">cookies.txt</label>
          <div class="flex gap-2">
            <input id="cookies-path" v-model="draft.cookiesTxtPath" class="field min-w-0 flex-1" placeholder="/Pfad/zu/cookies.txt" />
            <button type="button" class="button-secondary" :disabled="!isTauriRuntime()" @click="chooseCookiesTxt"><FolderOpen :size="14" /> Auswählen</button>
          </div>
          <p class="mt-2 text-[11px] text-zinc-500">Exportiere die Datei im Netscape-Format aus deinem Browser.</p>
        </div>
      </section>

      <section class="grid gap-5 border-t border-zinc-100 pt-5 dark:border-zinc-800 sm:grid-cols-2" aria-labelledby="settings-downloads">
        <h2 id="settings-downloads" class="col-span-full flex items-center gap-2 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100"><Settings2 :size="16" class="text-zinc-400" /> Downloads</h2>
        <div>
          <label for="default-quality" class="field-label">Standard-Qualität</label>
          <select id="default-quality" v-model="draft.defaultQuality" class="field"><option v-for="option in qualityOptions" :key="option.value" :value="option.value">{{ option.label }}</option></select>
        </div>
        <div>
          <label for="max-downloads" class="field-label">Gleichzeitige Downloads</label>
          <select id="max-downloads" v-model.number="draft.maxConcurrentDownloads" class="field"><option v-for="count in 4" :key="count" :value="count">{{ count }}</option></select>
        </div>
        <label class="col-span-full flex min-h-10 cursor-pointer items-center justify-between gap-4 rounded-lg bg-zinc-50 px-3 dark:bg-zinc-900">
          <span><span class="block text-[12px] font-medium text-zinc-800 dark:text-zinc-200">SponsorBlock-Markierungen</span><span class="mt-0.5 block text-[11px] text-zinc-500">Gesponserte Abschnitte in Kapiteln kennzeichnen</span></span>
          <input v-model="draft.sponsorblockEnabled" type="checkbox" class="size-4 shrink-0 accent-rose-600" />
        </label>
      </section>

      <section class="border-t border-zinc-100 pt-5 dark:border-zinc-800" aria-labelledby="settings-networks">
        <h2 id="settings-networks" class="mb-3 flex items-center gap-2 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100"><Wifi :size="16" class="text-zinc-400" /> Bekannte Netzwerke & Download-Regeln</h2>

        <label for="network-policy" class="field-label">Richtlinie</label>
        <select id="network-policy" v-model="draft.networkPolicyMode" class="field" data-testid="network-policy-mode">
          <option v-for="option in policyOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>

        <label for="unknown-network" class="field-label mt-4">Standardverhalten für unbekannte Netzwerke</label>
        <select id="unknown-network" v-model="draft.unknownNetworkBehavior" class="field" data-testid="unknown-network-behavior">
          <option v-for="option in unknownBehaviorOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>

        <div class="mt-4 rounded-xl border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-900/70">
          <p class="text-[12px] font-medium text-zinc-800 dark:text-zinc-200">Aktuelles Netzwerk</p>
          <p class="mt-1 text-[12px] text-zinc-600 dark:text-zinc-400" data-testid="current-network-label">{{ currentNetworkLabel }}</p>
          <p v-if="networkStatus?.ssidRedacted" class="mt-2 text-[11px] leading-5 text-amber-700 dark:text-amber-400" data-testid="ssid-redacted-hint">
            macOS verbirgt die SSID ohne Ortungsdienste-Berechtigung. Das aktuelle Netzwerk kann daher nicht automatisch hinzugefügt werden.
          </p>
          <div class="mt-3 flex flex-wrap items-center gap-2">
            <select v-model="newAllowedOnAdd" class="field min-h-8 w-auto text-[12px]" aria-label="Regeltyp">
              <option :value="true">Erlaubt</option>
              <option :value="false">Blockiert</option>
            </select>
            <button type="button" class="button-secondary" :disabled="!canAddCurrentNetwork || networkBusy" data-testid="add-current-network" @click="addCurrentNetwork">
              <Plus :size="14" /> Aktuelles Netzwerk hinzufügen
            </button>
          </div>
        </div>

        <ul v-if="knownNetworks.length > 0" role="list" class="mt-4 divide-y divide-zinc-100 rounded-xl border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800" data-testid="known-networks-list">
          <li v-for="rule in knownNetworks" :key="rule.id" class="flex items-center gap-3 px-3 py-2.5">
            <div class="min-w-0 flex-1">
              <p class="truncate text-[12px] font-medium text-zinc-800 dark:text-zinc-200">{{ rule.name }}</p>
              <p class="mt-0.5 truncate text-[11px] text-zinc-500">{{ [rule.ssid, rule.interfaceName].filter(Boolean).join(' · ') || 'Kein Netzwerk-Identifier' }}{{ rule.isHotspot ? ' · Hotspot' : '' }}</p>
            </div>
            <button type="button" class="min-h-7 shrink-0 rounded-md px-2.5 text-[11px] font-medium" :class="rule.allowed ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950 dark:text-emerald-300' : 'bg-rose-50 text-rose-700 dark:bg-rose-950 dark:text-rose-300'" :disabled="networkBusy" :aria-pressed="rule.allowed" data-testid="toggle-network-rule" @click="toggleNetworkRule(rule)">
              {{ rule.allowed ? 'Erlaubt' : 'Blockiert' }}
            </button>
            <button type="button" class="button-ghost min-h-7 shrink-0 px-2 text-rose-600 dark:text-rose-400" :disabled="networkBusy" :aria-label="`${rule.name} löschen`" data-testid="delete-network-rule" @click="removeNetworkRule(rule)">
              <Trash2 :size="13" />
            </button>
          </li>
        </ul>
        <p v-else class="mt-4 text-[11px] text-zinc-500" data-testid="known-networks-empty">Noch keine bekannten Netzwerke gespeichert.</p>
      </section>

      <section class="border-t border-zinc-100 pt-5 dark:border-zinc-800" aria-labelledby="settings-appearance">
        <h2 id="settings-appearance" class="mb-3 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100">Erscheinungsbild</h2>
        <div class="inline-flex rounded-lg bg-zinc-100 p-0.5 dark:bg-zinc-800" aria-label="Theme">
          <button v-for="option in themeOptions" :key="option.value" type="button" class="min-h-8 rounded-md px-4 text-[12px] font-medium" :class="draft.theme === option.value ? 'bg-white text-zinc-950 shadow-sm dark:bg-zinc-700 dark:text-zinc-50' : 'text-zinc-500 dark:text-zinc-400'" :aria-pressed="draft.theme === option.value" @click="selectTheme(option.value)">{{ option.label }}</button>
        </div>
      </section>

      <section class="border-t border-zinc-100 pt-5 dark:border-zinc-800" aria-labelledby="settings-binaries">
        <div class="mb-3 flex items-center justify-between gap-3">
          <h2 id="settings-binaries" class="flex items-center gap-2 text-[14px] font-semibold text-zinc-900 dark:text-zinc-100"><TerminalSquare :size="16" class="text-zinc-400" /> Werkzeuge</h2>
          <button type="button" class="button-ghost min-h-7 px-2 text-[11px]" :disabled="checkingBinaries" @click="recheckBinaries"><RefreshCw :size="12" :class="checkingBinaries ? 'animate-spin' : ''" /> Erneut prüfen</button>
        </div>
        <dl class="divide-y divide-zinc-100 rounded-xl border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800">
          <div v-for="binary in [
            { name: 'yt-dlp', ok: binaryHealth?.ytdlpOk, version: binaryHealth?.ytdlpVersion, path: binaryHealth?.ytdlpPath ?? draft.ytdlpPath },
            { name: 'ffmpeg', ok: binaryHealth?.ffmpegOk, version: binaryHealth?.ffmpegVersion, path: binaryHealth?.ffmpegPath ?? draft.ffmpegPath },
            { name: 'ffprobe', ok: binaryHealth?.ffprobeOk, version: null, path: binaryHealth?.ffprobePath ?? draft.ffprobePath },
          ]" :key="binary.name" class="flex items-center gap-3 px-3 py-2.5">
            <dt class="w-16 text-[12px] font-medium text-zinc-700 dark:text-zinc-300">{{ binary.name }}</dt>
            <dd class="flex min-w-0 flex-1 items-center gap-2 text-[11px]">
              <CheckCircle2 v-if="binary.ok" :size="14" class="shrink-0 text-emerald-500" /><XCircle v-else :size="14" class="shrink-0 text-rose-500" />
              <span class="truncate text-zinc-500 dark:text-zinc-400" :title="binary.path">{{ binary.version ?? binary.path }}</span>
            </dd>
          </div>
        </dl>
      </section>

      <p v-if="error" class="rounded-lg border border-rose-200 bg-rose-50 px-3 py-2.5 text-[12px] leading-5 text-rose-700 dark:border-rose-900 dark:bg-rose-950/40 dark:text-rose-300" role="alert">{{ error }}</p>
    </form>
    <template #footer>
      <button type="button" class="button-secondary" :disabled="saving" @click="cancel">Abbrechen</button>
      <button type="submit" form="settings-form" class="button-primary" :disabled="saving"><LoaderCircle v-if="saving" :size="14" class="animate-spin" /><Check v-else :size="14" /> {{ saving ? 'Wird gesichert…' : 'Einstellungen sichern' }}</button>
    </template>
  </AppModal>
</template>
