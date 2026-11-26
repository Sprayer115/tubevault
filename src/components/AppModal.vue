<script setup lang="ts">
import { onBeforeUnmount, onMounted, useId, useTemplateRef } from 'vue'
import { X } from 'lucide-vue-next'

const props = withDefaults(defineProps<{
  title: string
  width?: string
  busy?: boolean
}>(), {
  width: '620px',
  busy: false,
})

const emit = defineEmits<{ close: [] }>()
const dialog = useTemplateRef<HTMLDialogElement>('dialog')
const titleId = `dialog-title-${useId()}`
let isUnmounting = false

function requestClose(): void {
  if (!props.busy) emit('close')
}

function onCancel(event: Event): void {
  event.preventDefault()
  requestClose()
}

function onNativeClose(): void {
  if (!isUnmounting && !props.busy) emit('close')
}

onMounted(() => {
  const element = dialog.value
  if (!element) return
  if (typeof element.showModal === 'function') {
    if (!element.open) element.showModal()
  } else {
    element.setAttribute('open', '')
  }
})

onBeforeUnmount(() => {
  isUnmounting = true
  // Cleanup also covers native <dialog> close events before Vue unmounts.
  const element = dialog.value
  if (element?.open && typeof element.close === 'function') element.close()
})
</script>

<template>
  <dialog
    ref="dialog"
    class="app-dialog"
    :style="{ '--dialog-width': width }"
    :aria-labelledby="titleId"
    @cancel="onCancel"
    @close="onNativeClose"
  >
    <header class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-5 py-4 dark:border-zinc-800">
      <h1 :id="titleId" class="text-[17px] font-semibold tracking-[-0.01em] text-zinc-950 dark:text-zinc-50">
        {{ title }}
      </h1>
      <button type="button" class="icon-button" aria-label="Dialog schließen" :disabled="busy" @click="requestClose">
        <X :size="18" aria-hidden="true" />
      </button>
    </header>
    <div class="scrollbar-subtle min-h-0 flex-1 overflow-y-auto px-5 py-5">
      <slot />
    </div>
    <footer v-if="$slots.footer" class="flex shrink-0 items-center justify-end gap-2 border-t border-zinc-200 bg-zinc-50 px-5 py-3.5 dark:border-zinc-800 dark:bg-zinc-900/70">
      <slot name="footer" />
    </footer>
  </dialog>
</template>
