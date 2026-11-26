// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import PlayerView from '../components/PlayerView.vue'
import { api } from '../api/client'
import { HUD_IDLE_MS, shouldHideHud, shouldIgnorePlayerShortcut } from '../utils/player'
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

  describe('Vollbild-HUD', () => {
    function setFullscreen(el: Element | null) {
      Object.defineProperty(document, 'fullscreenElement', { configurable: true, value: el })
      document.dispatchEvent(new Event('fullscreenchange'))
    }
    const hidden = (w: Awaited<ReturnType<typeof mountPlayer>>['wrapper']) => w.get('[data-testid="player-stage"]').attributes('data-hud-hidden') === 'true'

    beforeEach(() => vi.useFakeTimers())
    afterEach(() => {
      vi.useRealTimers()
      setFullscreen(null)
    })

    it('blendet das HUD im Vollbild nach 2,5 s aus und bei Mausbewegung wieder ein', async () => {
      const { wrapper } = await mountPlayer()
      await wrapper.get('[data-testid="player-media"]').trigger('play')
      setFullscreen(wrapper.get('[data-testid="player-stage"]').element)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)
      vi.advanceTimersByTime(HUD_IDLE_MS - 100)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)
      vi.advanceTimersByTime(200)
      await flushPromises()
      expect(hidden(wrapper)).toBe(true)
      expect(wrapper.get('[data-testid="player-controls"]').classes()).toContain('pointer-events-none')
      expect(wrapper.get('[data-testid="player-stage"]').classes()).toContain('cursor-none')

      await wrapper.get('[data-testid="player-stage"]').trigger('mousemove')
      expect(hidden(wrapper)).toBe(false)
      vi.advanceTimersByTime(HUD_IDLE_MS + 10)
      await flushPromises()
      expect(hidden(wrapper)).toBe(true)
      wrapper.unmount()
    })

    it('blendet außerhalb des Vollbilds, bei Pause und offenem Kapitel-Drawer nie aus', async () => {
      const { wrapper } = await mountPlayer()
      await wrapper.get('[data-testid="player-media"]').trigger('play')
      await flushPromises()
      vi.advanceTimersByTime(10000)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)

      setFullscreen(wrapper.get('[data-testid="player-stage"]').element)
      await wrapper.get('[data-testid="player-media"]').trigger('pause')
      vi.advanceTimersByTime(10000)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)

      await wrapper.get('[data-testid="player-media"]').trigger('play')
      await wrapper.get('button[aria-label="Kapitel anzeigen"]').trigger('click')
      vi.advanceTimersByTime(10000)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)
      wrapper.unmount()
    })

    it('zeigt das HUD bei Tastendruck und Fokus in der Leiste wieder', async () => {
      const { wrapper } = await mountPlayer()
      await wrapper.get('[data-testid="player-media"]').trigger('play')
      setFullscreen(wrapper.get('[data-testid="player-stage"]').element)
      await flushPromises()
      vi.advanceTimersByTime(HUD_IDLE_MS + 10)
      await flushPromises()
      expect(hidden(wrapper)).toBe(true)
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Shift', bubbles: true }))
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)
      vi.advanceTimersByTime(HUD_IDLE_MS + 10)
      await flushPromises()
      expect(hidden(wrapper)).toBe(true)
      await wrapper.get('[data-testid="player-controls"] button').trigger('focusin')
      expect(hidden(wrapper)).toBe(false)
      vi.advanceTimersByTime(10000)
      await flushPromises()
      expect(hidden(wrapper)).toBe(false)
      wrapper.unmount()
    })

    it('räumt den Timer beim Unmount auf', async () => {
      const { wrapper } = await mountPlayer()
      const baseline = vi.getTimerCount()
      await wrapper.get('[data-testid="player-media"]').trigger('play')
      setFullscreen(wrapper.get('[data-testid="player-stage"]').element)
      await flushPromises()
      expect(vi.getTimerCount()).toBe(baseline + 1)
      wrapper.unmount()
      expect(vi.getTimerCount()).toBe(baseline)
    })

    it('shouldHideHud verlangt alle Bedingungen', () => {
      const base = { fullscreen: true, playing: true, chaptersOpen: false, focusInside: false, idle: true }
      expect(shouldHideHud(base)).toBe(true)
      for (const key of ['fullscreen', 'playing', 'idle'] as const) expect(shouldHideHud({ ...base, [key]: false })).toBe(false)
      for (const key of ['chaptersOpen', 'focusInside'] as const) expect(shouldHideHud({ ...base, [key]: true })).toBe(false)
    })
  })
})
