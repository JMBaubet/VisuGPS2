<template>
  <v-card class="audit-edit-panel" variant="elevated" elevation="8">
    <div class="audit-edit-panel__header">
      <span class="text-subtitle-2">{{ title }}</span>
      <v-spacer />
      <v-btn
        icon="mdi-close"
        size="small"
        variant="text"
        title="Annuler la création"
        @click="cancel"
      />
    </div>

    <v-card-text>
      <p class="text-body-2 mb-3">{{ auditStore.editorMessage }}</p>

      <div class="d-flex align-center justify-space-between mb-3">
        <span class="text-caption text-medium-emphasis">Prochain segment</span>
        <v-btn-toggle
          v-model="profile"
          mandatory
          density="compact"
          variant="text"
          divided
        >
          <v-btn
            value="car"
            icon="mdi-car"
            size="small"
            :color="AUDIT_COLORS.routeCar"
            title="Routage voiture"
          />
          <v-btn
            value="bike"
            icon="mdi-bike"
            size="small"
            :color="AUDIT_COLORS.routeBike"
            title="Routage vélo de route"
          />
          <v-btn
            value="manual"
            icon="mdi-pencil"
            size="small"
            color="#7E57C2"
            title="Tracé manuel (segments droits, sans routage)"
          />
        </v-btn-toggle>
      </div>

      <div class="d-flex align-center ga-2 mb-2">
        <template v-if="routing">
          <v-progress-circular indeterminate size="18" width="2" color="primary" />
          <span class="text-caption">Calcul du segment…</span>
        </template>
        <span v-else class="text-caption text-medium-emphasis">
          {{ readyCount }}/{{ segmentCount }} segment(s) prêt(s)
        </span>
      </div>

      <v-alert
        v-if="errorEntry"
        density="compact"
        variant="tonal"
        type="error"
        class="mb-3"
      >
        <div class="text-caption mb-1">{{ errorEntry.message }}</div>
        <v-btn
          size="small"
          variant="text"
          prepend-icon="mdi-pencil"
          class="px-0"
          @click="forceManual(errorEntry.index)"
        >
          Tracer ce segment manuellement
        </v-btn>
      </v-alert>

      <v-btn
        block
        variant="text"
        prepend-icon="mdi-undo"
        :disabled="!canRemove"
        @click="removeLast"
      >
        Retirer le dernier point
      </v-btn>
      <v-btn
        v-if="auditStore.editorMode === 'portion'"
        block
        variant="text"
        color="error"
        prepend-icon="mdi-delete-outline"
        :disabled="!canDeletePortion"
        @click="deletePortion"
      >
        Supprimer la portion
      </v-btn>
      <v-btn block variant="text" prepend-icon="mdi-close" @click="cancel">
        Annuler
      </v-btn>
      <v-btn
        block
        color="primary"
        prepend-icon="mdi-check"
        :disabled="!canFinish"
        :loading="applying"
        @click="finish"
      >
        Terminer
      </v-btn>

      <p class="text-caption text-medium-emphasis mt-3 mb-0">
        Échap annule la création à tout moment.
      </p>
    </v-card-text>
  </v-card>
</template>

<script setup lang="ts">
/**
 * Panneau de l'éditeur de trace : consignes, profil du prochain segment,
 * état des calculs et validation.
 *
 * Le panneau porte les requêtes OpenRouteService : chaque segment ajouté est
 * routé un par un (jamais deux requêtes en vol), et un échec propose de tracer
 * le segment manuellement. « Terminer » construit la charge utile et l'applique
 * par `applyEdit` ; Échap (écoute globale de la carte) annule.
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useAuditStore, type EditProfile } from '../../stores/audit'
import { useUiStore } from '../../stores/ui'
import { useAuditOrs } from '../../composables/useAuditOrs'
import { AUDIT_COLORS } from './auditMapLayers'
import {
  buildEndEditPayload,
  buildPortionDeletePayload,
  buildPortionEditPayload,
  buildStartEditPayload,
} from '../../utils/auditEdit'

const auditStore = useAuditStore()
const ui = useUiStore()
const ors = useAuditOrs()

/** Calcul d'un segment en cours (le panneau attend son résultat). */
const resolving = ref(false)
/** Application de l'édition en cours. */
const applying = ref(false)

