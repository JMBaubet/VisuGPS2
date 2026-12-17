<template>
  <v-dialog
    :model-value="modelValue"
    max-width="880"
    scrollable
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-account-group-outline" />
        <span>Groupes de préparation</span>
        <v-chip size="small" variant="tonal" class="ml-1">
          {{ draft.length }}/10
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
          Chaque groupe porte un numéro de cran stable (1 à 10) : c'est lui qui
          sert aux raccourcis clavier de la vue. La vitesse est pour l'instant
          linéaire sur tout le parcours.
        </p>

        <div class="d-flex align-center ga-2 mb-3">
          <span class="text-caption text-medium-emphasis">
            Les prénoms de capitaine proviennent de la liste JSON autorisée.
          </span>
          <v-spacer />
          <v-btn
            size="small"
            variant="tonal"
            prepend-icon="mdi-account-cog-outline"
            :disabled="saving"
            @click="emit('manage-captains')"
          >
            Gérer les capitaines
          </v-btn>
        </div>

        <v-alert
          v-if="error"
          type="error"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          {{ error }}
        </v-alert>

        <v-alert
          v-if="draft.length === 0"
          type="info"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          Aucun groupe : les courbes ne pourront pas être calculées tant qu'un
          groupe n'aura pas été défini.
        </v-alert>

        <div class="weather-groups-editor">
          <v-card
            v-for="group in orderedDraft"
            :key="group.id"
            class="weather-group-editor"
            variant="outlined"
          >
            <div class="weather-group-editor__head">
              <span class="weather-group-editor__number">Groupe {{ group.id }}</span>
              <v-spacer />
              <v-btn
                icon="mdi-delete-outline"
                size="small"
                variant="text"
                density="comfortable"
                color="error"
                :disabled="saving"
                title="Supprimer ce groupe"
                @click="removeGroup(group.id)"
              />
            </div>

            <v-row dense>
              <v-col cols="12" sm="6" md="3">
                <v-select
                  v-model="group.captain"
                  label="Prénom du capitaine"
                  :items="captains"
                  density="compact"
                  variant="outlined"
                  hide-details="auto"
                  :error-messages="captainError(group) ? [captainError(group)!] : []"
                  :disabled="saving"
                  no-data-text="Aucun prénom autorisé"
                />
              </v-col>
              <v-col cols="6" sm="4" md="2">
                <v-text-field
                  v-model="group.departure"
                  label="Départ"
                  type="time"
                  density="compact"
                  variant="outlined"
                  hide-details="auto"
                  :error-messages="departureError(group) ? [departureError(group)!] : []"
                  :disabled="saving"
                />
              </v-col>
              <v-col cols="6" sm="4" md="2">
                <v-text-field
                  v-model.number="group.speedKmh"
                  label="Vitesse"
                  type="number"
                  min="1"
                  step="0.5"
                  suffix="km/h"
                  density="compact"
                  variant="outlined"
                  hide-details="auto"
                  :error-messages="speedError(group) ? [speedError(group)!] : []"
                  :disabled="saving"
                />
              </v-col>
              <v-col cols="12" sm="4" md="5">
                <v-select
                  v-model="group.variant"
                  label="Trace"
                  :items="variantItems"
                  item-title="title"
                  item-value="value"
                  :item-props="variantItemProps"
                  density="compact"
                  variant="outlined"
                  hide-details="auto"
                  :disabled="saving"
                />
              </v-col>
            </v-row>
          </v-card>
        </div>

        <div class="d-flex justify-center mt-3">
          <v-btn
            variant="tonal"
            prepend-icon="mdi-plus"
            :disabled="!canAdd || saving"
            @click="addGroup"
          >
            Ajouter un groupe
          </v-btn>
        </div>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" :disabled="saving" @click="close">Annuler</v-btn>
        <v-spacer />
        <v-btn
          color="primary"
          variant="flat"
          :loading="saving"
          :disabled="saving || hasErrors"
          prepend-icon="mdi-content-save-outline"
          @click="save"
        >
          Enregistrer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { WeatherGroup } from '../../stores/weather'
import type { TraceVariant } from '../../stores/traces'

const props = defineProps<{
  modelValue: boolean
  groups: WeatherGroup[]
  saving: boolean
  error: string | null
  alternativeAvailable: boolean
  activeSource: TraceVariant
  captains: string[]
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  save: [groups: WeatherGroup[]]
  'manage-captains': []
}>()

const draft = ref<WeatherGroup[]>([])
const MAX_GROUPS = 10

const orderedDraft = computed(() =>
  [...draft.value].sort((first, second) => first.id - second.id),
)

const canAdd = computed(() => draft.value.length < MAX_GROUPS)

const variantItems = computed(() => [
  { title: 'Principale', value: 'main' },
  { title: 'Alternative', value: 'alternative' },
])

function variantItemProps(item: { value: string }): { disabled: boolean } {
  return {
    disabled: item.value === 'alternative' && !props.alternativeAvailable,
  }
}

const hasErrors = computed(() =>
  draft.value.some(
    group =>
      captainError(group) !== null ||
      departureError(group) !== null ||
      speedError(group) !== null ||
      (group.variant === 'alternative' && !props.alternativeAvailable),
  ),
)

watch(
  () => props.modelValue,
  open => {
    if (open) {
      draft.value = props.groups
        .map(group => ({ ...group }))
        .sort((first, second) => first.id - second.id)
    }
  },
)

function captainError(group: WeatherGroup): string | null {
  const captain = group.captain.trim()
  if (!captain) return 'Prénom requis'
  return props.captains.includes(captain) ? null : 'Choisissez un prénom de la liste'
}

function departureError(group: WeatherGroup): string | null {
  return /^([01]\d|2[0-3]):[0-5]\d$/.test(group.departure)
    ? null
    : 'Heure HH:MM attendue'
}

function speedError(group: WeatherGroup): string | null {
  return Number.isFinite(group.speedKmh) && group.speedKmh > 0
    ? null
    : 'Vitesse positive requise'
}

function freeSlot(): number | null {
  for (let id = 1; id <= MAX_GROUPS; id++) {
    if (!draft.value.some(group => group.id === id)) return id
  }
  return null
}

function addGroup(): void {
  if (props.saving) return
  const id = freeSlot()
  if (id === null) return
  draft.value.push({
    id,
    captain: '',
    departure: '09:00',
    speedKmh: 20,
    variant:
      props.activeSource === 'alternative' && props.alternativeAvailable
        ? 'alternative'
        : 'main',
  })
}

function removeGroup(id: number): void {
  if (props.saving) return
  draft.value = draft.value.filter(group => group.id !== id)
}

function save(): void {
  if (props.saving || hasErrors.value) return
  emit(
    'save',
    [...draft.value]
      .map(group => ({ ...group, captain: group.captain.trim() }))
      .sort((first, second) => first.id - second.id),
  )
}

function close(): void {
  if (!props.saving) emit('update:modelValue', false)
}
</script>

<style scoped>
.weather-groups-editor {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.weather-group-editor {
  padding: 10px 12px 4px;
}

.weather-group-editor__head {
  display: flex;
  align-items: center;
  min-height: 30px;
  margin-bottom: 2px;
}

.weather-group-editor__number {
  font-size: 0.8rem;
  font-weight: 700;
  color: rgb(var(--v-theme-primary));
}
</style>
