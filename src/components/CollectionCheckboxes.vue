<script setup lang="ts">
import type { Collection } from '../types/tubevault'

defineProps<{
  collections: Collection[]
  modelValue: string[]
}>()

const emit = defineEmits<{ 'update:modelValue': [value: string[]] }>()

function toggle(id: string, checked: boolean, selected: string[]): void {
  emit('update:modelValue', checked ? [...new Set([...selected, id])] : selected.filter((item) => item !== id))
}
</script>

<template>
  <fieldset class="min-w-0">
    <legend class="mb-2 text-[12px] font-medium text-zinc-600 dark:text-zinc-400">Sammlungen</legend>
    <p v-if="collections.length === 0" class="text-[13px] text-zinc-500 dark:text-zinc-400">
      Noch keine Sammlungen vorhanden.
    </p>
    <div v-else class="flex flex-wrap gap-x-5 gap-y-2.5">
      <label v-for="collection in collections" :key="collection.id" class="inline-flex min-h-6 items-center gap-2 text-[13px] text-zinc-700 dark:text-zinc-300">
        <input
          type="checkbox"
          class="size-4 rounded border-zinc-300 accent-rose-600"
          :checked="modelValue.includes(collection.id)"
          @change="toggle(collection.id, ($event.target as HTMLInputElement).checked, modelValue)"
        />
        {{ collection.name }}
      </label>
    </div>
  </fieldset>
</template>
