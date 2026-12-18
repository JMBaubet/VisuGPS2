<script setup lang="ts">
// Liste de noms : saisie d'un prénom puis ajout sous forme de puce.
import { computed, ref } from 'vue'
import type { SettingDefinition } from '../../stores/settings'

const props = defineProps<{
  def: SettingDefinition
  modelValue: string[]
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string[]): void
}>()

const newName = ref('')

const sorted = computed(() =>
  (Array.isArray(props.modelValue) ? [...props.modelValue] : []).sort(
    (first, second) => first.localeCompare(second, 'fr'),
  ),
)

function commit(names: string[]): void {
  emit(
    'update:modelValue',
    [...new Set(names.map(name => name.trim()).filter(Boolean))].sort(
      (first, second) => first.localeCompare(second, 'fr'),
    ),
  )
}

function add(): void {
  const name = newName.value.trim()
  if (!name) return
  commit([...sorted.value, name])
  newName.value = ''
}

function remove(name: string): void {
  commit(sorted.value.filter(candidate => candidate !== name))
}
</script>

<template>
  <div class="string-list-input">
    <div v-if="sorted.length" class="string-list-input__chips">
      <v-chip
        v-for="name in sorted"
        :key="name"
        closable
        @click:close="remove(name)"
      >
        {{ name }}
      </v-chip>
    </div>
    <p v-else class="text-body-2 text-medium-emphasis mb-3">
      Aucun nom pour le moment.
    </p>

    <div class="d-flex ga-2 mt-3">
      <v-text-field
        v-model="newName"
        label="Ajouter un nom"
        density="compact"
        variant="outlined"
        hide-details
        @keyup.enter="add"
      />
      <v-btn
        variant="tonal"
        prepend-icon="mdi-plus"
        :disabled="!newName.trim()"
        @click="add"
      >
        Ajouter
      </v-btn>
    </div>
    <p class="text-caption text-medium-emphasis mt-2">
      Les noms sont présentés triés par ordre alphabétique.
    </p>
  </div>
</template>

<style scoped>
.string-list-input__chips {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
