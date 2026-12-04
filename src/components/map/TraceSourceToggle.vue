<template>
  <v-btn-toggle
    :model-value="variant"
    mandatory
    divided
    density="compact"
    variant="outlined"
    class="trace-source-toggle mr-2"
    @update:model-value="onSelect"
  >
    <v-btn
      value="main"
      size="small"
      prepend-icon="mdi-map-marker-path"
      title="Analyse de la trace principale"
    >
      Principale
    </v-btn>
    <v-btn
      value="alternative"
      size="small"
      prepend-icon="mdi-source-branch"
      title="Analyse de la trace alternative"
    >
      Alternative
    </v-btn>
  </v-btn-toggle>
</template>

<script setup lang="ts">
/**
 * Sélecteur de **source d'analyse** : trace principale ou trace alternative.
 *
 * Il n'apparaît que lorsqu'une alternative est publiée. Le choix est porté par
 * la query `?variant=alternative` de la vue hôte : le composant ne décide pas
 * du rechargement, il notifie seulement la nouvelle source.
 */
import type { TraceVariant } from '../../stores/traces'

const props = defineProps<{
  /** Source analysée. */
  variant: TraceVariant
}>()

const emit = defineEmits<{
  'update:variant': [variant: TraceVariant]
}>()

function onSelect(value: unknown): void {
  const next: TraceVariant = value === 'alternative' ? 'alternative' : 'main'
  if (next === props.variant) return
  emit('update:variant', next)
}
</script>

<style scoped>
.trace-source-toggle {
  /* Le sélecteur reste compact dans la barre d'outils. */
  flex: 0 0 auto;
}
</style>
