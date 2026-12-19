<template>
  <div class="weather-curves">
    <div class="weather-curves__head">
      <v-icon icon="mdi-chart-line" size="18" class="mr-2" />
      <span class="text-subtitle-2">Courbes</span>
      <v-spacer />
      <v-btn
        variant="text"
        size="small"
        density="comfortable"
        prepend-icon="mdi-chart-areaspline"
        :disabled="!profile"
        title="Ouvrir les courbes détaillées"
        @click="emit('open-charts')"
      >
        Détail
      </v-btn>
    </div>

    <div class="weather-curves__body">
      <v-sheet
        v-if="loading"
        rounded="lg"
        border
        class="weather-curves__state pa-4 text-center"
      >
        <v-progress-circular size="24" width="3" color="primary" indeterminate />
        <div class="text-caption mt-2">Calcul des courbes…</div>
      </v-sheet>

      <v-alert
        v-else-if="error"
        type="warning"
        variant="tonal"
        density="compact"
      >
        {{ error }}
      </v-alert>

      <template v-else-if="profile">
        <v-card class="weather-curve-card">
          <div class="weather-curve-card__head">
            <v-icon icon="mdi-thermometer" size="16" class="mr-2" />
            <span class="weather-curve-card__title">Température</span>
            <v-spacer />
            <v-btn
              icon="mdi-arrow-expand"
              size="x-small"
              variant="text"
              density="comfortable"
              title="Agrandir les courbes"
              @click="emit('open-charts')"
            />
          </div>
          <WeatherCurveChart
            :profile="profile"
            kind="temperature"
            :temperature-colors="settings.temperatureColors"
            :wind-colors="settings.windColors"
            :elevation-color="settings.elevationColor"
            :precipitation-color="settings.precipitationColor"
            :precipitation-opacity="settings.precipitationOpacity"
            :gust-opacity="settings.gustOpacity"
            :gust-line-style="settings.gustLineStyle"
            :elevation-scale="settings.elevationScale"
            :elevation-min="settings.elevationMin"
            :elevation-max="settings.elevationMax"
          />
          <div class="weather-curve-card__foot">
            <div class="weather-curve-card__swatches">
              <span
                v-for="(color, index) in settings.temperatureColors"
                :key="`temperature-${index}`"
                class="weather-curve-card__swatch"
                :style="{ backgroundColor: color }"
                :title="TEMPERATURE_BAND_LABELS[index]"
              />
            </div>
            <span class="text-caption text-medium-emphasis">
              0 → {{ distanceKm }} km
            </span>
          </div>
        </v-card>

        <v-card class="weather-curve-card">
          <div class="weather-curve-card__head">
            <v-icon icon="mdi-weather-windy" size="16" class="mr-2" />
            <span class="weather-curve-card__title">Vent et rafales</span>
            <v-spacer />
            <v-btn
              icon="mdi-arrow-expand"
              size="x-small"
              variant="text"
              density="comfortable"
              title="Agrandir les courbes"
              @click="emit('open-charts')"
            />
          </div>
          <WeatherCurveChart
            :profile="profile"
            kind="wind"
            :temperature-colors="settings.temperatureColors"
            :wind-colors="settings.windColors"
            :elevation-color="settings.elevationColor"
            :precipitation-color="settings.precipitationColor"
            :precipitation-opacity="settings.precipitationOpacity"
            :gust-opacity="settings.gustOpacity"
            :gust-line-style="settings.gustLineStyle"
            :elevation-scale="settings.elevationScale"
            :elevation-min="settings.elevationMin"
            :elevation-max="settings.elevationMax"
          />
          <div class="weather-curve-card__foot">
            <div class="weather-curve-card__swatches">
              <span
                v-for="(color, index) in settings.windColors"
                :key="`wind-${index}`"
                class="weather-curve-card__swatch"
                :style="{ backgroundColor: color }"
                :title="WIND_BAND_LABELS[index]"
              />
            </div>
            <span class="text-caption text-medium-emphasis">
              trait plein = vent · pointillé = rafales
            </span>
          </div>
        </v-card>

        <v-card v-if="hasPrecipitation" class="weather-curve-card">
          <div class="weather-curve-card__head">
            <v-icon icon="mdi-weather-pouring" size="16" class="mr-2" />
            <span class="weather-curve-card__title">Précipitations</span>
            <v-spacer />
            <v-btn
              icon="mdi-arrow-expand"
              size="x-small"
              variant="text"
              density="comfortable"
              title="Agrandir les courbes"
              @click="emit('open-charts')"
            />
          </div>
          <WeatherCurveChart
            :profile="profile"
            kind="precipitation"
            :temperature-colors="settings.temperatureColors"
            :wind-colors="settings.windColors"
            :elevation-color="settings.elevationColor"
            :precipitation-color="settings.precipitationColor"
            :precipitation-opacity="settings.precipitationOpacity"
            :gust-opacity="settings.gustOpacity"
            :gust-line-style="settings.gustLineStyle"
            :elevation-scale="settings.elevationScale"
            :elevation-min="settings.elevationMin"
            :elevation-max="settings.elevationMax"
          />
          <div class="weather-curve-card__foot">
            <span class="weather-curve-card__precip-key">mm/h</span>
            <span class="text-caption text-medium-emphasis">
              0 → {{ distanceKm }} km
            </span>
          </div>
        </v-card>
      </template>

      <v-sheet
        v-else
        rounded="lg"
        border
        class="weather-curves__state pa-4 text-center"
      >
        <v-icon icon="mdi-chart-line" size="28" class="mb-1" />
        <div class="text-caption">{{ emptyMessage }}</div>
      </v-sheet>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { WeatherProfile } from '../../stores/weather'
import { useWeatherChartSettings } from '../../composables/useWeatherChartSettings'
import {
  TEMPERATURE_BAND_LABELS,
  WIND_BAND_LABELS,
} from '../../utils/weatherChart'
import WeatherCurveChart from './WeatherCurveChart.vue'

const props = defineProps<{
  profile: WeatherProfile | null
  loading: boolean
  error: string | null
  emptyMessage: string
}>()

const emit = defineEmits<{
  'open-charts': []
}>()

const { settings } = useWeatherChartSettings()

const hasPrecipitation = computed(
  () =>
    props.profile?.points.some(
      point =>
        point.precipitationMm !== null && point.precipitationMm > 0,
    ) ?? false,
)

const distanceKm = computed(() =>
  ((props.profile?.totalDistanceM ?? 0) / 1000).toLocaleString('fr-FR', {
    maximumFractionDigits: 1,
  }),
)
</script>

<style scoped>
.weather-curves {
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.weather-curves__head {
  display: flex;
  align-items: center;
  padding: 10px 12px 8px;
}

.weather-curves__body {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 0 12px 16px;
}

.weather-curves__state {
  color: rgba(var(--v-theme-on-surface), 0.65);
}

.weather-curve-card {
  flex: 0 0 auto;
  padding: 7px 10px 8px;
}

.weather-curve-card__head {
  display: flex;
  align-items: center;
  min-height: 24px;
}

.weather-curve-card__title {
  font-size: 0.8rem;
  font-weight: 700;
}

.weather-curve-card__foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px 10px;
  min-height: 18px;
}

.weather-curve-card__swatches {
  display: flex;
  align-items: center;
  gap: 2px;
}

.weather-curve-card__swatch {
  width: 13px;
  height: 5px;
  border-radius: 2px;
}

.weather-curve-card__precip-key {
  font-size: 0.68rem;
  font-weight: 600;
  color: #1e88e5;
}
</style>
