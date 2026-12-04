<template>
  <v-card class="alternative-card" variant="outlined">
    <v-card-item>
      <template #prepend>
        <v-icon icon="mdi-source-branch" color="#4FC3F7" />
      </template>
      <v-card-title class="alternative-card__title">
        Trace alternative
      </v-card-title>
      <v-card-subtitle v-if="stateLabel" class="alternative-card__subtitle">
        {{ stateLabel }}
      </v-card-subtitle>
    </v-card-item>

    <v-card-text class="pt-0">
      <div class="alternative-card__metrics">
        <div class="alternative-card__metric">
          <span class="alternative-card__label">Distance</span>
          <span class="alternative-card__value">{{ distanceLabel }}</span>
        </div>
        <div class="alternative-card__metric">
          <span class="alternative-card__label">D+ estimé</span>
          <span class="alternative-card__value">{{ dplusLabel }}</span>
        </div>
      </div>

      <p v-if="editsCount === 0" class="alternative-card__hint">
        Aucune modification : l'alternative est identique à la source.
      </p>
      <p class="alternative-card__hint">
        Elle reste liée à la trace principale et sera supprimée avec elle.
      </p>
    </v-card-text>

    <v-card-actions>
      <!-- État de publication, à gauche du bouton : modifications à publier
           en rouge, date de publication en vert sur deux lignes. -->
      <div
        v-if="needsPublish"
        class="alternative-card__status alternative-card__status--warning"
      >
        Modifications non publiées
      </div>
      <div
        v-else-if="publishedAt"
        class="alternative-card__status alternative-card__status--success"
      >
        <span>GPX publié le :</span>
        <span>{{ formatDateTime(publishedAt) }}</span>
      </div>
      <v-spacer />
      <!-- Vert dès que des modifications restent à publier : c'est l'action
           attendue avant de quitter la vue. -->
      <v-btn
        size="small"
        :color="needsPublish ? 'success' : 'info'"
        variant="tonal"
        prepend-icon="mdi-file-export"
        :disabled="editsCount === 0 || busy"
        :loading="busy"
        @click="emit('create')"
      >
        {{ publishedAt ? 'Recréer le GPX' : 'Créer le GPX' }}
      </v-btn>
    </v-card-actions>
  </v-card>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import {
  formatDateTime,
  formatDistance,
  formatElevation,
} from '../../utils/format'

const props = defineProps<{
  distanceM: number
  dplusM: number
  publishedAt: string | null
  needsPublish: boolean
  editsCount: number
  busy: boolean
}>()

const emit = defineEmits<{
  create: []
}>()

const distanceLabel = computed(() => formatDistance(props.distanceM))
const dplusLabel = computed(() => formatElevation(props.dplusM))

/**
 * Sous-titre d'état. Vide dès qu'un état de publication est affiché dans les
 * actions (date de publication ou modifications non publiées).
 */
const stateLabel = computed(() => {
  if (props.needsPublish || props.publishedAt) return ''
  return props.editsCount > 0 ? 'Non publiée' : 'Aucune modification'
})
</script>

<style scoped>
.alternative-card {
  margin: 8px;
  border-color: rgba(79, 195, 247, 0.65);
  background: rgba(79, 195, 247, 0.06);
}

.alternative-card__title {
  font-size: 0.95rem;
  font-weight: 600;
}

.alternative-card__subtitle {
  font-size: 0.75rem;
  opacity: 0.75;
}

.alternative-card__metrics {
  display: flex;
  gap: 20px;
  margin-bottom: 6px;
}

.alternative-card__metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.alternative-card__label {
  font-size: 0.68rem;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  opacity: 0.6;
}

.alternative-card__value {
  font-size: 0.95rem;
  font-weight: 600;
}

.alternative-card__hint {
  margin: 4px 0 0;
  font-size: 0.72rem;
  line-height: 1.35;
  opacity: 0.7;
}

/* État de publication, aligné avec le bouton : date sur deux lignes en vert,
   ou mention des modifications à publier en rouge. */
.alternative-card__status {
  display: flex;
  flex-direction: column;
  font-size: 0.72rem;
  font-weight: 600;
  line-height: 1.25;
}

.alternative-card__status--warning {
  color: #f44336;
}

.alternative-card__status--success {
  color: #4caf50;
}
</style>
