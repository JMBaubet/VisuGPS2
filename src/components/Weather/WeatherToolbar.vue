<template>
  <v-app-bar density="compact" color="surface" elevation="1">

    <v-app-bar-title>
      <div class="weather-toolbar__title">
        <v-icon icon="mdi-weather-partly-cloudy" size="18" class="mr-2" />
        <span class="text-truncate">{{ traceName || 'Météo' }}</span>
      </div>
    </v-app-bar-title>

    <template #append>
      <v-btn-toggle
        :model-value="source"
        mandatory
        density="compact"
        divided
        variant="outlined"
        class="mr-2"
        :disabled="!ready || fetching"
        title="Trace utilisée pour la préparation"
        @update:model-value="onSourceChange"
      >
        <v-btn value="main" prepend-icon="mdi-map-marker-path">
          Principale
        </v-btn>
        <v-btn
          value="alternative"
          prepend-icon="mdi-source-branch"
          :disabled="!alternativeAvailable"
        >
          Alternative
        </v-btn>
      </v-btn-toggle>

      <v-btn
        class="weather-toolbar__weather mr-2"
        :color="weatherColor"
        :title="weatherTitle"
        :disabled="!ready"
        :loading="fetching"
        variant="text"
        @click="emit('open-day')"
      >
        <v-icon icon="mdi-sun-thermometer-outline" size="20" class="mr-1" />
        <span class="text-none">{{ weatherDate }}</span>
      </v-btn>

      <v-btn
        variant="tonal"
        prepend-icon="mdi-account-group"
        :disabled="!ready"
        :title="groupWidgetTitle"
        :color="groupCount === 0 ? '#FB8C00' : undefined"
        class="weather-toolbar__groups mr-2"
        @click="emit('open-groups')"
      >
        <span class="text-none">{{ groupWidgetLabel }}</span>
      </v-btn>

      <v-btn
        icon="mdi-cog-outline"
        :variant="appStore.isSettingsDrawerOpen ? 'tonal' : 'text'"
        title="Paramètres de la vue"
        @click="emit('open-settings')"
      />
      <v-btn
        icon="mdi-location-exit"
        variant="text"
        title="Retour à l'accueil"
        @click="emit('back')"
      />

    </template>
  </v-app-bar>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useAppStore } from '../../stores/app'
import type { TraceVariant } from '../../stores/traces'

const props = defineProps<{
  traceName: string
  source: TraceVariant
  alternativeAvailable: boolean
  ready: boolean
  groupCount: number
  weatherDate: string
  weatherColor: string
  weatherTitle: string
  fetching: boolean
}>()

const emit = defineEmits<{
  back: []
  'update:source': [source: TraceVariant]
  'open-day': []
  'open-groups': []
  'open-settings': []
}>()

const appStore = useAppStore()

const groupWidgetLabel = computed(() => {
  return `${props.groupCount} groupe${props.groupCount > 1 ? 's' : ''}`
})

const groupWidgetTitle = computed(() =>
  props.groupCount === 0
    ? 'Créer les groupes de préparation'
    : 'Gérer les groupes de préparation',
)

function onSourceChange(value: unknown): void {
  if (value === 'main' || value === 'alternative') {
    emit('update:source', value)
  }
}
</script>

<style scoped>
.weather-toolbar__title {
  display: flex;
  align-items: center;
  min-width: 0;
}

.weather-toolbar__groups {
  max-width: 280px;
}

.weather-toolbar__weather {
  min-width: 0;
}
</style>
