// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import DownloadsView from '../components/DownloadsView.vue'
import { api } from '../api/client'
import { useTubeVault } from '../composables/useTubeVault'
import { makeDownloadJob, makeNetworkStatus } from './fixtures'

vi.mock('../api/client', () => ({
  api: {
    pauseDownload: vi.fn(),
    resumeDownload: vi.fn(),
    retryDownload: vi.fn(),
    cancelDownload: vi.fn(),
    clearFinishedDownloads: vi.fn(),
    overrideDownloadNetwork: vi.fn(),
    resumeAllDownloads: vi.fn(),
  },
  isTauriRuntime: () => false,
  onDownloadProgress: vi.fn(async () => () => {}),
  onDownloadStatus: vi.fn(async () => () => {}),
  onLibraryChanged: vi.fn(async () => () => {}),
  onNetworkStatusChanged: vi.fn(async () => () => {}),
  onOnlineUrlChanged: vi.fn(async () => () => {}),
}))

describe('DownloadsView network states', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    vi.clearAllMocks()
    const vault = useTubeVault()
    vault.downloads.value = []
    vault.networkStatus.value = null
  })

  it('shows network banner and override button for network-blocked jobs', async () => {
    const vault = useTubeVault()
    const job = makeDownloadJob({ id: 'blocked-1', status: 'paused', pauseReason: 'networkBlocked' })
    vault.downloads.value = [job]
    vault.networkStatus.value = makeNetworkStatus({ downloadsAllowed: false, ssid: 'HotelWiFi', blockReason: 'Netzwerk ist blockiert.' })

    const wrapper = mount(DownloadsView, { attachTo: document.body })
    await flushPromises()

    expect(wrapper.get('[data-testid="network-banner"]').text()).toContain('Wartet auf erlaubtes Netzwerk (HotelWiFi)')
    expect(wrapper.get('[data-testid="pause-reason"]').text()).toContain('Wartet auf erlaubtes Netzwerk')

    vi.mocked(api.overrideDownloadNetwork).mockResolvedValue({ ...job, manualOverride: true, status: 'downloading' })
    await wrapper.get('[data-testid="override-network"]').trigger('click')
    await flushPromises()
    expect(api.overrideDownloadNetwork).toHaveBeenCalledWith('blocked-1')
    wrapper.unmount()
  })

  it('shows offline banner and next retry hint', async () => {
    const vault = useTubeVault()
    const job = makeDownloadJob({
      id: 'backoff-1',
      status: 'paused',
      pauseReason: 'errorBackoff',
      nextRetryAt: '2026-11-26T14:30:00Z',
    })
    vault.downloads.value = [job, makeDownloadJob({ id: 'off-1', pauseReason: 'offline' })]
    vault.networkStatus.value = makeNetworkStatus({ isOnline: false, ssid: null })

    const wrapper = mount(DownloadsView, { attachTo: document.body })
    await flushPromises()

    expect(wrapper.get('[data-testid="network-banner"]').text()).toContain('Offline')
    expect(wrapper.text()).toContain('Nächster Versuch um')
    wrapper.unmount()
  })

  it('resumes all downloads via header button', async () => {
    const vault = useTubeVault()
    vault.downloads.value = [makeDownloadJob({ id: 'paused-1', status: 'paused', pauseReason: 'manual' })]
    vi.mocked(api.resumeAllDownloads).mockResolvedValue(1)

    const wrapper = mount(DownloadsView, { attachTo: document.body })
    await flushPromises()
    await wrapper.get('[data-testid="resume-all-downloads"]').trigger('click')
    await flushPromises()
    expect(api.resumeAllDownloads).toHaveBeenCalledTimes(1)
    wrapper.unmount()
  })
})
