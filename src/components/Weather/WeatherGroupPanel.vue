<template>
  <div class="weather-groups">
    <div class="weather-groups__head">
      <div class="weather-groups__heading">
        <v-icon icon="mdi-account-group" size="18" class="mr-2" />
        <span class="text-subtitle-2">Groupes</span>
        <v-chip size="x-small" variant="tonal" class="ml-2">
          {{ groups.length }}
        </v-chip>
        <v-spacer />
        <v-btn
          icon="mdi-cog-outline"
          size="small"
          variant="text"
          density="comfortable"
          title="Gérer les groupes"
          @click="emit('open-groups')"
        />
      </div>
      <div class="text-caption text-medium-emphasis">
        Météo du {{ dateLabel }} · {{ sourceLabel }}
      </div>
    </div>

    <v-divider />

    <div class="weather-groups__body">
      <template v-if="orderedGroups.length > 0">
        <v-card
          v-for="group in orderedGroups"
          :key="group.id"
          class="weather-group"
          :class="{
            'weather-group--selected': group.id === selectedGroupId,
            'weather-group--disabled': isDisabled(group),
          }"
          :title="isDisabled(group) ? 'Trace alternative indisponible' : undefined"
          @click="onSelect(group)"
        >
          <div class="weather-group__top">
            <span class="weather-group__number">G{{ group.id }}</span>
            <span class="weather-group__captain text-truncate">
              {{ group.captain || 'Sans prénom' }}
            </span>
            <v-chip
              size="x-small"
              variant="tonal"
              :color="group.variant === 'alternative' ? 'info' : undefined"
            >
              {{ group.variant === 'alternative' ? 'Alt.' : 'Princ.' }}
            </v-chip>
          </div>
          <div class="weather-group__meta text-caption">
            <span>{{ group.departure }}</span>
            <span class="weather-group__dot">·</span>
            <span>{{ formattedSpeed(group.speedKmh) }} km/h</span>
            <v-spacer />
            <v-icon
              v-if="group.id === selectedGroupId"
              icon="mdi-check-circle"
              size="15"
              color="primary"
            />
          </div>
        </v-card>
      </template>

      <v-sheet
        v-else
        rounded="lg"
        border
        class="weather-groups__empty pa-4 text-center"
      >
        <v-icon icon="mdi-account-plus-outline" size="28" class="mb-1" />
        <div class="text-body-2 mb-3">
          Aucun groupe de préparation.
        </div>
        <v-btn
          size="small"
          variant="tonal"
          color="primary"
          prepend-icon="mdi-plus"
          @click="emit('open-groups')"
        >
          Créer un groupe
        </v-btn>
      </v-sheet>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { WeatherGroup } from '../../stores/weather'
import type { TraceVariant } from '../../stores/traces'

const props = defineProps<{
  groups: WeatherGroup[]
  selectedGroupId: number | null
  activeSource: TraceVariant
  alternativeAvailable: boolean
  dateLabel: string
}>()

const emit = defineEmits<{
  select: [groupId: number]
  'open-groups': []
}>()

const orderedGroups = computed(() =>
  [...props.groups].sort((first, second) => first.id - second.id),
)

const sourceLabel = computed(() =>
  props.activeSource === 'alternative'
    ? 'trace alternative'
    : 'trace principale',
)

function isDisabled(group: WeatherGroup): boolean {
  return group.variant === 'alternative' && !props.alternativeAvailable
}

function formattedSpeed(speed: number): string {
  return speed.toLocaleString('fr-FR', { maximumFractionDigits: 1 })
}

function onSelect(group: WeatherGroup): void {
  if (isDisabled(group)) return
  emit('select', group.id)
}
</script>

<style scoped>
.weather-groups {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.weather-groups__head {
  flex: 0 0 auto;
  padding: 12px 12px 8px;
}

.weather-groups__heading {
  display: flex;
  align-items: center;
  min-height: 32px;
}

.weather-groups__body {
  display: flex;
  flex-direction: column;
  gap: 8px;
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 12px;
}

.weather-group {
  flex: 0 0 auto;
  padding: 9px 10px;
  cursor: pointer;
  border: 1px solid rgba(var(--v-theme-on-surface), 0.12);
  transition: border-color 0.15s ease, background-color 0.15s ease;
}

.weather-group:hover {
  border-color: rgba(var(--v-theme-primary), 0.5);
}

.weather-group--selected {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.08);
}

.weather-group--disabled {
  cursor: default;
  opacity: 0.55;
}

.weather-group__top {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}

.weather-group__number {
  flex: 0 0 auto;
  font-size: 0.72rem;
  font-weight: 700;
  color: rgb(var(--v-theme-primary));
}

.weather-group__captain {
  flex: 1 1 auto;
  font-size: 0.86rem;
  font-weight: 600;
}

.weather-group__meta {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-top: 4px;
  color: rgba(var(--v-theme-on-surface), 0.62);
}

.weather-group__dot {
  opacity: 0.5;
}

.weather-groups__empty {
  color: rgba(var(--v-theme-on-surface), 0.7);
}
</style>
