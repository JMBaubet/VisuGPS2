<template>
  <v-app :theme="appStore.theme" class="h-screen w-screen">
    <v-layout>
      <WeatherToolbar
        :trace-name="traceName"
        :source="weatherStore.activeSource"
        :alternative-available="alternativeAvailable"
        :ready="ready"
        :group-count="weatherStore.groupCount"
        :selected-group-label="weatherStore.selectedGroupLabel"
        :weather-color="weatherColor"
        :weather-title="weatherTitle"
        :fetching="weatherStore.fetching"
        @back="goHome"
        @update:source="onSourceChange"
        @open-day="openDayDialog"
        @open-groups="openGroupsDialog"
        @open-settings="toggleSettings"
      />

      <v-navigation-drawer permanent width="360" class="weather-panel">
        <div class="weather-side">
          <WeatherGroupPanel
            :groups="weatherStore.groups"
            :selected-group-id="weatherStore.selectedGroupId"
            :active-source="weatherStore.activeSource"
            :alternative-available="alternativeAvailable"
            :date-label="selectedDateLong"
            @select="onSelectGroup"
            @open-groups="openGroupsDialog"
          />
          <v-divider />
          <WeatherCurvePanel
            :profile="weatherStore.selectedProfile"
            :loading="weatherStore.selectedProfileLoading"
            :error="weatherStore.selectedProfileError"
            :empty-message="curvesEmptyMessage"
            @open-charts="openCharts"
          />
        </div>
      </v-navigation-drawer>

      <v-main>
        <WeatherChartsDialog
          v-if="chartsOpen"
          @close="chartsOpen = false"
        />

        <div v-else class="weather-stage">
          <v-progress-circular
            v-if="weatherStore.loading"
            :size="58"
            :width="6"
            color="primary"
            indeterminate
          />

          <v-card v-else-if="fatalError" class="weather-empty" variant="outlined">
            <v-icon
              icon="mdi-alert-circle-outline"
              size="48"
              color="error"
              class="mb-3"
            />
            <h2 class="text-h6 mb-2">Météo indisponible</h2>
            <p class="text-body-2 text-medium-emphasis">{{ fatalError }}</p>
            <v-btn variant="text" prepend-icon="mdi-home" class="mt-4" @click="goHome">
              Retour à l'accueil
            </v-btn>
          </v-card>

          <v-card v-else class="weather-empty" variant="outlined">
            <v-icon
              icon="mdi-weather-partly-cloudy"
              size="50"
              color="primary"
              class="mb-2"
            />
            <h2 class="text-h6 mb-1">
              {{ preparationHeadline }}
            </h2>
            <p class="text-body-2 text-medium-emphasis mb-1">
              {{ selectedDateLong }} · {{ sourceLabel }}
            </p>
            <p class="text-body-2 mb-4">
              {{ preparationDetails }}
            </p>

            <div v-if="selectedSummary" class="weather-empty__summary mb-4">
              <v-chip
                size="small"
                variant="tonal"
                :prepend-icon="'mdi-circle'"
                :style="{ color: selectedFreshness.color }"
              >
                {{ selectedFreshness.label }} · {{ selectedFreshness.ageLabel }}
              </v-chip>
              <v-chip size="small" variant="tonal">
                {{ selectedSummary.sampleCount }} échantillons
              </v-chip>
              <v-chip size="small" variant="tonal">
                {{ selectedSummary.timezone }}
              </v-chip>
            </div>

            <div class="weather-empty__actions">
              <v-btn
                variant="tonal"
                color="primary"
                prepend-icon="mdi-calendar-month-outline"
                @click="openDayDialog"
              >
                Choisir une date
              </v-btn>
              <v-btn
                variant="tonal"
                prepend-icon="mdi-account-group"
                @click="openGroupsDialog"
              >
                Gérer les groupes
              </v-btn>
            </div>

            <p class="text-caption text-medium-emphasis mt-5">
              Les courbes sont disponibles dans la colonne de gauche. La carte
              météo sera affichée ici à partir de cette préparation.
            </p>
          </v-card>
        </div>
      </v-main>

      <SettingsDrawer :show-system="false" />

      <WeatherDayDialog
        v-model="dayDialogOpen"
        v-model:selected-date="weatherStore.selectedDay"
        :days="weatherStore.days"
        :source="weatherStore.activeSource"
        :fetching="weatherStore.fetching"
        :error="weatherStore.error"
        @fetch="onFetchDay"
      />

      <WeatherGroupsDialog
        v-model="groupsDialogOpen"
        :groups="weatherStore.groups"
        :saving="weatherStore.saving"
        :error="weatherStore.error"
        :alternative-available="alternativeAvailable"
        :active-source="weatherStore.activeSource"
        @save="onSaveGroups"
      />
    </v-layout>
  </v-app>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useAppStore } from '../stores/app'
