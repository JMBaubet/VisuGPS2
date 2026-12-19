<template>
  <v-card class="weather-charts" elevation="8" rounded="lg">
    <div class="weather-charts__header">
      <v-icon icon="mdi-chart-areaspline" size="20" class="mr-2" />
      <div class="weather-charts__heading">
        <span class="text-subtitle-1 font-weight-bold">Courbes détaillées</span>
        <span class="text-caption text-medium-emphasis">
          Météo du {{ dateLabel }} · {{ activeGroupLabel }}
        </span>
      </div>
      <v-spacer />
      <v-btn
        icon="mdi-cog-outline"
        variant="text"
        density="comfortable"
        title="Paramètres de la vue"
        @click="toggleSettings"
      />
      <v-btn
        icon="mdi-close"
        variant="text"
        density="comfortable"
        title="Fermer les courbes détaillées"
        @click="emit('close')"
      />
    </div>

    <div class="weather-charts__controls">
      <div class="weather-charts__control-group">
        <span class="weather-charts__control-title">Échelle X</span>
        <v-slider
          class="weather-charts__x-scale"
          :model-value="kmPerPixelDraft"
          :min="MIN_KM_PER_PIXEL"
          :max="MAX_KM_PER_PIXEL"
          :step="KM_PER_PIXEL_STEP"
          density="compact"
          hide-details
          @update:model-value="onKmPerPixelInput"
          @end="applyKmPerPixel"
        />
        <span class="text-caption text-medium-emphasis">
          {{ formatKmPerPixel }} km/px
        </span>
      </div>
      <span class="weather-charts__active-group">
        Groupe actif : {{ activeGroupLabel }} · touches 1 à 0
      </span>
    </div>

    <div class="weather-charts__legend">
      <div class="weather-charts__legend-group">
        <span class="weather-charts__control-title">Température</span>
        <span
          v-for="(label, index) in TEMPERATURE_BAND_LABELS"
          :key="label"
          class="weather-charts__legend-item"
        >
          <span
            class="weather-charts__swatch"
            :style="{ backgroundColor: settings.temperatureColors[index] }"
          />
          {{ label }}
        </span>
      </div>
      <div class="weather-charts__legend-group">
        <span class="weather-charts__control-title">Vent (km/h)</span>
        <span
          v-for="(label, index) in WIND_BAND_LABELS"
          :key="label"
          class="weather-charts__legend-item"
        >
          <span
            class="weather-charts__swatch"
            :style="{ backgroundColor: settings.windColors[index] }"
          />
          {{ label }}
        </span>
      </div>
      <div class="weather-charts__legend-group">
        <span class="weather-charts__control-title">Précipitations</span>
        <span class="weather-charts__legend-item">
          <span
            class="weather-charts__swatch"
            :style="{ backgroundColor: settings.precipitationColor }"
          />
          mm/h
        </span>
      </div>
    </div>

    <div class="weather-charts__body">
      <div
        v-if="!activeGroup"
        class="weather-charts__empty text-medium-emphasis"
      >
        Sélectionnez un groupe dans la colonne de gauche ou avec les touches 1 à 0.
      </div>
      <div
        v-else-if="!hasData"
        class="weather-charts__empty text-medium-emphasis"
      >
        Prévisions non récupérées pour cette date et cette source.
      </div>
      <div
        v-else-if="profilesLoading"
        class="weather-charts__empty text-medium-emphasis"
      >
        <v-progress-circular size="20" width="3" color="primary" indeterminate />
        <span class="ml-2">Calcul des profils…</span>
      </div>
      <div
        v-else-if="profileLoading"
        class="weather-charts__empty text-medium-emphasis"
      >
        <v-progress-circular size="20" width="3" color="primary" indeterminate />
        <span class="ml-2">Calcul du profil…</span>
      </div>
      <div
        v-else-if="profileError"
        class="weather-charts__empty text-warning"
      >
        <v-icon icon="mdi-alert-circle-outline" size="20" class="mr-2" />
        {{ profileError }}
      </div>
      <div v-else-if="profile" class="weather-charts__panels">
        <section
          v-for="graph in graphs"
          :key="graph.key"
          class="weather-chart-panel"
        >
          <div class="weather-chart-panel__head">
            <span class="weather-chart-panel__title">{{ graph.title }}</span>
          </div>
          <WeatherCombinedChart
            :profile="profile"
            :series="graph.series"
            :shared-max-distance-m="maxDistanceM"
            :bounds-profiles="boundProfiles"
            :selected-distance-m="selectedDistanceM"
            @select-distance="onSelectDistance"
          />
        </section>
      </div>
      <div v-else class="weather-charts__empty text-medium-emphasis">
        Profil indisponible.
      </div>
    </div>
  </v-card>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useAppStore } from '../../stores/app'
