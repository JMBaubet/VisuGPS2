<template>
  <v-navigation-drawer permanent width="360" class="py-1">
    <div class="audit-findings">
      <div class="audit-findings-list">
        <AlternativeSummaryCard
          v-if="auditStore.alternativeMode"
          :distance-m="auditStore.alternativeDistanceM"
          :dplus-m="auditStore.alternativeDplusM"
          :published-at="auditStore.alternativePublishedAt"
          :needs-publish="auditStore.alternativeNeedsPublish"
          :edits-count="auditStore.edits.length"
          :busy="auditStore.alternativeBusy"
          @create="emit('alternative-create')"
          @exit="emit('alternative-exit')"
        />

        <v-list v-if="!auditStore.alternativeMode && findings.length > 0"  nav>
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
          v-else-if="!auditStore.alternativeMode && auditStore.edits.length === 0"
          icon="mdi-check-circle"
          title="Aucune anomalie"
          text="La trace est propre."
        />

        <v-empty-state
          v-if="auditStore.alternativeMode && auditStore.edits.length === 0"
          icon="mdi-source-branch"
          title="Aucune modification"
          text="Ajoutez un déport ou modifiez une portion pour construire la trace alternative."
        />

        <!-- Modifications manuelles de la trace (déports et portions) : elles
             ne sont pas des anomalies, mais restent listées et supprimables. -->
        <template v-if="auditStore.edits.length > 0">
          <v-divider class="mt-2" />
          <v-list-subheader>
            {{
              auditStore.alternativeMode
                ? 'Modifications de la trace alternative'
                : 'Modifications de trace'
            }}
          </v-list-subheader>
          <v-list nav>
            <v-list-item
              v-for="edit in sortedEdits"
              :key="edit.id"
              class="audit-finding audit-edit-card"
              @click="selectEdit(edit)"
            >
              <!-- En-tête compact : icône de nature, nombre de segments,
                   suppression à droite. Le numéro d'occurrence ne sert pas. -->
              <div class="audit-finding__header">
                <v-icon
                  :icon="editIcon(edit.kind)"
                  :color="editColor(edit.kind)"
                  size="18"
                  :title="editLabel(edit.kind)"
                />
                <span class="audit-edit-card__count">
                  {{ editSegmentsLabel(edit) }}
                </span>
                <v-spacer />
                <v-btn
                  icon="mdi-delete-outline"
                  size="small"
                  variant="text"
                  color="error"
                  title="Supprimer cette modification"
                  :disabled="editDisabled"
                  @click.stop="emit('remove-edit', edit.id)"
                />
              </div>

              <!-- Profil altimétrique de la trace, avec la plage modifiée. -->
              <ProfileSparkline
                class="mt-1"
                :profile="profileData.profile"
                :ranges="editRanges(edit)"
                :total-distance-m="profileData.totalM"
              />

              <!-- Portion : bornage du début ; déports : Départ / Arrivée en
                   gris, puis la longueur. -->
              <div class="audit-finding__range">
                <span
                  v-if="edit.kind === 'portion'"
                  class="audit-finding__range-item"
                >
                  <span class="audit-finding__range-label">Début&nbsp;:</span>
                  <span class="audit-finding__range-value">
                    {{ formatKm(editStartM(edit)) }}
                  </span>
                </span>
                <span v-else class="audit-finding__range-label">
                  {{ editStartLabel(edit.kind) }}
                </span>
                <span class="audit-finding__range-item">
                  <span class="audit-finding__range-label">
                    Longueur&nbsp;:
                  </span>
                  <span class="audit-finding__range-value">
                    {{ formatKm(editLengthM(edit)) }}
                  </span>
                </span>
              </div>

            </v-list-item>
          </v-list>
        </template>
      </div>

      <!-- Éditeur de trace : déport des extrémités et portion remplacée. -->
      <v-divider />
      <div class="audit-findings__footer">
        <!-- Audit appliqué verrouillé (édition 3D au-dessus du seuil) : les
             trois entrées de l'éditeur cèdent la place au déverrouillage. -->
        <v-btn
          v-if="locked"
          block
          size="small"
          color="warning"
          variant="tonal"
          prepend-icon="mdi-lock-open-variant-outline"
          @click="emit('unlock')"
        >
          Déverrouiller
        </v-btn>
        <template v-else>
          <!-- Un seul déport par extrémité : le bouton disparaît dès qu'il a
               été appliqué (il revient si la modification est supprimée). -->
          <v-btn
            v-if="!hasStartEdit"
            block
            size="small"
            color="#4CAF50"
            variant="tonal"
            prepend-icon="mdi-ray-start-arrow"
            :disabled="editDisabled"
            @click="emit('edit', 'start')"
          >
            Déporter le Départ
          </v-btn>
          <v-btn
            v-if="!hasEndEdit"
            block
            size="small"
            color="#F44336"
            variant="tonal"
            prepend-icon="mdi-ray-end-arrow"
            :disabled="editDisabled"
            @click="emit('edit', 'end')"
          >
            Déporter l'Arrivée
          </v-btn>
          <v-btn
            block
            size="small"
            color="#8BC34A"
            variant="tonal"
            prepend-icon="mdi-ray-start-vertex-end"
            :disabled="editDisabled"
            @click="emit('edit', 'portion')"
          >
            Modifier une portion
          </v-btn>

          <!-- Mode principal : la création ou l'ouverture de l'alternative
               remplace l'annulation de la dernière modification (les cartes
               de modification gardent leur corbeille). -->
          <v-btn
            v-if="!auditStore.alternativeMode"
            block
            size="small"
            color="info"
            variant="tonal"
            prepend-icon="mdi-source-branch"
            :disabled="alternativeEntryDisabled"
            @click="emit('alternative-enter')"
          >
            {{ alternativeLabel }}
          </v-btn>

          <!-- Mode alternative : annulation de la dernière édition de
               l'alternative. -->
          <v-btn
            v-if="auditStore.alternativeMode && auditStore.edits.length > 0"
            block
            size="small"
            variant="text"
            prepend-icon="mdi-undo"
            :disabled="undoDisabled"
            @click="emit('undo-edit')"
          >
            Annuler la dernière modification
          </v-btn>
        </template>

        <!-- La consultation verrouillée n'interdit pas l'alternative : elle ne
             touche pas au GPX principal. -->
        <v-btn
          v-if="locked"
          block
          size="small"
          color="info"
          variant="tonal"
          prepend-icon="mdi-source-branch"
          :disabled="alternativeEntryDisabled"
          @click="emit('alternative-enter')"
        >
          {{ alternativeLabel }}
        </v-btn>

        <!-- Bouton bas de colonne : la trace alternative s'affiche en bleu
             ciel tant qu'il est enfoncé. -->
        <v-btn
          v-if="alternativeExists || auditStore.alternativeMode"
          block
          size="small"
          :color="auditStore.alternativeMode ? 'info' : undefined"
          :active="auditStore.alternativeMode"
          :variant="auditStore.alternativeMode ? 'flat' : 'tonal'"
          prepend-icon="mdi-source-branch"
          @click="emit('alternative-toggle')"
        >
          Voir la trace alternative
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
  type EditKind,
  type EditorMode,
  type Finding,
  type TraceEdit,
} from '../../stores/audit'
import {
  cumulativeDistances,
  fromGeoPoints,
  type ProfileRange,
} from '../../utils/altitudeProfile'
import { AUDIT_COLORS } from './auditMapLayers'
import ProfileSparkline from '../ProfileSparkline.vue'
import AlternativeSummaryCard from './AlternativeSummaryCard.vue'

