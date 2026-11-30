<template>
  <v-navigation-drawer permanent width="360" class="py-1">
    <div class="audit-findings">
      <div class="audit-findings-list">
        <v-list v-if="findings.length > 0"  nav>
          <v-list-item
            v-for="(f, index) in findings"
            :key="f.id"
            :active="f.id === selectedId"
            class="audit-finding"
            :class="{ 'audit-finding--selected': f.id === selectedId }"
            @click="emit('select', f.id)"
          >
            <!-- En-tête : numéro, type d'anomalie, puis les icônes du
                 traitement appliqué (check = traitée). -->
            <div class="audit-finding__header">
              <span class="audit-finding__index">{{ index + 1 }}</span>
              <v-icon
                :icon="f.kind === 'rp' ? 'mdi-rotate-360' : 'mdi-swap-horizontal'"
                :color="kindColor(f)"
                size="18"
                :title="f.kind === 'rp' ? 'Boucle de giratoire' : 'Aller-retour'"
              />
              <v-spacer />
              <v-icon
                v-if="f.status !== 'pending'"
                icon="mdi-check-circle"
                size="18"
                color="success"
                title="Anomalie traitée"
              />
              <v-icon
                v-if="f.status === 'fp'"
                icon="mdi-map-marker-path"
                size="18"
                color="#9E9E9E"
                title="Faux positif"
              />
              <v-icon
                v-if="f.correction === 'route-car'"
                icon="mdi-car"
                size="18"
                :color="AUDIT_COLORS.routeCar"
                title="Routage voiture"
              />
              <v-icon
                v-else-if="f.correction === 'route-bike'"
                icon="mdi-bike"
                size="18"
                :color="AUDIT_COLORS.routeBike"
                title="Routage vélo"
              />
              <v-icon
                v-if="f.correction === 'delete'"
                icon="mdi-vector-square-remove"
                size="18"
                title="Points supprimés"
              />
            </div>

            <ProfileSparkline
              class="mt-1"
              :profile="profileData.profile"
              :ranges="profileRanges(f)"
              :total-distance-m="profileData.totalM"
            />

            <div class="audit-finding__range">
              <span class="audit-finding__range-item">
                <span class="audit-finding__range-label">Début&nbsp;:</span>
                <span class="audit-finding__range-value">
                  {{ formatKm(rangeValues(f).startM) }}
                </span>
              </span>
              <span class="audit-finding__range-item">
                <span class="audit-finding__range-label">Longueur&nbsp;:</span>
                <span class="audit-finding__range-value">
                  {{ formatKm(rangeValues(f).lengthM) }}
                </span>
              </span>
            </div>
          </v-list-item>
        </v-list>

        <v-empty-state
          v-else
          icon="mdi-check-circle"
          title="Aucune anomalie"
          text="La trace est propre."
        />
      </div>

      <!-- Éditeur de trace : déport des extrémités et portion remplacée. -->
      <v-divider />
      <div class="audit-findings__footer">
        <v-btn
          block
          size="small"
          color="primary"
          variant="tonal"
          prepend-icon="mdi-map-marker-up"
          :disabled="editDisabled"
          @click="emit('edit', 'start')"
        >
          Déporter le Départ
        </v-btn>
        <v-btn
          block
          size="small"
          color="primary"
          variant="tonal"
          prepend-icon="mdi-map-marker-down"
          :disabled="editDisabled"
          @click="emit('edit', 'end')"
        >
          Déporter l'Arrivée
        </v-btn>
        <v-btn
          block
          size="small"
          color="primary"
          variant="tonal"
          prepend-icon="mdi-pencil"
          :disabled="editDisabled"
          @click="emit('edit', 'portion')"
        >
          Modifier une portion
        </v-btn>
      </div>
    </div>
  </v-navigation-drawer>
</template>

<script setup lang="ts">
/**
 * Liste latérale des anomalies détectées, avec leur statut
 * (« À traiter », « Faux positif », « Points supprimés », « Routage… »).
 *
 * La sélection d'une ligne remonte au parent, qui la publie dans le store ;
 * le panneau d'action et la carte s'y synchronisent.
 */
import { computed } from 'vue'
import {
  useAuditStore,
  type EditorMode,
  type Finding,
} from '../../stores/audit'
import {
  cumulativeDistances,
  fromGeoPoints,
  type ProfileRange,
} from '../../utils/altitudeProfile'
import { AUDIT_COLORS } from './auditMapLayers'
import ProfileSparkline from '../ProfileSparkline.vue'

const auditStore = useAuditStore()

defineProps<{
  findings: Finding[]
  selectedId: string | null
}>()

const emit = defineEmits<{
  select: [findingId: string]
  /** Ouverture de l'éditeur de trace (déport du départ ou de l'arrivée). */
  edit: [mode: EditorMode]
}>()

/** L'éditeur est indisponible en consultation et pendant une édition. */
const editDisabled = computed(
  () => auditStore.isConsultation || auditStore.editorMode !== null,
)

