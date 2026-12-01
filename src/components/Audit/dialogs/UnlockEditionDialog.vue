<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-lock-open-variant-outline" color="warning" />
        <span>Déverrouiller l'audit ?</span>
      </v-card-title>
      <v-card-text>
        <p>
          Cet audit a déjà été appliqué. L'édition 3D de cette trace est
          réalisée à <b>{{ pct }} %</b> (segments verrouillés).
        </p>
        <p class="mt-2">
          Déverrouiller permet de corriger la trace — déporter le départ ou
          l'arrivée, modifier une portion — puis de réappliquer le GPX.
        </p>
        <p class="mt-2 text-warning">
          <b>L'édition 3D sera perdue :</b> la réécriture du GPX invalide les
          keyframes, qui seront supprimées. L'édition devra être refaite sur la
          trace corrigée.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-btn variant="text" prepend-icon="mdi-close" @click="emit('cancel')">
          Fermer
        </v-btn>
        <v-spacer />
        <v-btn
          color="warning"
          prepend-icon="mdi-lock-open-variant-outline"
          @click="emit('confirm')"
        >
          Déverrouiller
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation avant de lever le verrou d'un audit appliqué.
 *
 * Le verrou protège une édition caméra déjà réalisée : sa levée accepte la
 * perte des keyframes à la réapplication du GPX. `ratio` porte l'avancement
 * mesuré (0..1) au moment de l'ouverture de la vue.
 */
import { computed } from 'vue'

const props = defineProps<{
  modelValue: boolean
  /** Taux de segments verrouillés dans l'édition 3D (0..1). */
  ratio: number
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
}>()

const pct = computed(() =>
  Math.round(Math.min(1, Math.max(0, props.ratio)) * 100),
)
</script>
