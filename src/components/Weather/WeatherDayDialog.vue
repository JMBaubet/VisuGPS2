<template>
  <v-dialog
    :model-value="modelValue"
    max-width="780"
    scrollable
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-calendar-month-outline" />
        <span>Calendrier météo</span>
        <v-chip size="small" variant="tonal" class="ml-1">
          {{ sourceLabel }}
        </v-chip>
        <v-spacer />
        <v-btn
          icon="mdi-close"
          variant="text"
          density="comfortable"
          title="Fermer"
          @click="close"
        />
      </v-card-title>

      <v-card-text>
        <p class="text-body-2 text-medium-emphasis mb-3">
          Les 15 prochains jours. Les prévisions sont demandées de 07:00 à 19:00
          dans le fuseau local du poste. Choisir une date ne lance aucun appel ;
          le bouton en bas récupère ou rafraîchit la journée sélectionnée.
        </p>

        <v-alert
          v-if="error"
          type="error"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          {{ error }}
        </v-alert>

        <div class="weather-calendar">
          <v-card
            v-for="(day, index) in calendarDays"
            :key="day.date"
            link
            class="weather-calendar__day"
            :class="{
              'weather-calendar__day--selected': day.date === selectedDate,
              'weather-calendar__day--today': index === 0,
            }"
            :style="{ '--weather-day-color': day.freshness.color }"
            @click="emit('update:selectedDate', day.date)"
          >
            <div class="weather-calendar__label">
              {{ formatWeatherDateLong(day.date) }}
            </div>
            <div class="weather-calendar__today">
              {{ index === 0 ? "Aujourd'hui" : '' }}
            </div>
            <div class="weather-calendar__state">
              <v-icon
                icon="mdi-circle"
                size="10"
                :color="day.freshness.color"
              />
              <span>{{ day.freshness.label }}</span>
            </div>
            <div class="weather-calendar__meta text-caption">
              <template v-if="day.summary">
                {{ day.freshness.ageLabel }}<br>
                {{ formatDateTime(day.summary.fetchedAt) }}
              </template>
              <template v-else>Non récupéré</template>
            </div>
          </v-card>
        </div>
      </v-card-text>

      <v-card-actions>
        <div class="weather-day-dialog__selected">
          <span class="text-medium-emphasis">Date retenue :</span>
          <strong>{{ formatWeatherDateLong(selectedDate) }}</strong>
          <span
            v-if="selectedSummary"
            class="weather-day-dialog__status"
            :style="{ color: selectedFreshness.color }"
          >
            {{ selectedFreshness.label }} · {{ selectedFreshness.ageLabel }}
          </span>
          <span v-else class="text-medium-emphasis">· non récupérée</span>
        </div>
        <v-spacer />
        <v-btn variant="text" @click="close">Fermer</v-btn>
        <v-btn
          color="primary"
          variant="flat"
          :loading="fetching"
          :prepend-icon="selectedSummary ? 'mdi-refresh' : 'mdi-cloud-download-outline'"
          @click="emit('fetch')"
        >
          {{ selectedSummary ? 'Rafraîchir' : 'Récupérer' }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useWeatherClock } from '../../composables/useWeatherClock'
import type {
  WeatherDaySummary,
  WeatherSourceSummary,
} from '../../stores/weather'
import type { TraceVariant } from '../../stores/traces'
import { formatDateTime } from '../../utils/format'
import {
  formatWeatherDateLong,
  weatherDateRange,
} from '../../utils/weatherDates'
import { weatherFreshness } from '../../utils/weatherFreshness'

const props = defineProps<{
  modelValue: boolean
  days: WeatherDaySummary[]
  source: TraceVariant
  selectedDate: string
  fetching: boolean
  error: string | null
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  'update:selectedDate': [value: string]
  fetch: []
}>()

const now = useWeatherClock()

const sourceLabel = computed(() =>
  props.source === 'alternative' ? 'Trace alternative' : 'Trace principale',
)

const calendarDays = computed(() =>
  weatherDateRange(new Date(), 15).map(date => {
    const summary =
      props.days.find(day => day.date === date)?.[props.source] ?? null
    return {
      date,
      summary,
      freshness: weatherFreshness(summary?.fetchedAt ?? null, now.value),
    }
  }),
)

const selectedSummary = computed<WeatherSourceSummary | null>(
  () =>
    props.days.find(day => day.date === props.selectedDate)?.[props.source] ??
    null,
)

const selectedFreshness = computed(() =>
  weatherFreshness(selectedSummary.value?.fetchedAt ?? null, now.value),
)

function close(): void {
  emit('update:modelValue', false)
}
</script>

<style scoped>
.weather-calendar {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(128px, 1fr));
  gap: 10px;
}

.weather-calendar__day {
  position: relative;
  min-height: 126px;
  padding: 10px;
  border-top: 3px solid var(--weather-day-color);
}

.weather-calendar__day--selected {
  outline: 2px solid rgb(var(--v-theme-primary));
  outline-offset: -2px;
}

.weather-calendar__label {
  font-size: 0.82rem;
  font-weight: 600;
  line-height: 1.2;
}

.weather-calendar__today {
  min-height: 16px;
  font-size: 0.68rem;
  color: rgb(var(--v-theme-primary));
  text-transform: uppercase;
  letter-spacing: 0.03em;
}

.weather-calendar__state {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 8px;
  font-size: 0.75rem;
  font-weight: 600;
}

.weather-calendar__meta {
  margin-top: 4px;
  color: rgba(var(--v-theme-on-surface), 0.62);
  line-height: 1.3;
}

.weather-day-dialog__selected {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px;
  font-size: 0.82rem;
}

.weather-day-dialog__status {
  font-weight: 600;
}
</style>
