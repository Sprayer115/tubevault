// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import PlayerView from '../components/PlayerView.vue'
import { api } from '../api/client'
import { shouldIgnorePlayerShortcut } from '../utils/player'
import { makeVideo } from './fixtures'

vi.mock('../api/client', () => ({
  api: {
    updateWatchProgress: vi.fn(),
    setVideoWatched: vi.fn(),
    revealInFinder: vi.fn(),
    openInExternalPlayer: vi.fn(),
    optimizeVideoToMp4: vi.fn(),
  },
}))

const video = makeVideo({
  watchPositionSec: 60,
  chapters: [
    { title: 'Ankunft', startSec: 0, endSec: 60 },
    { title: 'Aufstieg', startSec: 60, endSec: 360 },
    { title: 'Gipfelblick', startSec: 360, endSec: 600 },
  ],
})

async function mountPlayer() {
  vi.mocked(api.updateWatchProgress).mockImplementation(async (id, position) => makeVideo({ ...video, id, watchPositionSec: position }))
  const wrapper = mount(PlayerView, { props: { video }, attachTo: document.body })
  await flushPromises()
  const media = wrapper.get<HTMLVideoElement>('[data-testid="player-media"]').element
  Object.defineProperty(media, 'duration', { configurable: true, value: 600 })
  Object.defineProperty(media, 'paused', { configurable: true, value: true })
  media.play = vi.fn().mockResolvedValue(undefined)
  media.pause = vi.fn()
  return { wrapper, media }
}

describe('PlayerView', () => {
  beforeEach(() => {
    document.body.innerHTML = ''
    vi.clearAllMocks()
  })

  it('renders chapter markers, chapter navigation and saved watch progress', async () => {
    const { wrapper, media } = await mountPlayer()
    expect(wrapper.findAll('[data-testid="chapter-marker"]')).toHaveLength(3)
    expect(wrapper.get('[data-testid="stored-watch-progress"]').text()).toBe('10')

    await wrapper.get('[data-testid="player-media"]').trigger('loadedmetadata')
    expect(media.currentTime).toBe(60)
    expect(media.play).toHaveBeenCalled()

    await wrapper.get('button[aria-label="Kapitel anzeigen"]').trigger('click')
    expect(wrapper.text()).toContain('Gipfelblick')
    const summit = wrapper.findAll('button').find((button) => button.text().includes('Gipfelblick'))!
    await summit.trigger('click')
    expect(media.currentTime).toBe(360)
    wrapper.unmount()
  })

  it('handles shortcuts but guards form controls and native range input', async () => {
    const { wrapper, media } = await mountPlayer()
    await wrapper.get('[data-testid="player-media"]').trigger('loadedmetadata')
    media.currentTime = 100

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'j', bubbles: true }))
    await flushPromises()
    expect(media.currentTime).toBe(90)

    const input = document.createElement('input')
    document.body.append(input)
    input.focus()
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'j', bubbles: true }))
    await flushPromises()
    expect(media.currentTime).toBe(90)

    expect(shouldIgnorePlayerShortcut(input)).toBe(true)
    const select = document.createElement('select')
    expect(shouldIgnorePlayerShortcut(select)).toBe(true)
    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    expect(shouldIgnorePlayerShortcut(editable)).toBe(true)

    const scrubber = wrapper.get<HTMLInputElement>('[data-testid="player-scrubber"]').element
    scrubber.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }))
    expect(media.currentTime).toBe(90)
    wrapper.unmount()
  })

  it('keeps media mounted when minimized and restores the player', async () => {
    const { wrapper } = await mountPlayer()
    await wrapper.setProps({ mini: true })
    expect(wrapper.find('[data-testid="player-media"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="mini-player"]').exists()).toBe(true)
    await wrapper.findAll('button[aria-label="Player vergrößern"]')[0]!.trigger('click')
    expect(wrapper.emitted('restore')).toHaveLength(1)
    wrapper.unmount()
  })
})
