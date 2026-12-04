<template>
  <v-dialog
    :model-value="modelValue"
    max-width="480"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title>Supprimer la trace alternative ?</v-card-title>
      <v-card-text>
        <p>
          La dernière modification de la trace alternative va être supprimée.
        </p>
        <p v-if="published">
          Le GPX alternatif et ses analyses (communes, montées, tunnels,
          multiride) seront supprimés avec elle.
        </p>
        <p v-else>
          Aucun GPX alternatif n'est publié : l'état de travail sera supprimé.
        </p>
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" @click="emit('cancel')">Annuler</v-btn>
        <v-btn color="error" variant="flat" @click="emit('confirm')">
          Supprimer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
defineProps<{
  modelValue: boolean
  published: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
}>()
</script>
