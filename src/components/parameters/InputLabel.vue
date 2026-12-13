<script setup lang="ts">
// Sélecteur d'étiquette SVG du catalogue fusionné (type `label`).
//
// Valeur stockée : `dossier|base` (base sans suffixe d'orientation), ou "" pour
// « Aucune ». Le set Distance (`...Distance.etiquette`) ne propose que les
// bases `km-*` ; les autres sets les excluent. Le catalogue est chargé via le
// store des étiquettes (bundle + dossier utilisateur).
import { computed, onMounted } from 'vue'
import type { SettingDefinition } from '../../stores/settings'
import { useLabelsStore } from '../../stores/labels'

const props = defineProps<{
  def: SettingDefinition
  modelValue: string
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
}>()

const labelsStore = useLabelsStore()

/** Le set Distance n'accepte que les modèles `km-*` ; les autres les excluent. */
const includeKm = computed(() => props.def.path.includes('.Distance.'))

interface LabelItem {
  title: string
  value: string
  svg: string | null
}

const items = computed<LabelItem[]>(() => {
  const entries = (labelsStore.catalog?.labels ?? []).filter(entry =>
    includeKm.value ? entry.base.startsWith('km-') : !entry.base.startsWith('km'),
  )
  const mapped = entries.map(entry => ({
    title: entry.folder ? `${entry.base}  (${entry.folder})` : entry.base,
    value: `${entry.folder}|${entry.base}`,
    svg: entry.svg,
  }))
  return [{ title: 'Aucune', value: '', svg: null }, ...mapped]
})

const current = computed(() => props.modelValue ?? '')
const selected = computed(
  () => items.value.find(item => item.value === current.value) ?? null,
)
const defaultHint = computed(() =>
  props.def.default ? `Défaut : ${String(props.def.default)}` : 'Aucune étiquette choisie',
)

onMounted(() => {
  void labelsStore.loadCatalog()
})
</script>

<template>
  <div class="input-label">
    <v-select
      :model-value="current"
      :items="items"
      item-title="title"
      item-value="value"
      variant="outlined"
      density="comfortable"
      :hint="defaultHint"
      persistent-hint
      hide-details="auto"
      @update:model-value="emit('update:modelValue', $event)"
    />

    <div v-if="selected?.svg" class="label-preview" v-html="selected.svg" />
  </div>
</template>

<style scoped>
.label-preview {
  margin-top: 10px;
  padding: 8px;
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.06);
  display: flex;
  justify-content: center;
  overflow: hidden;
}

.label-preview :deep(svg) {
  max-width: 100%;
  max-height: 90px;
  display: block;
}
</style>
