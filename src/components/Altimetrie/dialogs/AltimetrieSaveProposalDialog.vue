<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-check-circle" color="success" />
        <span>Sauvegarder l'analyse ?</span>
      </v-card-title>

      <v-card-text>
        <p>
          <template v-if="mode === 'climbs'">
            Les <b>{{ count }}</b> montées sont toutes examinées.
          </template>
          <template v-else>
            Les <b>{{ count }}</b> tunnels sont tous examinés.
          </template>
        </p>
        <p class="mt-2">
          <template v-if="mode === 'climbs'">
            L'analyse n'est pas encore validée : l'enregistrement pose la
            validation et fige les bornes examinées.
          </template>
          <template v-else>
            La validation globale de l'analyse n'est pas encore posée :
            l'enregistrement la pose sur ce fichier.
          </template>
        </p>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" @click="emit('later')">Plus tard</v-btn>
        <v-spacer />
        <v-btn color="success" variant="flat" @click="emit('save')">
          Sauvegarder
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Proposition d'enregistrement quand tous les éléments d'un onglet sont
 * examinés.
 *
 * Même mécanisme que la proposition de sauvegarde de la vue Audit : « Plus
 * tard » laisse le travail en l'état et ne réarme la proposition qu'après une
 * nouvelle transition vers l'achèvement. Pour les tunnels, les marqueurs sont
 * déjà écrits ; « Sauvegarder » pose la validation globale de l'analyse.
 */
defineProps<{
  modelValue: boolean
  /** Onglet concerné. */
  mode: 'climbs' | 'tunnels'
  /** Nombre d'éléments examinés (égal au total). */
  count: number
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  later: []
  save: []
}>()
</script>