const title = computed(() =>
  auditStore.editorMode === 'start'
    ? 'Déporter le Départ'
    : auditStore.editorMode === 'end'
      ? 'Déporter l\'Arrivée'
      : 'Modifier la portion',
)

/** Profil du prochain segment (sélecteur lié au store). */
const profile = computed<EditProfile>({
  get: () => auditStore.editorNextProfile,
  set: (value) => auditStore.setEditorProfile(value),
})

const segmentCount = computed(() => auditStore.editorProfiles.length)
const readyCount = computed(
  () => auditStore.editorStatus.filter((status) => status === 'ready').length,
)
const routing = computed(
  () =>
    auditStore.editorStatus.includes('pending') ||
    auditStore.editorStatus.includes('idle'),
)

/** Premier segment en échec, avec son message. */
const errorEntry = computed<{ index: number; message: string } | null>(() => {
  const index = auditStore.editorStatus.findIndex(
    (status) => status === 'error',
  )
  if (index < 0) return null
  return {
    index,
    message:
      auditStore.editorErrors[index] ??
      'Aucun itinéraire trouvé pour ce segment.',
  }
})

/** Portion refermée : le dernier nœud est la borne de fin sur la trace. */
const portionClosed = computed(() => {
  if (auditStore.editorMode !== 'portion') return false
  const nodes = auditStore.editorNodes
  const last = nodes[nodes.length - 1]
  return nodes.length > 1 && Boolean(last) && last.anchorId !== null
})

/** Le chemin est complet et tous les segments sont calculés. */
const canFinish = computed(() => {
  if (auditStore.editorMode === 'portion' && !portionClosed.value) return false
  return (
    auditStore.editorNodes.length >= 2 &&
    segmentCount.value > 0 &&
    auditStore.editorStatus.every((status) => status === 'ready')
  )
})

const canRemove = computed(() => {
  if (routing.value) return false
  const nodes = auditStore.editorNodes
  if (auditStore.editorMode !== 'portion') return nodes.length > 1
  const last = nodes[nodes.length - 1]
  const closed = nodes.length > 1 && Boolean(last) && last.anchorId !== null
  return closed ? nodes.length > 2 : nodes.length > 1
})

/** Charge utile de la suppression de portion, quand elle est possible. */
const portionDeletion = computed(() =>
  auditStore.editorMode === 'portion'
    ? buildPortionDeletePayload(auditStore.editorNodes, auditStore.working)
    : null,
)

const canDeletePortion = computed(
  () => portionDeletion.value !== null && !routing.value && !applying.value,
)

/**
 * Calcule les segments en attente, un par un. Les clics sont bloqués tant
 * qu'une requête est en vol (carte), ce qui interdit toute course d'index.
 */