const auditStore = useAuditStore()

const props = defineProps<{
  findings: Finding[]
  selectedId: string | null
  /** Une alternative existe (état ou GPX publié). */
  alternativeExists: boolean
}>()

const emit = defineEmits<{
  select: [findingId: string]
  /** Ouverture de l'éditeur de trace (déport du départ ou de l'arrivée). */
  edit: [mode: EditorMode]
  /** Annulation de la dernière édition appliquée. */
  'undo-edit': []
  /** Suppression d'une édition appliquée. */
  'remove-edit': [editId: string]
  /** Demande de levée du verrou de consultation (audit déjà appliqué). */
  unlock: []
  /** Entrée dans le mode d'édition de la trace alternative. */
  'alternative-enter': []
  /** Bascule d'affichage / d'édition de la trace alternative. */
  'alternative-toggle': []
  /** Publication du GPX alternatif. */
  'alternative-create': []
  /** Sortie du mode trace alternative. */
  'alternative-exit': []
}>()

/** Couleurs des modifications : départ, arrivée, portion. */
const EDIT_COLORS = {
  start: '#4CAF50',
  end: '#F44336',
  portion: '#8BC34A',
} as const

/** Icône d'une modification selon sa nature. */
function editIcon(kind: EditKind): string {
  if (kind === 'start') return 'mdi-ray-start-arrow'
  if (kind === 'end') return 'mdi-ray-end-arrow'
  return 'mdi-ray-start-vertex-end'
}

