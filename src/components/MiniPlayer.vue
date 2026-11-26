<script setup lang="ts">
import { computed } from 'vue'
import { AudioLines, ChevronUp, Pause, Play, X } from 'lucide-vue-next'
import type { Video } from '../types/tubevault'
import { formatDuration } from '../composables/useFormatters'

const props = defineProps<{
  video: Video
  currentTime: number
  duration: number
  isPlaying: boolean
}>()

const emit = defineEmits<{
  toggle: []
  expand: []
  close: []
  seek: [seconds: number]
}>()

const progress = computed(() => props.duration > 0 ? Math.min(100, (props.currentTime / props.duration) * 100) : 0)
</script>

<template>
  <aside class="fixed inset-x-0 bottom-0 z-40 border-t border-zinc-700 bg-zinc-950 text-zinc-100 shadow-[0_-8px_30px_rgb(0_0_0/0.25)]" aria-label="Mini-Player" data-testid="mini-player">
    <div class="flex h-[68px] items-center gap-3 px-3 sm:px-4">
      <button type="button" class="relative hidden aspect-video h-11 shrink-0 overflow-hidden rounded-md bg-zinc-800 sm:block" aria-label="Player vergrößern" @click="emit('expand')">
        <img v-if="video.thumbnailUrl" :src="video.thumbnailUrl" alt="" class="size-full object-cover" />
        <span v-else class="flex size-full items-center justify-center text-zinc-500"><AudioLines :size="18" /></span>
      </button>
      <button type="button" class="icon-button size-9 bg-zinc-800 text-zinc-100 hover:bg-zinc-700 hover:text-white dark:bg-zinc-800 dark:text-zinc-100" :aria-label="isPlaying ? 'Pause' : 'Abspielen'" @click="emit('toggle')">
        <Pause v-if="isPlaying" :size="17" fill="currentColor" aria-hidden="true" />
        <Play v-else :size="17" fill="currentColor" aria-hidden="true" />
      </button>
      <button type="button" class="min-w-0 flex-1 text-left sm:max-w-xs" @click="emit('expand')">
        <p class="truncate text-[12px] font-medium text-zinc-100">{{ video.title }}</p>
        <p class="mt-0.5 truncate text-[10px] text-zinc-400">{{ video.channel }}</p>
      </button>
      <div class="hidden min-w-0 flex-1 items-center gap-2 md:flex">
        <span class="text-[10px] tabular-nums text-zinc-400">{{ formatDuration(currentTime) }}</span>
        <label class="min-w-0 flex-1">
          <span class="sr-only">Wiedergabeposition</span>
          <input type="range" class="player-range" min="0" :max="Math.max(duration, 1)" step="0.1" :value="currentTime" :style="{ '--range-progress': `${progress}%` }" :aria-valuetext="`${formatDuration(currentTime)} von ${formatDuration(duration)}`" @input="emit('seek', Number(($event.target as HTMLInputElement).value))" />
        </label>
        <span class="text-[10px] tabular-nums text-zinc-400">{{ formatDuration(duration) }}</span>
      </div>
      <div class="ml-auto flex items-center gap-1">
        <button type="button" class="icon-button text-zinc-400 hover:bg-zinc-800 hover:text-white dark:text-zinc-400" aria-label="Player vergrößern" title="Player vergrößern" @click="emit('expand')"><ChevronUp :size="18" /></button>
        <button type="button" class="icon-button text-zinc-400 hover:bg-zinc-800 hover:text-white dark:text-zinc-400" aria-label="Wiedergabe schließen" title="Wiedergabe schließen" @click="emit('close')"><X :size="17" /></button>
      </div>
    </div>
    <div class="absolute inset-x-0 top-0 h-0.5 bg-zinc-700 md:hidden" role="progressbar" aria-label="Wiedergabefortschritt" :aria-valuenow="Math.round(progress)" aria-valuemin="0" aria-valuemax="100">
      <div class="h-full bg-rose-500" :style="{ width: `${progress}%` }" />
    </div>
  </aside>
</template>
