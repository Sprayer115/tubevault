import { computed, onBeforeUnmount, ref, watch } from 'vue'
import type { ThemeMode } from '../types/tubevault'

const themeMode = ref<ThemeMode>('system')
const systemDark = ref(false)
let mediaQuery: MediaQueryList | null = null
let mediaListener: ((event: MediaQueryListEvent) => void) | null = null
let consumers = 0

function resolvedDark(mode: ThemeMode): boolean {
  return mode === 'dark' || (mode === 'system' && systemDark.value)
}

function applyTheme(): void {
  if (typeof document === 'undefined') return
  const dark = resolvedDark(themeMode.value)
  document.documentElement.classList.toggle('dark', dark)
  document.documentElement.style.colorScheme = dark ? 'dark' : 'light'
}

export function useTheme() {
  consumers += 1
  if (typeof window !== 'undefined' && !mediaQuery && typeof window.matchMedia === 'function') {
    mediaQuery = window.matchMedia('(prefers-color-scheme: dark)')
    systemDark.value = mediaQuery.matches
    mediaListener = (event) => {
      systemDark.value = event.matches
      if (themeMode.value === 'system') applyTheme()
    }
    mediaQuery.addEventListener('change', mediaListener)
  }

  const stop = watch(themeMode, applyTheme, { immediate: true })
  onBeforeUnmount(() => {
    stop()
    consumers = Math.max(0, consumers - 1)
    if (consumers === 0 && mediaQuery && mediaListener) {
      mediaQuery.removeEventListener('change', mediaListener)
      mediaQuery = null
      mediaListener = null
    }
  })

  function setTheme(mode: ThemeMode): void {
    themeMode.value = mode
    applyTheme()
  }

  return {
    themeMode,
    isDark: computed(() => resolvedDark(themeMode.value)),
    setTheme,
  }
}