import { useWeatherStore } from '../../stores/weather'
import { useSettingsStore } from '../../stores/settings'
import { useWeatherChartSettings } from '../../composables/useWeatherChartSettings'
import {
  TEMPERATURE_BAND_LABELS,
  WIND_BAND_LABELS,
  type WeatherSeriesKey,
} from '../../utils/weatherChart'
import { formatWeatherDateLong } from '../../utils/weatherDates'
import WeatherCombinedChart from './WeatherCombinedChart.vue'

const emit = defineEmits<{
  close: []
}>()

const appStore = useAppStore()
const weatherStore = useWeatherStore()
const settingsStore = useSettingsStore()
const { settings } = useWeatherChartSettings()

const MIN_KM_PER_PIXEL = 0.025
const MAX_KM_PER_PIXEL = 0.0875
const KM_PER_PIXEL_STEP = 0.00625

const kmPerPixelDraft = ref(settings.value.kmPerPixel)
const selectedDistanceM = ref<number | null>(null)

const activeGroup = computed(() => weatherStore.selectedGroup)
const activeGroupLabel = computed(() =>
  activeGroup.value
    ? `G${activeGroup.value.id} · ${activeGroup.value.captain}`
    : 'aucun groupe',
)
const dateLabel = computed(() => formatWeatherDateLong(weatherStore.selectedDay))
const profile = computed(() => weatherStore.selectedProfile)
const profileLoading = computed(() => weatherStore.selectedProfileLoading)
const profileError = computed(() => weatherStore.selectedProfileError)
const boundProfiles = computed(() => Object.values(weatherStore.profiles))
const profilesLoading = computed(() =>
  weatherStore.orderedGroups.some(group => {
    if (!weatherStore.isUsableGroup(group)) return false
    if (!weatherStore.hasData(weatherStore.selectedDay, group.variant)) {
      return false
    }
    if (weatherStore.profiles[group.id]) return false
    if (weatherStore.profileErrors[group.id]) return false
    return true
  }),
)
const hasData = computed(() =>
  activeGroup.value
    ? weatherStore.hasData(
        weatherStore.selectedDay,
        activeGroup.value.variant,
      )
    : false,
)
const hasPrecipitation = computed(
  () =>
    boundProfiles.value.some(profile =>
      profile.points.some(
        point =>
          point.precipitationMm !== null &&
          point.precipitationMm > 0,
      ),
    ),
)
const maxDistanceM = computed(() =>
  Math.max(
    0,
    ...boundProfiles.value.map(profile => profile.totalDistanceM),
  ),
)
const graphs = computed<
  { key: string; title: string; series: WeatherSeriesKey[] }[]
>(() => {
  if (!profile.value) return []
  const result = [
    {
      key: 'temperature',
      title: 'Température',
      series: ['temperature'] as WeatherSeriesKey[],
    },
    {
      key: 'wind',
      title: 'Vent et rafales',
      series: ['wind', 'gust'] as WeatherSeriesKey[],
    },
  ]
  if (hasPrecipitation.value) {
    result.push({
      key: 'precipitation',
      title: 'Précipitations',
      series: ['precipitation'] as WeatherSeriesKey[],
    })
  }
  return result
})

const formatKmPerPixel = computed(() =>
  String(Number(kmPerPixelDraft.value.toFixed(5))).replace('.', ','),
)

