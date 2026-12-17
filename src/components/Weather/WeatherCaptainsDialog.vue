<template>
  <v-dialog
    :model-value="modelValue"
    max-width="560"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-account-cog-outline" />
        <span>Capitaines autorisés</span>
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
          Cette liste est enregistrée dans
          <code>traces/&lt;trace&gt;/capitaines.json</code>. Seuls les prénoms
          présents ici peuvent être choisis pour les groupes.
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

        <div v-if="draft.length" class="weather-captains__list mb-4">
          <v-chip
            v-for="captain in draft"
            :key="captain"
            closable
            :disabled="saving"
            @click:close="remove(captain)"
          >
            {{ captain }}
          </v-chip>
        </div>
        <p v-else class="text-body-2 text-medium-emphasis mb-4">
          Aucun prénom. Ajoutez-en au moins un pour créer un groupe.
        </p>

        <div class="d-flex ga-2">
          <v-text-field
            v-model="newCaptain"
            label="Ajouter un prénom"
            density="compact"
            variant="outlined"
            hide-details
            :disabled="saving"
            @keyup.enter="add"
          />
          <v-btn
            variant="tonal"
            prepend-icon="mdi-plus"
            :disabled="saving || !newCaptain.trim()"
            @click="add"
          >
            Ajouter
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
          :disabled="saving"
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
import { ref, watch } from 'vue'

const props = defineProps<{
  modelValue: boolean
  captains: string[]
  saving: boolean
  error: string | null
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  save: [captains: string[]]
}>()

const draft = ref<string[]>([])
const newCaptain = ref('')

watch(
  () => props.modelValue,
  open => {
    if (!open) return
    draft.value = [...props.captains]
    newCaptain.value = ''
  },
)

function add(): void {
  const captain = newCaptain.value.trim()
  if (!captain || props.saving) return
  if (!draft.value.includes(captain)) {
    draft.value = [...draft.value, captain]
  }
  newCaptain.value = ''
}

function remove(captain: string): void {
  if (props.saving) return
  draft.value = draft.value.filter(name => name !== captain)
}

function close(): void {
  if (!props.saving) emit('update:modelValue', false)
}

function save(): void {
  if (props.saving) return
  emit('save', [...draft.value])
}
</script>

<style scoped>
.weather-captains__list {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
