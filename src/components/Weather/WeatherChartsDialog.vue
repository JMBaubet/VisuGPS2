<template>
  <v-card class="weather-charts" elevation="8" rounded="lg">
    <div class="weather-charts__header">
      <v-icon icon="mdi-chart-areaspline" size="20" class="mr-2" />
      <div class="weather-charts__heading">
        <span class="text-subtitle-1 font-weight-bold">Courbes détaillées</span>
        <span class="text-caption text-medium-emphasis">
          Météo du {{ dateLabel }} · {{ selectedGroupIds.length }} groupe{{
            selectedGroupIds.length > 1 ? 's' : ''
          }}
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
        <span class="weather-charts__control-title">Courbes</span>
        <v-checkbox-btn
          v-for="key in ALL_SERIES"
          :key="key"
          :model-value="selectedSeries.includes(key)"
          :label="WEATHER_SERIES_LABELS[key].label"
          density="compact"
          hide-details
          @update:model-value="toggleSeries(key)"
        />
        <v-checkbox-btn
          :model-value="showElevation"
          label="Profil altimétrique"
          density="compact"
          hide-details
          @update:model-value="showElevation = $event === true"
        />
      </div>

      <div class="weather-charts__control-group">
        <span class="weather-charts__control-title">Groupes</span>
        <v-checkbox-btn
          v-for="group in usableGroups"
          :key="group.id"
          :model-value="selectedGroupIds.includes(group.id)"
          :label="`G${group.id} · ${group.captain}`"
          density="compact"
          hide-details
          @update:model-value="toggleGroup(group.id)"
        />
      </div>

      <div class="weather-charts__control-group">
        <span class="weather-charts__control-title">Échelle X</span>
        <v-slider
          class="weather-charts__x-scale"
          :model-value="kmPerPixelDraft"
          :min="0.02"
          :max="1"
          :step="0.01"
          density="compact"
          hide-details
          @update:model-value="onKmPerPixelInput"
          @end="applyKmPerPixel"
        />
        <span class="text-caption text-medium-emphasis">
          {{ kmPerPixelDraft.toFixed(2) }} km/px
        </span>
      </div>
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
    </div>

    <div class="weather-charts__body">
      <div
        v-if="selectedGroupIds.length === 0"
        class="weather-charts__empty text-medium-emphasis"
      >
        Sélectionnez au moins un groupe.
      </div>
      <div v-else class="weather-charts__panels">
        <section
          v-for="panel in panels"
          :key="panel.groupId"
          class="weather-chart-panel"
        >
          <div class="weather-chart-panel__head">
            <span class="weather-chart-panel__title">
              G{{ panel.groupId }} · {{ panel.captain }}
            </span>
          </div>

          <div
            v-if="!panel.hasData"
            class="weather-chart-panel__state text-medium-emphasis"
          >
            <v-icon icon="mdi-cloud-off-outline" size="20" class="mr-2" />
            Prévisions non récupérées pour cette date et cette source.
          </div>

          <div
            v-else-if="panel.loading"
            class="weather-chart-panel__state text-medium-emphasis"
          >
            <v-progress-circular size="20" width="3" color="primary" indeterminate />
            <span class="ml-2">Calcul du profil…</span>
          </div>

          <div
            v-else-if="panel.error"
            class="weather-chart-panel__state text-warning"
          >
            <v-icon icon="mdi-alert-circle-outline" size="20" class="mr-2" />
            {{ panel.error }}
          </div>

          <WeatherCombinedChart
            v-else-if="panel.profile"
            :profile="panel.profile"
            :series="selectedSeries"
            :show-elevation="showElevation"
            :shared-max-distance-m="maxDistanceM"
          />
        </section>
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
  WEATHER_SERIES_LABELS,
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

const ALL_SERIES: WeatherSeriesKey[] = [
  'temperature',
  'wind',
  'gust',
  'precipitation',
]

const selectedSeries = ref<WeatherSeriesKey[]>([...ALL_SERIES])
const showElevation = ref(true)
const selectedGroupIds = ref<number[]>(
  weatherStore.selectedGroupId === null
    ? []
    : [weatherStore.selectedGroupId],
)
const kmPerPixelDraft = ref(settings.value.kmPerPixel)

const usableGroups = computed(() =>
  weatherStore.orderedGroups.filter(group =>
    weatherStore.isUsableGroup(group),
  ),
)

const dateLabel = computed(() =>
  formatWeatherDateLong(weatherStore.selectedDay),
)

const panels = computed(() =>
  selectedGroupIds.value
    .map(groupId => {
      const group = weatherStore.groups.find(
        candidate => candidate.id === groupId,
      )
      if (!group) return null
      return {
        groupId,
        captain: group.captain,
        hasData: weatherStore.hasData(weatherStore.selectedDay, group.variant),
        loading: weatherStore.profileLoading.includes(groupId),
        error: weatherStore.profileErrors[groupId] ?? null,
        profile: weatherStore.profiles[groupId] ?? null,
      }
    })
    .filter((panel): panel is NonNullable<typeof panel> => panel !== null),
)

const maxDistanceM = computed(() =>
  Math.max(
    0,
    ...panels.value
      .map(panel => panel.profile?.totalDistanceM ?? 0)
      .filter(distance => Number.isFinite(distance)),
  ),
)

function ensureSelectedProfiles(): void {
  for (const groupId of selectedGroupIds.value) {
    const group = weatherStore.groups.find(
      candidate => candidate.id === groupId,
    )
    if (
      group &&
      weatherStore.hasData(weatherStore.selectedDay, group.variant)
    ) {
      void weatherStore.ensureProfile(groupId)
    }
  }
}

function toggleSeries(key: WeatherSeriesKey): void {
  selectedSeries.value = selectedSeries.value.includes(key)
    ? selectedSeries.value.filter(series => series !== key)
    : [...selectedSeries.value, key]
}

function toggleGroup(groupId: number): void {
  selectedGroupIds.value = selectedGroupIds.value.includes(groupId)
    ? selectedGroupIds.value.filter(id => id !== groupId)
    : [...selectedGroupIds.value, groupId]
}

function toggleSettings(): void {
  appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && !appStore.isSettingsDrawerOpen) {
    emit('close')
  }
}

watch(selectedGroupIds, ensureSelectedProfiles)
watch(() => weatherStore.profiles, ensureSelectedProfiles)
watch(
  () => weatherStore.groups,
  groups => {
    const known = new Set(groups.map(group => group.id))
    selectedGroupIds.value = selectedGroupIds.value.filter(id => known.has(id))
  },
)

watch(
  () => settings.value.kmPerPixel,
  value => {
    kmPerPixelDraft.value = value
  },
)

function onKmPerPixelInput(value: number | number[]): void {
  const next = Array.isArray(value) ? value[0] : value
  if (typeof next === 'number' && Number.isFinite(next)) {
    kmPerPixelDraft.value = next
  }
}

async function applyKmPerPixel(): Promise<void> {
  const value = Math.min(1, Math.max(0.02, kmPerPixelDraft.value))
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
  ensureSelectedProfiles()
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
