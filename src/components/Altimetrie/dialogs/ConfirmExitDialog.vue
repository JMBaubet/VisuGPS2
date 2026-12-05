<template>
  <v-dialog
    :model-value="modelValue"
    max-width="560"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-alert" color="warning" />
        <span>Quitter l'altimétrie ?</span>
      </v-card-title>

      <v-card-text>
        <p>Du travail n'a pas été sauvegardé :</p>
        <ul class="exit-work">
          <li v-if="climbSummary">{{ climbSummary }}</li>
          <li v-if="tunnelSummary">{{ tunnelSummary }}</li>
        </ul>
        <p class="mt-2">
          « Sauvegarder et quitter » enregistre et valide les analyses
          concernées. Une création en cours sera abandonnée.
        </p>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" :disabled="saving" @click="emit('cancel')">
          Rester
        </v-btn>
        <v-spacer />
        <v-btn
          variant="text"
          color="warning"
          :disabled="saving"
          @click="emit('confirm')"
        >
          Quitter sans sauvegarder
        </v-btn>
        <v-btn
          color="success"
          variant="flat"
          :loading="saving"
          @click="emit('save')"
        >
          Sauvegarder et quitter
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation de sortie de la vue Altimétrie.
 *
 * La vue résume par onglet le travail réellement non enregistré : modifications
 * de bornes, de liste ou créations en cours. Les marqueurs d'examen, eux, sont
 * enregistrés à chaque bascule et ne déclenchent plus cette confirmation.
 * Trois issues : rester, quitter sans sauvegarder, ou enregistrer les analyses
 * concernées puis quitter.
 */
defineProps<{
  modelValue: boolean
  /** Travail en attente sur l'onglet Montées, ou `null`. */
  climbSummary: string | null
  /** Travail en attente sur l'onglet Tunnels, ou `null`. */
  tunnelSummary: string | null
  /** Enregistrement de sortie en cours. */
  saving?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
  save: []
}>()
</script>

<style scoped>
.exit-work {
  margin: 8px 0 0 18px;
  font-size: 0.85rem;
}

.exit-work li + li {
  margin-top: 4px;
}
</style>
