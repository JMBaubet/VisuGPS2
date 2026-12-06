<template>
  <v-card
    class="alt-climb-card"
    :class="{ 'alt-climb-card--selected': selected }"
    variant="outlined"
    @click="emit('click')"
  >
    <div class="alt-climb-card__header">
      <span class="alt-climb-card__index">{{ climb.index + 1 }}</span>
      <v-tooltip :text="categoryLabel" location="bottom">
        <template #activator="{ props: tip }">
          <v-icon
            v-bind="tip"
            icon="mdi-image-filter-hdr"
            size="16"
            :color="categoryColor"
          />
        </template>
      </v-tooltip>

      <v-chip
        v-if="climb.isMerged"
        size="x-small"
        variant="tonal"
        color="orange"
        class="ml-1"
        title="Montée issue d'une fusion — séparable"
      >
        fusionnée
      </v-chip>
      <v-btn
        v-if="canSplit && !locked"
        icon="mdi-call-split"
        size="x-small"
        variant="text"
        color="success"
        class="ml-1"
        title="Séparer les sous-montées (groupe)"
        @click.stop="emit('split')"
      />

      <v-chip
        v-if="climb.isSeparated"
        size="x-small"
        variant="tonal"
        color="success"
        class="ml-1"
        title="Membre d'un groupe de sous-montées"
      >
        séparée
      </v-chip>
      <v-btn
        v-if="canMerge && !locked"
        icon="mdi-call-merge"
        size="x-small"
        variant="text"
        color="orange"
        class="ml-1"
        title="Refusionner les sous-montées du groupe"
        @click.stop="emit('merge')"
      />
      <v-btn
        v-if="canMergeAdjacent && !locked"
        icon="mdi-call-merge"
        size="x-small"
        variant="text"
        color="orange"
        class="ml-1"
        :title="mergeAdjacentTitle"
        @click.stop="emit('merge-adjacent')"
      />

      <v-spacer />
      <!-- Validation héritée : elle est recopiée depuis la principale, mais
           reste en lecture seule. -->
      <v-icon
        v-if="locked && climb.valide"
        icon="mdi-check-circle"
        size="18"
        color="success"
        title="Validée dans la trace principale"
      />
      <v-tooltip
        v-if="locked"
        text="Identique à la trace principale — validation et modifications héritées"
        location="bottom"
      >
        <template #activator="{ props: tip }">
          <v-icon v-bind="tip" icon="mdi-lock" size="16" />
        </template>
      </v-tooltip>
      <template v-else>
        <v-btn
          :icon="climb.valide ? 'mdi-check-circle' : 'mdi-check-circle-outline'"
          size="x-small"
          variant="text"
          :color="climb.valide ? 'success' : undefined"
          :title="
            climb.valide
              ? 'Montée validée — cliquer pour invalider et dégeler ses bornes'
              : 'Valider cette montée (examinée : ses bornes seront figées)'
          "
          @click.stop="emit('validate')"
        />
        <v-btn
          icon="mdi-delete-outline"
          size="x-small"
          variant="text"
          color="error"
          title="Supprimer la montée"
          @click.stop="emit('delete')"
        />
      </template>
    </div>

    <!-- Position de la montée sur la trace complète : profil miniature,
         bande de la montée et bornes. -->
    <svg
      class="alt-climb-card__sparkline"
      viewBox="0 0 100 26"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <rect
        :x="highlightX"
        y="2"
        :width="highlightWidth"
        height="22"
        :fill="categoryColor"
        opacity="0.22"
      />
      <polyline
        :points="sparkline"
        fill="none"
        stroke="currentColor"
        stroke-width="1.2"
        vector-effect="non-scaling-stroke"
      />
      <line
        :x1="highlightX"
        y1="2"
        :x2="highlightX"
        y2="24"
        :stroke="categoryColor"
        stroke-width="1"
        stroke-dasharray="2 2"
        vector-effect="non-scaling-stroke"
      />
      <line
        :x1="highlightX + highlightWidth"
        y1="2"
        :x2="highlightX + highlightWidth"
        y2="24"
        :stroke="categoryColor"
        stroke-width="1"
        stroke-dasharray="2 2"
        vector-effect="non-scaling-stroke"
      />
    </svg>

    <div class="alt-climb-card__metrics">
      <div class="alt-climb-card__metric">
        <span class="alt-climb-card__metric-label">Départ :</span>
        <span class="alt-climb-card__metric-value">
          {{ formatDistance(climb.startKm * 1000) }}
        </span>
      </div>
      <div class="alt-climb-card__metric">
        <span class="alt-climb-card__metric-label">Longueur :</span>
        <span class="alt-climb-card__metric-value">
          {{ formatDistance((climb.endKm - climb.startKm) * 1000) }}
        </span>
      </div>
    </div>

    <div class="alt-climb-card__summary">
      <div class="alt-climb-card__metric">
        <span class="alt-climb-card__metric-label">D + :</span>
        <span class="alt-climb-card__metric-value">
          {{ formatElevation(climb.dPlusM) }}
        </span>
      </div>
      <div class="alt-climb-card__metric alt-climb-card__metric--right">
        <span class="alt-climb-card__metric-label">Pente - moy :</span>
        <span class="alt-climb-card__metric-value">
          {{ climb.avgSlopePct.toFixed(1) }} %<span
            class="alt-climb-card__metric-label alt-climb-card__metric-label--literal"
            title="Pente maximale calculée sur une fenêtre glissante de 50 m"
          >, Max :</span> {{ maxSlopePct.toFixed(1) }} %
        </span>
      </div>
    </div>

    <div v-if="locked" class="alt-climb-card__locked">
      Identique à la trace principale — validation et modifications héritées
    </div>
  </v-card>
