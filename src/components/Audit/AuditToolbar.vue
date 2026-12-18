<template>
  <v-app-bar density="compact" color="surface" elevation="1">

    <v-app-bar-title>
      <v-icon icon="mdi-map-marker-path" class="mr-2" />
      Audit GPX — {{ traceName }}
    </v-app-bar-title>

    <template #append>
      <!-- Consultation : audit appliqué et édition 3D au-dessus du seuil. La
           seule action proposée est le déverrouillage, dans le pied de la
           liste. L'application des corrections, elle, est portée par le
           dialogue de proposition et la confirmation de sortie. -->
      <v-chip
        v-if="consultation"
        color="info"
        variant="tonal"
        prepend-icon="mdi-eye-outline"
        :title="consultationTitle"
      >
        Consultation
      </v-chip>

      <v-btn
        icon="mdi-cog-outline"
        variant="text"
        :color="appStore.isSettingsDrawerOpen ? 'primary' : ''"
        :title="
          appStore.isSettingsDrawerOpen
            ? 'Fermer les paramètres'
            : 'Paramètres de la vue Audit'
        "
        @click="emit('open-settings')"
      />
      <v-btn
        icon="mdi-location-exit"
        variant="text"
        title="Retour à l'accueil"
        @click="emit('back')"
      />

    </template>
  </v-app-bar>
</template>

<script setup lang="ts">
/**
 * Barre supérieure de la vue Audit : retour, titre, chip **Consultation** (audit
 * appliqué verrouillé par l'édition 3D) et panneau Paramètres (flip-flop).
 *
 * L'action d'écriture du GPX ne vit plus dans la barre : elle est proposée par
 * `SaveProposalDialog` dès que tout est traité, et reprise par la confirmation
 * de sortie quand un travail reste à appliquer.
 */
import { computed } from 'vue'
import { useAppStore } from '../../stores/app'

const props = defineProps<{
  traceName: string
  /** Audit validé affiché en lecture seule (édition 3D au-dessus du seuil). */
  consultation: boolean
  /** Horodatage ISO de la dernière écriture de l'archive, si connue. */
  archivedAt?: string | null
}>()

const emit = defineEmits<{
  back: []
  'open-settings': []
}>()

const appStore = useAppStore()

/** Info-bulle du chip : date d'archivage de l'audit consulté. */
const consultationTitle = computed(() => {
  const date = props.archivedAt ? new Date(props.archivedAt) : null
  if (!date || Number.isNaN(date.getTime())) {
    return 'Audit appliqué — corrections en lecture seule'
  }
  return `Audit appliqué le ${date.toLocaleString('fr-FR')} — corrections en lecture seule`
})
</script>
