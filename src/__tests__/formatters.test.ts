import { describe, expect, it } from 'vitest'
import { formatBytes, formatDuration, formatEta, formatPercent, formatRelativeDate, formatSpeed } from '../composables/useFormatters'

describe('formatDuration', () => {
  it('formats seconds, minutes and hours', () => {
    expect(formatDuration(0)).toBe('0:00')
    expect(formatDuration(9.9)).toBe('0:09')
    expect(formatDuration(65)).toBe('1:05')
    expect(formatDuration(3599)).toBe('59:59')
    expect(formatDuration(3600)).toBe('1:00:00')
    expect(formatDuration(3725)).toBe('1:02:05')
  })

  it('handles invalid and negative values safely', () => {
    expect(formatDuration(-1)).toBe('0:00')
    expect(formatDuration(Number.NaN)).toBe('0:00')
    expect(formatDuration(Infinity)).toBe('0:00')
  })
})

describe('formatBytes', () => {
  it('uses binary units and German decimal formatting', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(1024)).toBe('1 KB')
    expect(formatBytes(1536)).toBe('1,5 KB')
    expect(formatBytes(1024 ** 2)).toBe('1 MB')
    expect(formatBytes(5.25 * 1024 ** 3)).toBe('5,3 GB')
    expect(formatBytes(1024 ** 4)).toBe('1 TB')
  })
})

describe('formatSpeed', () => {
  it('formats throughput or an em dash when unavailable', () => {
    expect(formatSpeed(1024 ** 2)).toBe('1 MB/s')
    expect(formatSpeed(2.5 * 1024 ** 2)).toBe('2,5 MB/s')
    expect(formatSpeed(null)).toBe('—')
    expect(formatSpeed(0)).toBe('—')
  })
})

describe('formatEta', () => {
  it('formats seconds, minutes and hours', () => {
    expect(formatEta(12)).toBe('Noch 12 s')
    expect(formatEta(60)).toBe('Noch 1 Min.')
    expect(formatEta(125)).toBe('Noch 3 Min.')
    expect(formatEta(3600)).toBe('Noch 1 Std.')
    expect(formatEta(5400)).toBe('Noch 1 Std. 30 Min.')
    expect(formatEta(null)).toBe('ETA —')
  })
})

describe('date and percent helpers', () => {
  it('formats relative dates deterministically', () => {
    const now = new Date('2026-11-26T12:00:00Z')
    expect(formatRelativeDate('2026-11-26T11:59:30Z', now)).toBe('Gerade eben')
    expect(formatRelativeDate('2026-11-25T12:00:00Z', now)).toBe('Gestern')
    expect(formatRelativeDate(null, now)).toBe('Noch nicht gesehen')
  })

  it('clamps percent to the valid range', () => {
    expect(formatPercent(12.345)).toBe('12,3 %')
    expect(formatPercent(150)).toBe('100 %')
  })
})