</template>

<script setup lang="ts">
/**
 * Carte d'une montée : mini-profil de la trace complète, bornes surlignées et
 * métriques essentielles (vallée, longueur, dénivelé, pente moyenne et pente
 * maximale sur une fenêtre glissante de 50 m).
 *
 * Deux fusions distinctes, signalées par la couleur :
 * - **orange** : la fusion — avec la montée précédente (icône proposée quand
 *   l'écart est sous le seuil) ou la refusion des sous-montées d'un groupe ;
 * - **vert** : l'appartenance à un groupe séparé (pastille et action de
 *   séparation).
 *
 * La représentation graphique est un SVG léger : la trace est sous-échantillonnée
 * à ~90 points, la montée est peinte dans la couleur de sa catégorie de pente.
 */
import { computed } from 'vue'
import type { AltimetrieClimb, AltimetrieProfilePoint } from '../../stores/altimetrie'
import { colorForSlope, labelForSlope } from '../../utils/altimetrieCategories'
import { maxMinimalSlopeForClimb } from '../../utils/altimetrieClimbs'
import { formatDistance, formatElevation } from '../../utils/format'

const props = defineProps<{
  climb: AltimetrieClimb
  profile: AltimetrieProfilePoint[]
  altMin: number
  altMax: number
  totalDistanceM: number
  selected: boolean
  /** Montée identique à la principale : validation héritée, bornes figées. */
  locked: boolean
  /** Fusion avec la montée précédente proposée (écart sous le seuil). */
  canMergeAdjacent: boolean
  /** Écart en mètres avec la montée précédente, ou `null` pour la première. */
  previousGapM: number | null
}>()

const emit = defineEmits<{
  click: []
  delete: []
  split: []
  merge: []
  /** Fusion avec la montée précédente de la liste. */
  'merge-adjacent': []
  /** Bascule le marqueur d'examen (et le gel des bornes). */
  validate: []
}>()

/** Distance totale du profil, jamais nulle (protection du ratio). */
const totalDistance = computed(() =>
  props.totalDistanceM > 0 ? props.totalDistanceM : 1,
)

const categoryColor = computed(() => colorForSlope(props.climb.avgSlopePct))
const categoryLabel = computed(() => labelForSlope(props.climb.avgSlopePct))

/** Maximum des pentes calculé sur une fenêtre glissante de 50 m. */
const maxSlopePct = computed(() =>
  maxMinimalSlopeForClimb(props.climb, props.profile),
)