/** Couleur de l'icône et de la plage de profil. */
function editColor(kind: EditKind): string {
  return EDIT_COLORS[kind]
}

/** Libellé d'une modification selon sa nature. */
function editLabel(kind: EditKind): string {
  if (kind === 'start') return 'Départ déporté'
  if (kind === 'end') return 'Arrivée déportée'
  return 'Portion modifiée'
}

/** Libellé de gauche de la ligne de synthèse. */
function editStartLabel(kind: EditKind): string {
  if (kind === 'start') return 'Départ'
  if (kind === 'end') return 'Arrivée'
  return 'Portion'
}

/** Détail d'une modification : segments, ou mention de suppression. */
function editSegmentsLabel(edit: TraceEdit): string {
  if (edit.kind === 'portion' && edit.insertedIds.length === 0) {
    return 'points supprimés'
  }
  const count = edit.segments.length
  return `${count} segment${count > 1 ? 's' : ''}`
}

/** Ancres d'une modification (repli sur les segments pour les archives sans ancres). */
function editAnchors(edit: TraceEdit): { before: number | null; after: number | null } {
  const before =
    edit.anchorBeforeId ??
    (edit.kind === 'start' ? null : edit.segments[0]?.startId ?? null)
  const after =
    edit.anchorAfterId ??
    (edit.kind === 'end'
      ? null
      : edit.segments[edit.segments.length - 1]?.endId ?? null)
  return { before, after }
}

/** Plage de la trace touchée par la modification, en mètres. */
function editSpan(edit: TraceEdit): { startM: number; endM: number } | null {
  const { distances } = profileData.value
  const points = auditStore.working
  const indexOf = (id: number | null): number =>
    id === null ? -1 : points.findIndex((point) => point.id === id)
  const { before, after } = editAnchors(edit)
  const lastM = distances[distances.length - 1] ?? 0

  if (edit.kind === 'start') {
    const index = indexOf(after)
    if (index < 0) return null
    return { startM: distances[0] ?? 0, endM: distances[index] ?? 0 }
  }
  if (edit.kind === 'end') {
    const index = indexOf(before)
    if (index < 0) return null
    return { startM: distances[index] ?? 0, endM: lastM }
  }
  const startIndex = indexOf(before)
  const endIndex = indexOf(after)
  if (startIndex < 0 || endIndex < 0) return null
  return {
    startM: distances[startIndex] ?? 0,
    endM: distances[endIndex] ?? 0,
  }
}

