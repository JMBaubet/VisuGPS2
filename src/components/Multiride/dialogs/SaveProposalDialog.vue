<template>
  <v-dialog
    :model-value="modelValue"
    max-width="500"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-check-circle" color="success" />
        <span>Sauvegarder les passages multiples ?</span>
      </v-card-title>
      <v-card-text>
        <p v-if="pendingCount > 0">
          <b>{{ pendingCount }}</b> segment(s) sur <b>{{ segmentCount }}</b>
          restent à examiner.
        </p>
        <p v-else>
          Les <b>{{ segmentCount }}</b> segment(s) détectés ont tous été
          examinés.
        </p>
        <p class="mt-2">
          La validation enregistre la détection, lève la barrière de l'édition
          caméra et ramène à l'accueil. Voulez-vous valider maintenant ?
        </p>
        <p v-if="context === 'exit'" class="mt-2 text-medium-emphasis">
          Sans validation, la détection et ses ajustements restent archivés et
          seront restitués à la prochaine ouverture.
        </p>
      </v-card-text>
      <v-card-actions>
        <template v-if="context === 'exit'">
          <v-btn variant="text" prepend-icon="mdi-close" @click="emit('stay')">
            Rester
          </v-btn>
          <v-spacer />
          <v-btn
            variant="text"
            color="info"
            prepend-icon="mdi-check-circle"
            @click="emit('later')"
          >
            Quitter
          </v-btn>
          <v-btn
            color="success"
            variant="flat"
            prepend-icon="mdi-lock-check"
            @click="emit('validate')"
          >
            Sauvegarder
          </v-btn>
        </template>
        <template v-else>
          <v-spacer />
          <v-btn variant="text" @click="emit('later')">Plus tard</v-btn>
          <v-btn
            color="success"
            variant="flat"
            prepend-icon="mdi-lock-check"
            @click="emit('validate')"
          >
            Sauvegarder
          </v-btn>
        </template>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Proposition de sauvegarde quand la détection n'est pas validée.
 *
 * Le dialogue est purement présentationnel : la vue décide quand l'ouvrir —
 * dernier segment examiné, reprise d'une détection déjà entièrement examinée,
 * ou sortie de la vue sans validation. Les boutons reprennent le schéma de la
 * confirmation de sortie : secondaire en texte, action principale pleine avec
 * la couleur et l'icône de l'action de sauvegarde.
 *
 * `context` distingue la proposition de fin d'examen de la sortie de la vue :
 * en sortie, la modale propose **Rester** (refermer et garder la vue ouverte
 * sans rien enregistrer), **Quitter** (sortir sans valider, la détection
 * restant archivée) et **Sauvegarder** (valider puis sortir). En fin d'examen,
 * « Plus tard » referme simplement la modale.
 */
withDefaults(
  defineProps<{
    modelValue: boolean
    /** Segments détectés. */
    segmentCount: number
    /** Segments encore à examiner (0 : tout est examiné). */
    pendingCount?: number
    /** Origine de la proposition. */
    context?: 'complete' | 'exit'
  }>(),
  { pendingCount: 0, context: 'complete' },
)

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  later: []
  stay: []
  validate: []
}>()
</script>
