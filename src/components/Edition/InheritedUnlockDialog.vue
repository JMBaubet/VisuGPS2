<template>
  <v-dialog
    :model-value="modelValue"
    max-width="560"
    @update:model-value="onUpdate"
  >
    <v-card>
      <v-card-title class="d-flex align-center">
        <v-icon color="cyan-darken-2" class="mr-2">mdi-source-branch</v-icon>
        Segment hérité de la trace principale
      </v-card-title>
      <v-card-text>
        <p>
          Le segment{{ distanceLabel }} est verrouillé par la validation de la
          <strong>trace principale</strong> : sa caméra et sa validation y sont
          identiques.
        </p>
        <p class="mt-3">
          Le déverrouiller le rendra <strong>propre à l'alternative</strong> :
          vous pourrez retoucher sa caméra, et la synchronisation suivante ne le
          réécrasera plus.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" @click="emit('cancel')">Annuler</v-btn>
        <v-btn color="cyan-darken-2" variant="flat" @click="emit('confirm')">
          Déverrouiller
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation de **détachement** d'un segment hérité de la trace principale.
 *
 * Un segment hérité est verrouillé et non déverrouillable directement : cette
 * modale explicite la conséquence (le segment devient propre à l'alternative,
 * la synchronisation suivante ne le réécrasera plus).
 */
import { computed } from 'vue'
import { formatDistance } from '../../utils/format'

const props = defineProps<{
  /** Visibilité de la modale. */
  modelValue: boolean
  /** Distance du segment hérité à détacher (m), ou null. */
  distanceM: number | null
}>()

const emit = defineEmits<{
  (e: 'confirm'): void
  (e: 'cancel'): void
}>()

/** « à 12,3 km » quand la distance est connue. */
const distanceLabel = computed(() =>
  props.distanceM === null ? '' : ` à ${formatDistance(props.distanceM)}`,
)

function onUpdate(value: boolean) {
  if (!value) emit('cancel')
}
</script>
