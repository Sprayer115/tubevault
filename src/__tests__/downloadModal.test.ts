// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import DownloadModal from '../components/DownloadModal.vue'
import { api } from '../api/client'
import type { ProbeResult, StartDownloadRequest } from '../types/tubevault'
import { makeVideo } from './fixtures'

vi.mock('../api/client', () => ({
  api: {
    probeUrl: vi.fn(),
    startDownload: vi.fn(),
  },
}))

function probeResult(): ProbeResult {
  return {
    url: 'https://www.youtube.com/watch?v=abc123',
    youtubeId: 'abc123',
    title: 'Ruhige Alpen in 4K',
    channel: 'Bergblick',
    durationSec: 754,
    thumbnailUrl: null,
    chapters: [],
    presets: [
      { preset: 'best4k', label: 'Beste (bis 4K)', formatSelector: 'best', qualityLabel: '4K', mediaType: 'video', estimatedBytes: 800_000_000, needsTranscode: true, available: true },
      { preset: 'p1080', label: '1080p', formatSelector: '1080', qualityLabel: '1080p', mediaType: 'video', estimatedBytes: 200_000_000, needsTranscode: false, available: true },
      { preset: 'p720', label: '720p', formatSelector: '720', qualityLabel: '720p', mediaType: 'video', estimatedBytes: 100_000_000, needsTranscode: false, available: true },
      { preset: 'p480', label: '480p', formatSelector: '480', qualityLabel: '480p', mediaType: 'video', estimatedBytes: 50_000_000, needsTranscode: false, available: true },
      { preset: 'audioOnly', label: 'Nur Audio (M4A)', formatSelector: 'audio', qualityLabel: 'M4A', mediaType: 'audio', estimatedBytes: 12_000_000, needsTranscode: false, available: true },
    ],
    formats: [{
      formatId: '137+140', ext: 'mp4', resolution: '1920x1080', width: 1920, height: 1080, fps: 30,
      vcodec: 'avc1.640028', acodec: 'mp4a.40.2', filesizeBytes: 200_000_000, tbrKbps: 2500,
      hasVideo: true, hasAudio: true, formatNote: '1080p',
    }],
    existingVideos: [makeVideo({ id: 'existing' })],
  }
}

async function mountAndProbe() {
  const wrapper = mount(DownloadModal, {
    props: { initialUrl: 'https://www.youtube.com/watch?v=abc123' },
    attachTo: document.body,
  })
  await wrapper.get('[data-testid="probe-url"]').trigger('click')
  await flushPromises()
  return wrapper
}

describe('DownloadModal', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    vi.mocked(api.probeUrl).mockReset().mockResolvedValue(probeResult())
    vi.mocked(api.startDownload).mockReset().mockResolvedValue({ id: 'job-1' } as never)
  })

  it('loads video information and shows a duplicate badge and all presets', async () => {
    const wrapper = await mountAndProbe()
    expect(api.probeUrl).toHaveBeenCalledWith('https://www.youtube.com/watch?v=abc123')
    expect(wrapper.text()).toContain('Ruhige Alpen in 4K')
    expect(wrapper.get('[data-testid="duplicate-badge"]').text()).toContain('Bereits in Mediathek (1 Version)')
    expect(wrapper.findAll('[data-testid="quality-preset"]')).toHaveLength(5)
    expect(wrapper.text()).toContain('Hardware-Transcoding')
    wrapper.unmount()
  })

  it('selects a preset and submits the exact start-download request', async () => {
    const wrapper = await mountAndProbe()
    const audio = wrapper.findAll('[data-testid="quality-preset"]').at(4)!
    await audio.get('input[type="radio"]').setValue(true)
    await wrapper.get('[data-testid="start-download"]').trigger('click')
    await flushPromises()

    expect(api.startDownload).toHaveBeenCalledTimes(1)
    const request = vi.mocked(api.startDownload).mock.calls[0]![0] as StartDownloadRequest
    expect(request).toMatchObject({
      url: 'https://www.youtube.com/watch?v=abc123',
      youtubeId: 'abc123',
      formatSelector: 'audio',
      qualityLabel: 'M4A',
      mediaType: 'audio',
      keepOriginalCodec: false,
    })
    expect(wrapper.emitted('started')).toHaveLength(1)
    expect(wrapper.emitted('close')).toHaveLength(1)
    wrapper.unmount()
  })

  it('allows choosing an exact expert format', async () => {
    const wrapper = await mountAndProbe()
    await wrapper.find('button[aria-expanded="false"]').trigger('click')
    await wrapper.get('input[aria-label="Format 137+140 wählen"]').setValue(true)
    await wrapper.get('[data-testid="start-download"]').trigger('click')
    await flushPromises()
    expect(vi.mocked(api.startDownload).mock.calls[0]![0].formatSelector).toBe('137+140')
    wrapper.unmount()
  })

  it('offers deferred queueing when probing fails offline', async () => {
    vi.mocked(api.probeUrl).mockRejectedValue(new Error('Network unreachable'))
    const wrapper = mount(DownloadModal, {
      props: { initialUrl: 'https://www.youtube.com/watch?v=abc123' },
      attachTo: document.body,
    })
    await wrapper.get('[data-testid="probe-url"]').trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('Video-Infos konnten nicht geladen werden')
    await wrapper.get('[data-testid="defer-download"]').trigger('click')
    await flushPromises()

    expect(api.startDownload).toHaveBeenCalledTimes(1)
    const request = vi.mocked(api.startDownload).mock.calls[0]![0] as StartDownloadRequest
    expect(request).toMatchObject({
      url: 'https://www.youtube.com/watch?v=abc123',
      youtubeId: null,
      title: null,
      allowDeferredProbe: true,
      mediaType: 'video',
    })
    expect(wrapper.emitted('started')).toHaveLength(1)
    expect(wrapper.emitted('close')).toHaveLength(1)
    wrapper.unmount()
  })
})