import { useTracesStore } from '../stores/traces'
import { useWeatherStore, type WeatherGroup } from '../stores/weather'
import type { TraceVariant } from '../stores/traces'
import { useWeatherClock } from '../composables/useWeatherClock'
import WeatherToolbar from '../components/Weather/WeatherToolbar.vue'
import WeatherGroupPanel from '../components/Weather/WeatherGroupPanel.vue'
import WeatherCurvePanel from '../components/Weather/WeatherCurvePanel.vue'
import WeatherChartsDialog from '../components/Weather/WeatherChartsDialog.vue'
import WeatherDayDialog from '../components/Weather/WeatherDayDialog.vue'
import WeatherGroupsDialog from '../components/Weather/WeatherGroupsDialog.vue'
import SettingsDrawer from '../components/Accueil/SettingsDrawer.vue'
import {
  formatWeatherDateLong,
  formatWeatherDateShort,
} from '../utils/weatherDates'
import { weatherFreshness } from '../utils/weatherFreshness'

const GROUP_KEYS: Record<string, number> = {
  Digit1: 1,
  Digit2: 2,
  Digit3: 3,
  Digit4: 4,
  Digit5: 5,
  Digit6: 6,
  Digit7: 7,
  Digit8: 8,
  Digit9: 9,
  Digit0: 10,
  Numpad1: 1,
  Numpad2: 2,
  Numpad3: 3,
  Numpad4: 4,
  Numpad5: 5,
  Numpad6: 6,
  Numpad7: 7,
  Numpad8: 8,
  Numpad9: 9,
  Numpad0: 10,
}

const route = useRoute()
const router = useRouter()
const appStore = useAppStore()
const tracesStore = useTracesStore()
const weatherStore = useWeatherStore()
const now = useWeatherClock()

const dayDialogOpen = ref(false)
const groupsDialogOpen = ref(false)
const chartsOpen = ref(false)
const fatalError = ref<string | null>(null)

const traceId = computed(() => {
  const raw = route.query.traceId
  return typeof raw === 'string' && raw ? raw : null
})

const trace = computed(
  () => tracesStore.traces.find(entry => entry.id === traceId.value) ?? null,
)

const traceName = computed(() => trace.value?.name ?? '')

const alternativeAvailable = computed(() => {
  const alternative = trace.value?.alternative
  return (
    !!alternative &&
    !!alternative.published_at &&
    !!alternative.gpx_hash
  )
})

const ready = computed(
  () => !!trace.value && !weatherStore.loading && !fatalError.value,
)

const selectedDateLong = computed(() =>
  formatWeatherDateLong(weatherStore.selectedDay),
)

const selectedDateShort = computed(() =>
  formatWeatherDateShort(weatherStore.selectedDay),
)

const sourceLabel = computed(() =>
  weatherStore.activeSource === 'alternative'
    ? 'trace alternative'
    : 'trace principale',
)

const selectedSummary = computed(() => weatherStore.selectedSourceSummary)

const selectedFreshness = computed(() =>
  weatherFreshness(selectedSummary.value?.fetchedAt ?? null, now.value),
)

const weatherColor = computed(() => selectedFreshness.value.color)

const weatherTitle = computed(() => {
  const head = `Météo du ${selectedDateShort.value}`
  if (!selectedSummary.value) return `${head} — aucune donnée récupérée`
  return `${head} — ${selectedFreshness.value.label} (${selectedFreshness.value.ageLabel})`
})