function ensureProfiles(): void {
  weatherStore.ensureAllProfiles()
}

function onSelectDistance(distanceM: number | null): void {
  selectedDistanceM.value = distanceM
}

function toggleSettings(): void {
  appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && !appStore.isSettingsDrawerOpen) {
    emit('close')
  }
}

watch(
  () => [
    weatherStore.selectedGroupId,
    weatherStore.selectedDay,
    weatherStore.activeSource,
  ],
  ensureProfiles,
)

watch(
  () => settings.value.kmPerPixel,
  value => {
    kmPerPixelDraft.value = value
  },
)

function snapKmPerPixel(value: number): number {
  const clamped = Math.min(
    MAX_KM_PER_PIXEL,
    Math.max(MIN_KM_PER_PIXEL, value),
  )
  return Number(
    (
      MIN_KM_PER_PIXEL +
      Math.round((clamped - MIN_KM_PER_PIXEL) / KM_PER_PIXEL_STEP) *
        KM_PER_PIXEL_STEP
    ).toFixed(5),
  )
}

function onKmPerPixelInput(value: number | number[]): void {
  const next = Array.isArray(value) ? value[0] : value
  if (typeof next === 'number' && Number.isFinite(next)) {
    kmPerPixelDraft.value = next
  }
}

async function applyKmPerPixel(): Promise<void> {
  const value = snapKmPerPixel(kmPerPixelDraft.value)
  kmPerPixelDraft.value = value
  if (value === settings.value.kmPerPixel) return
  try {
    await settingsStore.updateSetting(
      'Weather.Visualisation.Axe.kmParPixel',
      value,
    )
  } catch (cause) {
    console.error('Modification de l’échelle X impossible :', cause)
  }
}

onMounted(() => {
  ensureProfiles()
  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.weather-charts {
  display: flex;
  flex-direction: column;
  height: calc(100% - 24px);
  margin: 12px;
  min-height: 0;
  padding: 14px 16px 0;
}

.weather-charts__header {
  display: flex;
  align-items: center;
  flex: 0 0 auto;
  padding-bottom: 10px;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.12);
}

.weather-charts__heading {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.weather-charts__controls {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 22px;
  flex: 0 0 auto;
  padding: 10px 0 6px;
}

.weather-charts__control-group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 2px 10px;
}

.weather-charts__x-scale {
  flex: 0 0 160px;
  min-width: 140px;
}

.weather-charts__active-group {
  align-self: center;
  margin-left: auto;
  font-size: 0.72rem;
  color: rgba(var(--v-theme-on-surface), 0.62);
  white-space: nowrap;
}

.weather-charts__control-title {
  font-size: 0.72rem;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.03em;
  color: rgba(var(--v-theme-on-surface), 0.55);
  white-space: nowrap;
}

.weather-charts__legend {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 18px;
  flex: 0 0 auto;
  padding: 4px 0 10px;
  border-bottom: 1px solid rgba(var(--v-theme-on-surface), 0.12);
}

.weather-charts__legend-group {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 3px 8px;
}

.weather-charts__legend-item {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 0.67rem;
  color: rgba(var(--v-theme-on-surface), 0.7);
  white-space: nowrap;
}

.weather-charts__swatch {
  width: 11px;
  height: 7px;
  border-radius: 2px;
}

.weather-charts__body {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 14px 4px 18px 0;
}

.weather-charts__empty {
  padding: 32px;
  text-align: center;
}

.weather-charts__panels {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 14px;
  width: max-content;
  min-width: 100%;
}

.weather-chart-panel {
  width: max-content;
  min-width: 100%;
  padding: 10px 12px 12px;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  border-radius: 10px;
  background: rgba(var(--v-theme-surface), 0.7);
}

.weather-chart-panel__head {
  display: flex;
  align-items: center;
  min-height: 24px;
  margin-bottom: 4px;
}

.weather-chart-panel__title {
  font-size: 0.82rem;
  font-weight: 700;
}

.weather-chart-panel__state {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 180px;
  font-size: 0.8rem;
}
</style>
