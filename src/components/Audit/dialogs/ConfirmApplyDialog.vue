<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-content-save-check" color="success" />
        <span>Appliquer les corrections ?</span>
      </v-card-title>
      <v-card-text>
        <p>
          Le GPX va être <b>réécrit</b> avec les corrections appliquées.
          L'original sera sauvegardé en <code>.gpx.orig</code> (une seule fois,
          jamais écrasé).
        </p>
        <p class="mt-2">
          Cette action est <b>irréversible</b>. La trace sera ensuite marquée
          comme auditée et prête pour l'édition caméra. La vue reste ouverte :
          vous pourrez encore déporter le départ ou l'arrivée, ou modifier une
          portion.
        </p>
        <p v-if="pct > 0" class="mt-2 text-warning">
          L'édition 3D en cours (<b>{{ pct }} %</b>) sera perdue : le GPX réécrit
          invalide les keyframes, qui seront supprimées.
        </p>
        <p v-if="hasAlternative" class="mt-2 text-warning">
          La trace alternative et ses analyses (communes, montées, tunnels,
          multiride) seront supprimées.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-btn variant="text" @click="emit('cancel')">Annuler</v-btn>
        <v-spacer />
        <v-btn color="success" variant="flat" @click="emit('confirm')">
          Appliquer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation avant réécriture du GPX — point de non-retour de l'audit
 * (décision 8 : la validation est ferme et non annulable).
 *
 * `editionRatio` porte l'avancement de l'édition caméra (0..1) quand la vue en
 * connaît un : la réécriture invalide alors les keyframes, et la perte est
 * annoncée avant de confirmer.
 */
import { computed } from 'vue'

const props = withDefaults(
  defineProps<{
    modelValue: boolean
    /** Taux de segments verrouillés dans l'édition 3D (0..1). */
    editionRatio?: number
    /** Une trace alternative sera supprimée par la réécriture du GPX. */
    hasAlternative?: boolean
  }>(),
  { editionRatio: 0, hasAlternative: false },
)

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
}>()

/** Pourcentage arrondi de l'édition 3D qui sera perdue. */
const pct = computed(() =>
  Math.round(Math.min(1, Math.max(0, props.editionRatio ?? 0)) * 100),
)
</script>