/** Une montée fusionnée non séparée peut être scindée en ses sous-montées. */
const canSplit = computed(
  () =>
    props.climb.isMerged && (props.climb.mergedParts?.length ?? 0) >= 2,
)

/** Un membre d'un groupe séparé peut être refusionné avec ses voisins. */
const canMerge = computed(
  () => props.climb.isSeparated && props.climb.groupId != null,
)

/** Infobulle de la fusion avec la montée précédente. */
const mergeAdjacentTitle = computed(
  () =>
    `Fusionner avec la montée précédente (écart ${Math.round(
      props.previousGapM ?? 0,
    )} m)`,
)

/** Trace complète sous-échantillonnée, en coordonnées du viewBox 100×26. */
const sparkline = computed(() => {
  const profile = props.profile
  if (profile.length < 2) return ''

  const altRange = Math.max(props.altMax - props.altMin, 1)
  const step = Math.max(1, Math.ceil(profile.length / 90))
  const points: string[] = []

  const pushPoint = (point: AltimetrieProfilePoint) => {
    const x = Math.min(100, Math.max(0, (point.d / totalDistance.value) * 100))
    const y = 24 - ((point.ele - props.altMin) / altRange) * 22
    points.push(`${x.toFixed(2)},${y.toFixed(2)}`)
  }

  for (let i = 0; i < profile.length; i += step) {
    pushPoint(profile[i])
  }
  if ((profile.length - 1) % step !== 0) {
    pushPoint(profile[profile.length - 1])
  }

  return points.join(' ')
})

const highlightX = computed(() =>
  Math.max(
    0,
    Math.min(100, (props.climb.startKm * 1000 / totalDistance.value) * 100),
  ),
)

const highlightWidth = computed(() => {
  const startM = props.climb.startKm * 1000
  const endM = props.climb.endKm * 1000
  const width = ((endM - startM) / totalDistance.value) * 100
  return Math.max(0.4, Math.min(100 - highlightX.value, width))
})
</script>

<style scoped>
.alt-climb-card {
  cursor: pointer;
  border-color: rgba(var(--v-theme-on-surface), 0.45);
  transition:
    border-color 0.15s ease,
    background-color 0.15s ease;
}

.alt-climb-card:hover {
  border-color: rgba(156, 39, 176, 0.55);
}

/* Sélection : violet de l'édition, comme le segment de tunnel sur la trace. */
.alt-climb-card--selected {
  border-color: #9c27b0;
  background: rgba(156, 39, 176, 0.08);
}

.alt-climb-card__header {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 2px 12px 2px 12px;
}

.alt-climb-card__index {
  font-size: 0.8rem;
  font-weight: 600;
  color: rgba(var(--v-theme-on-surface), 0.86);
}

.alt-climb-card__sparkline {
  display: block;
  width: 100%;
  height: 42px;
  color: rgba(var(--v-theme-on-surface), 0.68);
}

.alt-climb-card__metrics {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 4px 12px;
  padding: 2px 12px 4px;
}

.alt-climb-card__summary {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  padding: 2px 12px 8px;
}

.alt-climb-card__metric {
  display: flex;
  align-items: baseline;
  gap: 4px;
  min-width: 0;
}

.alt-climb-card__metric--right {
  margin-left: auto;
  justify-content: flex-end;
}

.alt-climb-card__metric-label {
  font-size: 0.65rem;
  font-weight: 400;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: rgba(var(--v-theme-on-surface), 0.55);
  white-space: nowrap;
}

/* « Max : » garde la casse demandée, dans le style des libellés. */
.alt-climb-card__metric-label--literal {
  text-transform: none;
}

.alt-climb-card__metric-value {
  font-size: 0.83rem;
  font-weight: 600;
  color: rgba(var(--v-theme-on-surface), 0.92);
  white-space: nowrap;
}

/* Élément partagé : la validation vient de la trace principale. */
.alt-climb-card__locked {
  padding: 0 12px 8px;
  font-size: 0.68rem;
  font-style: italic;
  color: rgba(var(--v-theme-on-surface), 0.6);
}
</style>