/**
 * Profil altimétrique **brut** de la trace de travail : altitudes des points
 * (sans lissage) et distances cumulées 2D, recalculés après chaque correction.
 */
const profileData = computed(() => {
  const points = auditStore.working
  const distances = cumulativeDistances(points)
  return {
    distances,
    profile: fromGeoPoints(points, distances),
    totalM: distances[distances.length - 1] ?? 0,
  }
})

/**
 * Couleur de la plage d'une anomalie : l'aperçu de routage en cours prime pour
 * l'anomalie sélectionnée (violet commun, violet clair/sombre selon le profil),
 * sinon la couleur d'état — bleu faux positif, gris suppression, rouge à traiter.
 */
function rangeColor(f: Finding): string {
  const preview =
    f.id === auditStore.selectedFindingId ? auditStore.routePreview : null
  if (preview) {
    if (preview.identical) return AUDIT_COLORS.route
    return preview.profile === 'cycling-road'
      ? AUDIT_COLORS.routeBike
      : AUDIT_COLORS.routeCar
  }
  if (f.status === 'fp') return AUDIT_COLORS.fp
  if (f.status === 'corrected') {
    if (f.correction === 'delete') return AUDIT_COLORS.orig
    return f.correction === 'route-bike'
      ? AUDIT_COLORS.routeBike
      : AUDIT_COLORS.routeCar
  }
  return AUDIT_COLORS.warn
}

/** Plages d'une anomalie : emprise, et cœur d'une boucle plus soutenu. */
function profileRanges(f: Finding): ProfileRange[] {
  const { distances } = profileData.value
  const color = rangeColor(f)
  const ranges: ProfileRange[] = []
  const extent = f.parts[0]
  if (extent) {
    ranges.push({
      startM: distances[extent.s] ?? 0,
      endM: distances[extent.e] ?? 0,
      color,
    })
  }
  const core = f.parts[1]
  if (core) {
    ranges.push({
      startM: distances[core.s] ?? 0,
      endM: distances[core.e] ?? 0,
      color,
      strong: true,
    })
  }
  return ranges
}

/** Distance en mètres → « 3,21 km ». */
function formatKm(meters: number): string {
  return `${(meters / 1000).toLocaleString('fr-FR', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })} km`
}

/** Début et longueur de l'emprise détectée, en mètres. */
function rangeValues(f: Finding): { startM: number; lengthM: number } {
  const part = f.parts[0]
  if (!part) return { startM: 0, lengthM: 0 }
  const { distances } = profileData.value
  const startM = distances[part.s] ?? 0
  const endM = distances[part.e] ?? startM
  return { startM, lengthM: Math.max(0, endM - startM) }
}

function kindColor(f: Finding): string {
  if (f.status === 'fp') return 'info'
  if (f.status === 'corrected') return 'success'
  return f.kind === 'rp' ? 'warning' : 'error'
}
</script>

<style scoped>
/* Le contenu du tiroir est une colonne dont seule la liste défile : le pied
   (boutons de l'éditeur) reste toujours visible, quelle que soit la hauteur
   de la fenêtre. */
:deep(.v-navigation-drawer__content) {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.audit-findings {
  display: flex;
  flex-direction: column;
  flex: 1 1 auto;
  min-height: 0;
}

.audit-findings-list {
  flex: 1 1 0;
  overflow-y: auto;
  min-height: 0;
}

/* Pied de panneau fixe : les boutons de l'éditeur restent visibles sous la
   liste, qui seule défile. */
.audit-findings__footer {
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex: 0 0 auto;
  padding: 8px 12px 12px;
}

/* Même présentation que les cartes d'Altimétrie : cadre par défaut, violet à
   la sélection. */
.audit-finding {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.45);
  border-radius: 8px;
  margin: 4px 8px;
  padding: 8px 10px;
}

.audit-finding:hover {
  border-color: rgba(156, 39, 176, 0.55);
}

.audit-finding--selected {
  border-color: #9c27b0;
  background: rgba(156, 39, 176, 0.08);
}

/* En-tête de carte : numéro, type d'anomalie, icônes de traitement. */
.audit-finding__header {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
}

.audit-finding__index {
  font-size: 0.8rem;
  font-weight: 600;
}

.audit-finding__range {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  margin-top: 6px;
  line-height: 1.5;
}

.audit-finding__range-item {
  display: inline-flex;
  align-items: baseline;
  gap: 6px;
}

/* Libellé discret, valeur blanche et plus grande : la lecture porte sur le
   chiffre, le libellé ne fait que le nommer. */
.audit-finding__range-label {
  font-size: 0.68rem;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: rgba(var(--v-theme-on-surface), 0.6);
}

.audit-finding__range-value {
  font-size: 0.95rem;
  font-weight: 600;
  color: rgb(var(--v-theme-on-surface));
}
</style>