/** Kilomètre de début de la modification. */
function editStartM(edit: TraceEdit): number {
  return editSpan(edit)?.startM ?? 0
}

/** Bande de la plage modifiée sur le profil. */
function editRanges(edit: TraceEdit): ProfileRange[] {
  const span = editSpan(edit)
  if (!span || span.endM <= span.startM) return []
  return [
    { startM: span.startM, endM: span.endM, color: editColor(edit.kind) },
  ]
}

/** Longueur de la modification : plage touchée, ou points supprimés. */
function editLengthM(edit: TraceEdit): number {
  if (
    edit.kind === 'portion' &&
    edit.insertedIds.length === 0 &&
    edit.undo.origPts.length > 1
  ) {
    const distances = cumulativeDistances(edit.undo.origPts)
    return distances[distances.length - 1] ?? 0
  }
  const span = editSpan(edit)
  return span ? Math.max(0, span.endM - span.startM) : 0
}

/** Sélectionne le premier segment de la modification sur la carte. */
function selectEdit(edit: TraceEdit): void {
  if (edit.segments.length === 0) return
  auditStore.selectFinding(null)
  auditStore.selectEditSegment({
    editId: edit.id,
    segmentIndex: 0,
    whole: true,
  })
}

/** L'audit appliqué est verrouillé : le pied propose le déverrouillage. */
const locked = computed(() => auditStore.isConsultation)

/** L'éditeur est indisponible en consultation et pendant une édition. */
const editDisabled = computed(
  () =>
    auditStore.isConsultation ||
    auditStore.editorMode !== null ||
    auditStore.alternativeBusy,
)

/** L'annulation d'édition suit les mêmes restrictions que l'éditeur. */
const undoDisabled = editDisabled

/** L'entrée dans l'alternative est refusée pendant une saisie ou une publication. */
const alternativeEntryDisabled = computed(
  () => auditStore.editorMode !== null || auditStore.alternativeBusy,
)

/** Libellé du bouton d'entrée : créer ou modifier. */
const alternativeLabel = computed(() =>
  props.alternativeExists || auditStore.alternativeMode
    ? 'Modifier la trace alternative'
    : 'Créer une trace alternative',
)

/** Un déport du départ / de l'arrivée existe déjà : pas de doublon. */
const hasStartEdit = computed(() =>
  auditStore.edits.some((edit) => edit.kind === 'start'),
)
const hasEndEdit = computed(() =>
  auditStore.edits.some((edit) => edit.kind === 'end'),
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
 * Modifications dans l'ordre de lecture de la trace : les départs d'abord,
 * puis les portions, enfin l'arrivée ; à l'intérieur de chaque famille, par
 * kilomètre de début.
 */
const sortedEdits = computed(() => {
  const rank = (kind: EditKind): number =>
    kind === 'start' ? 0 : kind === 'end' ? 2 : 1
  return auditStore.edits
    .map((edit, order) => ({ edit, order }))
    .sort((a, b) => {
      const family = rank(a.edit.kind) - rank(b.edit.kind)
      if (family !== 0) return family
      const startA = editSpan(a.edit)?.startM ?? 0
      const startB = editSpan(b.edit)?.startM ?? 0
      if (startA !== startB) return startA - startB
      return a.order - b.order
    })
    .map((entry) => entry.edit)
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

/* Cartes des modifications de trace : même cadre que les anomalies, clic pour
   sélectionner le premier segment. */
.audit-edit-card {
  cursor: pointer;
  min-height: 0;
  padding: 4px 8px 6px;
  margin: 3px 8px;
}

/* Carte compacte : le graphique et la ligne de synthèse collent l'en-tête. */
.audit-edit-card .audit-finding__range {
  margin-top: 2px;
}

.audit-edit-card__count {
  font-size: 11px;
  line-height: 1.4;
  color: rgba(var(--v-theme-on-surface), 0.65);
}
</style>
