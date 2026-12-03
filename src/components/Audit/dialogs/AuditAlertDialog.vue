<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-alert-circle" color="error" />
        <span>{{ title }}</span>
      </v-card-title>
      <v-card-text>
        {{ message }}
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn
          color="primary"
          variant="flat"
          @click="emit('update:modelValue', false)"
        >
          Fermer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Fenêtre modale des alertes de la vue Audit.
 *
 * Porte les refus bloquants — correction imbriquée, portion recouvrant une
 * anomalie encore à traiter, échec d'application d'un traitement ou d'une
 * édition — à la place des notifications discrètes. Le contenu est piloté par
 * l'état `alertTitle` / `alertMessage` du store Audit, ouvert par `showAlert`.
 */
defineProps<{
  modelValue: boolean
  /** Titre de l'alerte (contexte de l'action refusée). */
  title: string
  /** Message détaillé du refus. */
  message: string
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
}>()
</script>
