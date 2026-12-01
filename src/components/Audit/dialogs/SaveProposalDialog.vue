<template>
  <v-dialog
    :model-value="modelValue"
    max-width="480"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-check-circle" color="success" />
        <span>Audit terminé</span>
      </v-card-title>
      <v-card-text>
        <p>
          Les <b>{{ treatedCount }}</b> anomalie(s) détectées ont toutes été
          traitées.
        </p>
        <p class="mt-2">
          Le fichier GPX corrigé n'a pas encore été créé. Voulez-vous
          l'appliquer maintenant ? L'original reste conservé en
          <code>.gpx.orig</code>.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-btn variant="text" prepend-icon="mdi-clock-outline" @click="emit('later')">
          Plus tard
        </v-btn>
        <v-spacer />
        <v-btn color="success" prepend-icon="mdi-lock-check" @click="emit('apply')">
          Appliquer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Proposition de sauvegarde dès que toutes les anomalies sont traitées.
 *
 * Le dialogue est purement présentationnel : la vue décide quand l'ouvrir (fin
 * du traitement, ou reprise d'une archive `needs_review` entièrement traitée).
 * « Appliquer » déclenche la réécriture — le dialogue tient lieu de confirmation,
 * sauf quand une édition 3D existe : la confirmation d'application prend alors
 * le relais pour annoncer sa perte. « Plus tard » laisse le bouton « Appliquer »
 * de la toolbar disponible.
 */
defineProps<{
  modelValue: boolean
  /** Anomalies traitées (corrigées ou marquées faux positif). */
  treatedCount: number
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  later: []
  apply: []
}>()
</script>
