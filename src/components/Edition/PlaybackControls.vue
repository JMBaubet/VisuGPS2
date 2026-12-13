<template>
  <v-sheet class="playback-controls" color="rgba(0,0,0,0.75)" tile>
    <!--
      Layout horizontal : graphe à gauche + colonne de boutons à droite
      (regroupés du même côté que les widgets d'édition de la carte).
      La colonne fait 2 rangées :
        - rangée 1 (alignée avec la zone RdV) : RdV précédent / suivant ;
        - rangée 2 (alignée avec la zone avancement) : km0 / Play-Pause / dernier point.
    -->
    <!-- Graphe SVG d'avancement (occupe le reste de la largeur) -->
    <ProgressGraph
      class="graph-flex"
      @request-inherited-unlock="emit('request-inherited-unlock', $event)"
    />

    <div class="controls-col">
      <!-- Rangée 1 : navigation RdV (verts) ou pauses (orange en mode pauses) -->
      <div class="rdv-row">
        <v-btn
          icon
          size="small"
          variant="text"
          :color="chevronColor"
          :disabled="!canGoPrev"
          :title="prevTitle"
          @click="goToPrev()"
        >
          <v-icon>mdi-chevron-left</v-icon>
        </v-btn>
        <v-btn
          icon
          size="small"
          variant="text"
          :color="chevronColor"
          :disabled="!canGoNext"
          :title="nextTitle"
          @click="goToNext()"
        >
          <v-icon>mdi-chevron-right</v-icon>
        </v-btn>
      </div>

      <!-- Rangée 2 : navigation principale (km0 / Play-Pause / dernier point) -->
      <div class="play-row">
        <v-btn
          icon
          size="small"
          variant="text"
          color="white"
          :disabled="!canGoStart"
          title="Aller au km 0"
          @click="editionStore.seekToDistance(0)"
        >
          <v-icon>mdi-skip-backward</v-icon>
        </v-btn>
        <v-btn
          icon
          size="small"
          color="white"
          variant="text"
          :disabled="!editionStore.hasKeyframes"
          :title="editionStore.isPlaying ? 'Pause' : 'Lecture'"
          @click="editionStore.togglePlay()"
        >
          <v-icon>{{ editionStore.isPlaying ? 'mdi-pause' : 'mdi-play' }}</v-icon>
        </v-btn>
        <!-- Lecture accélérée (double chevron) — à droite de Play/Pause -->
        <v-btn
          icon
          size="small"
          variant="text"
          :color="editionStore.accelerated ? 'primary' : 'white'"
          :disabled="!editionStore.hasKeyframes"
          :title="
            editionStore.accelerated
              ? `Lecture accélérée active (×${editionStore.acceleration}) — désactiver`
              : `Lecture accélérée (×${editionStore.acceleration})`
          "
          @click="editionStore.toggleAccelerated()"
        >
          <v-icon>mdi-chevron-double-right</v-icon>
        </v-btn>
        <v-btn
          icon
          size="small"
          variant="text"
          color="white"
          :disabled="!canGoEnd"
          title="Aller au dernier point"
          @click="editionStore.seekToDistance(editionStore.totalDistanceM)"
        >
          <v-icon>mdi-skip-forward</v-icon>
        </v-btn>
      </div>
    </div>
  </v-sheet>
</template>

<script setup lang="ts">
/**
 * Composant A — Contrôle de lecture (spec §4.3).
 *
 * Bandeau inférieur de la vue d'édition, en **layout horizontal compact** :
 *   - à gauche, le graphe SVG d'avancement (spec §4.6) ;
 *   - à droite, une colonne de boutons sur 2 rangées (regroupés du même
 *     côté que les widgets d'édition de la carte) :
 *     • rangée 1 (alignée zone RdV) : Points de RdV précédent / suivant en
 *       vert hors mode pauses, **pauses précédente / suivante en orange** en
 *       mode pauses ;
 *     • rangée 2 (alignée zone avancement) : km0 / Play-Pause / **lecture
 *       accélérée** (double chevron, ×`acceleration`) / dernier point ;
 *
 * La distance parcourue est affichée en permanence sous le curseur rouge du
 * graphe (tooltip jaune), complétée par le tooltip de survol (distance +
 * altitude au point survolé).
 *
 * Vitesse normale 1× ; le bouton **double chevron** bascule la lecture
 * accélérée au facteur paramétrable `Edition.Playback.acceleration` (1.5–8,
 * défaut 2).
 */
import { computed } from 'vue'
import { useEditionStore } from '../../stores/edition'
import ProgressGraph from './ProgressGraph.vue'

const editionStore = useEditionStore()

/** Relaie la demande de détachement d'un segment hérité vers EditionCamera. */
const emit = defineEmits<{
  (e: 'request-inherited-unlock', fromDistanceM: number): void
}>()

/** Distance en dessous de laquelle on considère qu'on est sur un RdV (m). */
const ROLLOVER_EPSILON_M = 0.5

const canGoStart = computed(() => editionStore.currentDistanceM > ROLLOVER_EPSILON_M)
const canGoEnd = computed(
  () => editionStore.currentDistanceM < editionStore.totalDistanceM - ROLLOVER_EPSILON_M,
)

// --- Chevrons : RdV (verts), pauses (orange) ou étiquettes (bleues) ---

/** Mode pauses : les chevrons passent en orange et naviguent entre les pauses. */
const isPauseMode = computed(() => editionStore.pauseMode)

/** Mode étiquettes : les chevrons passent en bleu et naviguent entre les ancres. */
const isLabelMode = computed(() => editionStore.labelMode)

const chevronColor = computed(() => {
  if (isLabelMode.value) return '#2196F3'
  return isPauseMode.value ? '#FF9800' : '#4CAF50'
})

const canGoPrev = computed(() => {
  if (isLabelMode.value) return editionStore.canGoPrevLabel
  return isPauseMode.value ? editionStore.canGoPrevPause : editionStore.canGoPrevRdv
})
const canGoNext = computed(() => {
  if (isLabelMode.value) return editionStore.canGoNextLabel
  return isPauseMode.value ? editionStore.canGoNextPause : editionStore.canGoNextRdv
})
const prevTitle = computed(() => {
  if (isLabelMode.value) return 'Étiquette précédente'
  return isPauseMode.value ? 'Pause précédente' : 'Point de RdV précédent'
})
const nextTitle = computed(() => {
  if (isLabelMode.value) return 'Étiquette suivante'
  return isPauseMode.value ? 'Pause suivante' : 'Point de RdV suivant'
})

/** Navigation précédent : étiquette, pause ou RdV selon le mode. */
function goToPrev() {
  if (isLabelMode.value) editionStore.goToPrevLabel()
  else if (isPauseMode.value) editionStore.goToPrevPause()
  else editionStore.goToPrevRdv()
}

/** Navigation suivant : étiquette, pause ou RdV selon le mode. */
function goToNext() {
  if (isLabelMode.value) editionStore.goToNextLabel()
  else if (isPauseMode.value) editionStore.goToNextPause()
  else editionStore.goToNextRdv()
}
</script>

<style scoped>
.playback-controls {
  /* Bandeau : colonne boutons (2 rangées) + graphe (~82px). */
  height: 82px;
  display: flex;
  align-items: stretch;
}

.controls-col {
  /* Colonne fixe à gauche : 2 rangées collées, centrées verticalement. */
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 0;
  padding: 0 4px;
  flex-shrink: 0;
}

.rdv-row,
.play-row {
  display: flex;
  align-items: center;
  gap: 2px;
}

.graph-flex {
  flex: 1;
  min-width: 0;
}
</style>