const preparationHeadline = computed(() => {
  if (!selectedSummary.value) return 'Aucune donnée pour cette date'
  if (!weatherStore.selectedGroup) return 'Données prêtes, groupe à définir'
  return 'Préparation météo prête'
})

const preparationDetails = computed(() => {
  const group = weatherStore.selectedGroup
  if (!selectedSummary.value && !group) {
    return "Récupérez les prévisions de cette date puis créez un groupe pour préparer les courbes."
  }
  if (!selectedSummary.value) {
    return `Utilisez le calendrier pour récupérer les prévisions de la ${sourceLabel.value}.`
  }
  if (!group) {
    return "Créez un groupe avec son heure de départ et sa vitesse pour calculer les courbes."
  }
  return `${group.captain}, départ ${group.departure}, ${group.speedKmh.toLocaleString('fr-FR', { maximumFractionDigits: 1 })} km/h.`
})

const curvesEmptyMessage = computed(() => {
  if (!weatherStore.selectedGroup) {
    return 'Créez un groupe pour calculer les courbes.'
  }
  if (!weatherStore.selectedDayHasData) {
    return 'Récupérez la météo de cette date pour afficher les courbes.'
  }
  return 'Les courbes seront calculées dès que le profil sera disponible.'
})

function goHome(): void {
  void router.push({ name: 'accueil' })
}

function toggleSettings(): void {
  appStore.isSettingsDrawerOpen = !appStore.isSettingsDrawerOpen
}

function onSourceChange(source: TraceVariant): void {
  weatherStore.setSource(source)
}

function onSelectGroup(groupId: number): void {
  weatherStore.selectGroup(groupId)
}

function openDayDialog(): void {
  if (!ready.value) return
  weatherStore.clearError()
  dayDialogOpen.value = true
}

function openGroupsDialog(): void {
  if (!ready.value) return
  weatherStore.clearError()
  groupsDialogOpen.value = true
}

function openCharts(): void {
  chartsOpen.value = true
}

async function onFetchDay(): Promise<void> {
  await weatherStore.fetchDay()
}

async function onSaveGroups(groups: WeatherGroup[]): Promise<void> {
  const saved = await weatherStore.saveGroups(groups)
  if (saved) groupsDialogOpen.value = false
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  const tag = target.tagName.toLowerCase()
  return (
    tag === 'input' ||
    tag === 'textarea' ||
    tag === 'select' ||
    target.isContentEditable
  )
}

function onKeydown(event: KeyboardEvent): void {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) {
    return
  }
  if (
    dayDialogOpen.value ||
    groupsDialogOpen.value ||
    chartsOpen.value ||
    appStore.isSettingsDrawerOpen ||
    isTypingTarget(event.target)
  ) {
    return
  }
  const groupId = GROUP_KEYS[event.code]
  if (groupId === undefined) return
  if (!weatherStore.groups.some(group => group.id === groupId)) return
  event.preventDefault()
  weatherStore.selectGroup(groupId)
}

onMounted(async () => {
  window.addEventListener('keydown', onKeydown)
  await tracesStore.loadTraces()
  if (!traceId.value) {
    fatalError.value = "Aucune trace n'est sélectionnée."
    return
  }
  if (!trace.value) {
    fatalError.value = 'Trace introuvable.'
    return
  }
  const loaded = await weatherStore.initialize(
    trace.value.id,
    alternativeAvailable.value,
  )
  if (!loaded) {
    fatalError.value = weatherStore.error ?? 'Chargement météo impossible.'
  }
})

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown)
})
</script>

<style scoped>
.weather-panel :deep(.v-navigation-drawer__content) {
  overflow-x: hidden;
  overflow-y: auto;
}

.weather-side {
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.weather-stage {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 100%;
  padding: 24px;
  background:
    radial-gradient(
      circle at 50% 30%,
      rgba(var(--v-theme-primary), 0.06),
      transparent 55%
    );
}

.weather-empty {
  width: min(620px, 100%);
  padding: 30px 28px;
  text-align: center;
}

.weather-empty__summary {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
}

.weather-empty__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 10px;
}
</style>
