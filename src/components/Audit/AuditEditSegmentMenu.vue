<template>
  <v-card class="audit-segment-menu" variant="elevated" elevation="8">
    <div class="audit-segment-menu__header">
      <span class="text-subtitle-2">Segment édité</span>
      <v-spacer />
      <v-btn
        icon="mdi-close"
        size="small"
        variant="text"
        title="Fermer"
        @click="close"
      />
    </div>

    <v-card-text>
      <template v-if="segment">
        <p class="text-caption text-medium-emphasis mb-3">
          Le profil relance le calcul de ce seul segment ; « Manuel » le
          remplace par une ligne droite entre ses deux extrémités.
        </p>

        <v-btn
          block
          variant="tonal"
          :color="AUDIT_COLORS.routeCar"
          prepend-icon="mdi-car"
          :disabled="busy || currentProfile === 'car'"
          class="mb-1"
          @click="apply('car')"
        >
          Voiture{{ currentProfile === 'car' ? ' (actuel)' : '' }}
        </v-btn>
        <v-btn
          block
          variant="tonal"
          :color="AUDIT_COLORS.routeBike"
          prepend-icon="mdi-bike"
          :disabled="busy || currentProfile === 'bike'"
          class="mb-1"
          @click="apply('bike')"
        >
          Vélo de route{{ currentProfile === 'bike' ? ' (actuel)' : '' }}
        </v-btn>
        <v-btn
          block
          variant="tonal"
          color="#7E57C2"
          prepend-icon="mdi-pencil"
          :disabled="busy || currentProfile === 'manual'"
          @click="apply('manual')"
        >
          Manuel{{ currentProfile === 'manual' ? ' (actuel)' : '' }}
        </v-btn>

        <template v-if="currentProfile === 'manual'">
          <p class="text-caption text-medium-emphasis mt-3 mb-2">
            Glissez les points médians sur la carte pour ajouter des sommets :
            chaque dépôt scinde le segment et fait apparaître de nouveaux
            points médians. « Valider le tracé » conserve la ligne brisée ;
            Voiture ou Vélo reprend le routage entre les extrémités et oublie
            les sommets.
          </p>
          <v-btn
            block
            variant="text"
            prepend-icon="mdi-check"
            @click="close"
          >
            Valider le tracé manuel
          </v-btn>
        </template>

        <div v-if="busy" class="d-flex align-center ga-2 mt-3">
          <v-progress-circular indeterminate size="18" width="2" color="primary" />
          <span class="text-caption">Recalcul du segment…</span>
        </div>
        <p v-else-if="error" class="text-caption text-error mt-3 mb-0">
          {{ error }}
        </p>
      </template>

      <p v-else class="text-caption text-error mb-0">
        Ce segment n'est plus éditable : la trace a changé depuis sa création.
      </p>
    </v-card-text>
  </v-card>
</template>

<script setup lang="ts">
/**
 * Menu d'un segment d'édition sélectionné sur la carte.
 *
 * Choisir Voiture ou Vélo relance OpenRouteService sur ce seul segment ;
 * « Manuel » le remplace par une ligne droite. La commande `audit_reroute_segment`
 * met à jour les points internes, le profil et le compteur de ré-routages ;
 * l'édition est archivée.
 */
import { computed, onUnmounted, ref } from 'vue'
import { useAuditStore, type EditProfile } from '../../stores/audit'
import { useUiStore } from '../../stores/ui'
import { useAuditOrs } from '../../composables/useAuditOrs'
import { AUDIT_COLORS } from './auditMapLayers'

const auditStore = useAuditStore()
const ui = useUiStore()
const ors = useAuditOrs()

const busy = ref(false)
const error = ref<string | null>(null)

const selection = computed(() => auditStore.selectedEditSegment)

const edit = computed(() =>
  selection.value
    ? auditStore.edits.find((item) => item.id === selection.value?.editId) ?? null
    : null,
)

const segment = computed(() => {
  const current = edit.value
  const index = selection.value?.segmentIndex
  if (!current || index === undefined) return null
  return current.segments[index] ?? null
})

const start = computed(() => {
  const current = segment.value
  if (!current) return null
  return auditStore.working.find((point) => point.id === current.startId) ?? null
})

const end = computed(() => {
  const current = segment.value
  if (!current) return null
  return auditStore.working.find((point) => point.id === current.endId) ?? null
})

const currentProfile = computed<EditProfile | null>(() => segment.value?.profile ?? null)

/** Ferme le menu et abandonne la sélection du segment. */
function close(): void {
  auditStore.selectEditSegment(null)
}

/** Applique un profil au segment sélectionné. */
async function apply(target: EditProfile): Promise<void> {
  const picked = selection.value
  const segmentValue = segment.value
  const from = start.value
  const to = end.value
  if (!picked || !segmentValue || !from || !to) return
  error.value = null
  busy.value = true
  try {
    if (target === 'manual') {
      await auditStore.rerouteSegment(
        picked.editId,
        picked.segmentIndex,
        'manual',
        [],
      )
    } else {
      const result = await ors.requestRoutes(
        { lat: from.lat, lon: from.lon },
        { lat: to.lat, lon: to.lon },
      )
      const route = target === 'bike' ? result?.bike : result?.car
      if (!route || route.coords.length < 2) {
        error.value =
          target === 'bike'
            ? 'Aucun itinéraire vélo trouvé pour ce segment.'
            : 'Aucun itinéraire voiture trouvé pour ce segment.'
        return
      }
      await auditStore.rerouteSegment(
        picked.editId,
        picked.segmentIndex,
        target,
        route.coords.slice(1, -1),
      )
    }
    ui.showSuccess('Segment mis à jour.')
  } catch (err) {
    error.value = typeof err === 'string' ? err : 'Ré-routage refusé.'
  } finally {
    busy.value = false
  }
}

onUnmounted(() => {
  ors.cancel()
})
</script>

<style scoped>
.audit-segment-menu {
  position: absolute;
  top: 16px;
  left: 16px;
  width: 300px;
  z-index: 10;
}

.audit-segment-menu__header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 12px 4px;
}
</style>
