// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import LibraryView from '../components/LibraryView.vue'
import { api } from '../api/client'
import { makeVideo } from './fixtures'

vi.mock('../api/client', () => ({
  api: {
    listVideos: vi.fn().mockResolvedValue([]),
    listCollections: vi.fn().mockResolvedValue([]),
    getDiskUsage: vi.fn().mockResolvedValue(null),
    setVideoWatched: vi.fn(),
    deleteVideo: vi.fn().mockResolvedValue(undefined),
    getVideo: vi.fn(),
  },
  isTauriRuntime: vi.fn(() => false),
  onDownloadProgress: vi.fn().mockResolvedValue(() => {}),
  onDownloadStatus: vi.fn().mockResolvedValue(() => {}),
  onOnlineUrlChanged: vi.fn().mockResolvedValue(() => {}),
  onLibraryChanged: vi.fn().mockResolvedValue(() => {}),
}))

const videos = [
  makeVideo({ id: 'video-1', title: 'Alpen bei Sonnenaufgang', channel: 'Bergblick', durationSec: 300 }),
  makeVideo({ id: 'audio-1', title: 'Waldklänge zum Einschlafen', channel: 'Naturton', mediaType: 'audio', qualityLabel: 'M4A' }),
]

describe('LibraryView', () => {
  beforeEach(async () => {
    const { useTubeVault } = await import('../composables/useTubeVault')
    const vault = useTubeVault()
    vault.search.value = ''
    vault.filter.value = 'all'
    vault.sort.value = 'newest'
    vault.activeView.value = 'library'
    document.body.innerHTML = ''
    vi.clearAllMocks()
    vi.mocked(api.listVideos).mockResolvedValue([])
    vi.mocked(api.listCollections).mockResolvedValue([])
  })

  it('renders videos and supports local search and filter interactions', async () => {
    const wrapper = mount(LibraryView, { props: { videos } })
    expect(wrapper.text()).toContain('Alpen bei Sonnenaufgang')
    expect(wrapper.text()).toContain('Waldklänge zum Einschlafen')
    expect(wrapper.findAll('[data-testid="play-video"]')).toHaveLength(2)

    await wrapper.get('#library-search').setValue('Naturton')
    await flushPromises()
    expect(wrapper.findAll('[data-testid="play-video"]')).toHaveLength(1)
    expect(wrapper.text()).toContain('Waldklänge zum Einschlafen')
    expect(wrapper.text()).not.toContain('Alpen bei Sonnenaufgang')

    await wrapper.get('#library-search').setValue('')
    await wrapper.findAll('button[aria-pressed]').find((button) => button.text() === 'Nur Audio')!.trigger('click')
    await flushPromises()
    expect(wrapper.findAll('[data-testid="play-video"]')).toHaveLength(1)
    expect(wrapper.find('#library-sort').exists()).toBe(true)
    wrapper.unmount()
  })

  it('emits play from a card', async () => {
    const wrapper = mount(LibraryView, { props: { videos } })
    await wrapper.get('[data-testid="play-video"]').trigger('click')
    expect(wrapper.emitted('play')?.[0]?.[0]).toMatchObject({ id: 'video-1' })
    wrapper.unmount()
  })

  it('shows a managed-file delete confirmation and emits delete after confirmation', async () => {
    const wrapper = mount(LibraryView, { props: { videos }, attachTo: document.body })
    await wrapper.get('button[aria-label^="Aktionen für"]').trigger('click')
    await wrapper.get('[data-testid="delete-video"]').trigger('click')
    await flushPromises()
    expect(document.body.textContent).toContain('macOS-Papierkorb')

    const deleteButton = Array.from(document.querySelectorAll<HTMLButtonElement>('button')).find((button) => button.textContent?.includes('Endgültig löschen'))!
    deleteButton.click()
    await flushPromises()
    expect(api.deleteVideo).toHaveBeenCalledWith('video-1')
    expect(wrapper.emitted('delete')?.[0]?.[0]).toMatchObject({ id: 'video-1' })
    wrapper.unmount()
  })
})
