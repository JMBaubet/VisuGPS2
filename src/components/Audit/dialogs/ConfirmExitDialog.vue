<template>
  <v-dialog
    :model-value="modelValue"
    max-width="480"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-alert" color="warning" />
        <span>
          {{
            pendingCount > 0
              ? 'Anomalies en cours de traitement'
              : 'Fichier GPX corrigé non créé'
          }}
        </span>
      </v-card-title>
      <v-card-text>
        <p class="mb-2">
          Vos modifications sont archivées.</p>
          <p><i>Elles seront restituées à la
          prochaine ouverture de la vue.
        </i></p>
        <p v-if="pendingCount > 0">
          <b>{{ pendingCount }}</b> anomalie(s) restent à traiter : le fichier
          GPX ne pourra pas être créé tant qu'elles n'auront pas toutes été
          corrigées ou marquées faux positif.
        </p>
        
        <template v-else>
          <p class="mb-1">
            Les <b>{{ treatedCount }}</b> anomalie(s) détectées ont toutes été
            traitées.
          </p>
          <p class="text-warning mb-1">
            Cependant, le fichier GPX corrigé n'a pas été créé :
          </p>
          <p class="ml-4 mb-1">- Cliquez sur « Sauvegarder » pour le créer</p>
        </template>
      </v-card-text>
      <v-card-actions>
        <v-btn variant="text" prepend-icon="mdi-close" @click="emit('cancel')">
          Fermer
        </v-btn>
        <v-spacer />
        <v-btn
          variant="text"
          color="info"
          prepend-icon="mdi-check-circle"
          @click="emit('confirm')"
        >
          Quitter
        </v-btn>
        <v-btn
          v-if="pendingCount === 0"
          color="success"
          variant="flat"
          prepend-icon="mdi-lock-check"
          @click="emit('apply')"
        >
          Sauvegarder
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation avant de quitter la vue Audit avec un travail en cours.
 *
 * Le composant est purement présentationnel : la décision de l'ouvrir
 * appartient à `Audit.vue` (`onBeforeRouteLeave`), qui ne l'ouvre jamais en
 * consultation. Deux messages selon l'état du travail :
 * - des anomalies restent à traiter → le fichier GPX ne peut pas être créé ;
 * - toutes sont traitées mais le GPX n'a pas été créé (bouton « Appliquer »
 *   oublié).
 *
 * Dans les deux cas le travail est **archivé** au fil des traitements : quitter
 * ne perd rien.
 */
defineProps<{
  modelValue: boolean
  /** Anomalies restant à traiter. */
  pendingCount: number
  /** Anomalies traitées (corrigées ou marquées faux positif). */
  treatedCount: number
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
  /** Créer le GPX (toutes les anomalies étant traitées). */
  apply: []
}>()
</script>
