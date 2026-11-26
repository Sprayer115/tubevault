export function shouldIgnorePlayerShortcut(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false
  if (target instanceof HTMLElement && (target.isContentEditable || target.getAttribute('contenteditable') === 'true' || target.getAttribute('contenteditable') === '')) return true
  return target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])') !== null
}

export function clampTime(value: number, duration: number): number {
  const safeDuration = Number.isFinite(duration) && duration > 0 ? duration : Number.MAX_SAFE_INTEGER
  return Math.min(safeDuration, Math.max(0, Number.isFinite(value) ? value : 0))
}

export const HUD_IDLE_MS = 2500

export interface HudState {
  fullscreen: boolean
  playing: boolean
  chaptersOpen: boolean
  focusInside: boolean
  idle: boolean
}

/** HUD wird nur im Vollbild während der Wiedergabe nach Inaktivität ausgeblendet. */
export function shouldHideHud(state: HudState): boolean {
  return state.fullscreen && state.playing && !state.chaptersOpen && !state.focusInside && state.idle
}
