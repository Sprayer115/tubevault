const numberFormat = new Intl.NumberFormat('de-DE', { maximumFractionDigits: 1 })
const dateFormat = new Intl.DateTimeFormat('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' })

function finiteNonNegative(value: number): number {
  return Number.isFinite(value) ? Math.max(0, value) : 0
}

export function formatDuration(seconds: number): string {
  const total = Math.floor(finiteNonNegative(seconds))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const remainder = total % 60

  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${String(remainder).padStart(2, '0')}`
    : `${minutes}:${String(remainder).padStart(2, '0')}`
}

export function formatBytes(bytes: number): string {
  const value = finiteNonNegative(bytes)
  if (value < 1024) return `${Math.round(value)} B`

  const units = ['KB', 'MB', 'GB', 'TB'] as const
  let scaled = value / 1024
  let unitIndex = 0
  while (scaled >= 1024 && unitIndex < units.length - 1) {
    scaled /= 1024
    unitIndex += 1
  }
  return `${numberFormat.format(scaled)} ${units[unitIndex]}`
}

export function formatSpeed(bytesPerSec: number | null | undefined): string {
  return bytesPerSec == null || bytesPerSec <= 0 ? '—' : `${formatBytes(bytesPerSec)}/s`
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) return 'ETA —'
  const total = Math.ceil(seconds)
  if (total < 60) return `Noch ${total} s`
  const minutes = Math.ceil(total / 60)
  if (minutes < 60) return `Noch ${minutes} Min.`
  const hours = Math.floor(minutes / 60)
  const remainingMinutes = minutes % 60
  return remainingMinutes > 0 ? `Noch ${hours} Std. ${remainingMinutes} Min.` : `Noch ${hours} Std.`
}

export function formatRelativeDate(iso: string | null | undefined, now = new Date()): string {
  if (!iso) return 'Noch nicht gesehen'
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return 'Unbekanntes Datum'

  const elapsedSeconds = Math.max(0, Math.floor((now.getTime() - date.getTime()) / 1000))
  if (elapsedSeconds < 60) return 'Gerade eben'
  if (elapsedSeconds < 3600) return `Vor ${Math.floor(elapsedSeconds / 60)} Min.`
  if (elapsedSeconds < 86400) return `Vor ${Math.floor(elapsedSeconds / 3600)} Std.`

  const startOfNow = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
  const startOfDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()
  const days = Math.round((startOfNow - startOfDate) / 86400000)
  if (days === 1) return 'Gestern'
  if (days > 1 && days < 7) return `Vor ${days} Tagen`
  return dateFormat.format(date)
}

export function formatPercent(value: number): string {
  return `${numberFormat.format(Math.min(100, finiteNonNegative(value)))} %`
}

export function useFormatters() {
  return { formatDuration, formatBytes, formatSpeed, formatEta, formatRelativeDate, formatPercent }
}