async function resolveSegments(): Promise<void> {
  if (resolving.value) return
  resolving.value = true
  try {
    while (auditStore.editorMode) {
      const index = auditStore.editorStatus.findIndex(
        (status) => status === 'idle',
      )
      if (index < 0) break
      const from = auditStore.editorNodes[index]
      const to = auditStore.editorNodes[index + 1]
      if (!from || !to) break
      const segmentProfile = auditStore.editorProfiles[index]

      auditStore.setEditorSegment(index, 'pending', [], null)

      if (segmentProfile === 'manual') {
        auditStore.setEditorSegment(index, 'ready', [], null)
        continue
      }

      // Aimantation explicite des extrémités libres sur la voirie, avant le
      // calcul : le point saute sur la route dès que le service répond.
      const orsProfile =
        segmentProfile === 'bike' ? 'cycling-road' : 'driving-car'
      let fromPoint = { lat: from.lat, lon: from.lon }
      let toPoint = { lat: to.lat, lon: to.lon }
      if (from.anchorId === null) {
        const snapped = await ors.snapPoint(orsProfile, fromPoint)
        if (!auditStore.editorMode) return
        if (snapped) {
          fromPoint = snapped
          auditStore.snapEditorNode(index, snapped)
        }
      }
      if (to.anchorId === null) {
        const snapped = await ors.snapPoint(orsProfile, toPoint)
        if (!auditStore.editorMode) return
        if (snapped) {
          toPoint = snapped
          auditStore.snapEditorNode(index + 1, snapped)
        }
      }

      const result = await ors.requestRoutes(fromPoint, toPoint)
      // Édition annulée pendant le calcul : le résultat est sans objet.
      if (!auditStore.editorMode) return
      if (index >= auditStore.editorStatus.length) continue

      const route = segmentProfile === 'bike' ? result?.bike : result?.car
      if (!route || route.coords.length < 2) {
        auditStore.setEditorSegment(
          index,
          'error',
          [],
          segmentProfile === 'bike'
            ? 'Aucun itinéraire vélo trouvé pour ce segment.'
            : 'Aucun itinéraire voiture trouvé pour ce segment.',
        )
        break
      }
      // ORS accroche les extrémités au réseau routier : ce sont ces
      // coordonnées qui remplacent les clics libres (aimantation).
      auditStore.snapEditorNode(index, route.coords[0])
      auditStore.snapEditorNode(index + 1, route.coords[route.coords.length - 1])
      auditStore.setEditorSegment(
        index,
        'ready',
        route.coords.slice(1, -1),
        null,
      )
    }
  } finally {
    resolving.value = false
  }
}

watch(
  () => auditStore.editorStatus,
  () => {
    void resolveSegments()
  },
  { deep: true },
)

onMounted(() => {
  void resolveSegments()
})

onUnmounted(() => {
  ors.cancel()
})

/** Retire le dernier point libre du chemin. */
function removeLast(): void {
  auditStore.editorRemoveLast()
}

/** Force le segment en échec en tracé manuel. */
function forceManual(index: number): void {
  auditStore.editorForceManual(index)
}

/** Ferme l'éditeur sans appliquer. */
function cancel(): void {
  auditStore.cancelEdit()
}

/** Supprime la portion comprise entre les deux bornes. */
async function deletePortion(): Promise<void> {
  const payload = portionDeletion.value
  if (!payload) return
  applying.value = true
  try {
    await auditStore.applyEdit(payload)
    ui.showSuccess('Portion supprimée de la trace.')
    auditStore.cancelEdit()
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Suppression refusée.'
    auditStore.showAlert('Suppression refusée', message)
  } finally {
    applying.value = false
  }
}

/** Applique l'édition construite et ferme l'éditeur. */
async function finish(): Promise<void> {
  const mode = auditStore.editorMode
  if (!mode) return
  const build =
    mode === 'start'
      ? buildStartEditPayload
      : mode === 'end'
        ? buildEndEditPayload
        : buildPortionEditPayload
  const payload = build(
    auditStore.editorNodes,
    auditStore.editorProfiles,
    auditStore.editorCoords,
    auditStore.working,
  )
  if (!payload) {
    auditStore.showAlert(
      'Modification impossible',
      'Chemin incomplet : posez au moins un point de passage.',
    )
    return
  }
  applying.value = true
  try {
    await auditStore.applyEdit(payload)
    ui.showSuccess('Modification appliquée à la trace.')
    auditStore.cancelEdit()
  } catch (error) {
    const message =
      typeof error === 'string' ? error : 'Modification refusée.'
    auditStore.showAlert('Modification refusée', message)
  } finally {
    applying.value = false
  }
}
</script>

<style scoped>
.audit-edit-panel {
  position: absolute;
  top: 16px;
  left: 16px;
  width: 320px;
  z-index: 10;
}

.audit-edit-panel__header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 12px 4px;
}
</style>
