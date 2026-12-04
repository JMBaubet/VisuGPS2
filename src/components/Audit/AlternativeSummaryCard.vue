<template>
  <v-card class="alternative-card" variant="outlined">
    <v-card-item>
      <template #prepend>
        <v-icon icon="mdi-source-branch" color="#4FC3F7" />
      </template>
      <v-card-title class="alternative-card__title">
        Trace alternative
      </v-card-title>
      <v-card-subtitle class="alternative-card__subtitle">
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
      <p v-else-if="needsPublish" class="alternative-card__hint alternative-card__hint--warning">
        Modifications non publiées.
      </p>
      <p v-else-if="publishedAt" class="alternative-card__hint alternative-card__hint--success">
        GPX publié le {{ formatDateTime(publishedAt) }}.
      </p>
      <p class="alternative-card__hint">
        Elle reste liée à la trace principale et sera supprimée avec elle.
      </p>
    </v-card-text>

    <v-card-actions>
      <v-btn
        size="small"
        variant="text"
        prepend-icon="mdi-arrow-left"
        @click="emit('exit')"
      >
        Quitter
      </v-btn>
      <v-spacer />
      <v-btn
        size="small"
        color="info"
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
  exit: []
}>()

const distanceLabel = computed(() => formatDistance(props.distanceM))
const dplusLabel = computed(() => formatElevation(props.dplusM))

const stateLabel = computed(() => {
  if (props.publishedAt) {
    return props.needsPublish ? 'Modifications non publiées' : 'GPX à jour'
  }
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

.alternative-card__hint--warning {
  color: #ffc107;
  opacity: 1;
}

.alternative-card__hint--success {
  color: #4caf50;
  opacity: 1;
}
</style>
