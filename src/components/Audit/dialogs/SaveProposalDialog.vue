<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-check-circle" color="success" />
        <span>Sauvegarder l'audit ?</span>
      </v-card-title>
      <v-card-text>
        <p>
          Les <b>{{ treatedCount }}</b> anomalie(s) détectées sont toutes
          traitées.
        </p>
        <p class="mt-2">
          Le fichier GPX corrigé n'est pas à jour : voulez-vous l'écrire
          maintenant ? L'original reste conservé en <code>.gpx.orig</code>.
        </p>
        <p v-if="hasAlternative" class="mt-2 text-warning">
          La trace alternative et ses analyses (communes, montées, tunnels,
          multiride) seront supprimées.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-btn variant="text" @click="emit('later')">
          Plus tard
        </v-btn>
        <v-spacer />
        <v-btn color="success" variant="flat" @click="emit('apply')">
          Appliquer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Proposition de sauvegarde quand le GPX n'est pas à jour.
 *
 * Le dialogue est purement présentationnel : la vue décide quand l'ouvrir —
 * dernière anomalie traitée, reprise d'une archive `needs_review` entièrement
 * traitée, ou nouvelle modification après une application (déport, portion,
 * correction). « Appliquer » déclenche la réécriture — le dialogue tient lieu de
 * confirmation, sauf quand une édition 3D existe : la confirmation
 * d'application prend alors le relais pour annoncer sa perte. « Plus tard »
 * laisse le travail archivé et l'application accessible par la sortie.
 */
defineProps<{
  modelValue: boolean
  /** Anomalies traitées (corrigées ou marquées faux positif). */
  treatedCount: number
  /** Une trace alternative sera supprimée par la réécriture du GPX. */
  hasAlternative?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  later: []
  apply: []
}>()
</script>
