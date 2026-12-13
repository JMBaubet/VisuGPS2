<template>
  <div
    v-show="isCurrentTraceLoaded"
    ref="graphContainer"
    class="progress-graph"
  >
    <!--
      Viewport scrollable (scroll DOM natif — fiable pour le rendu du
      contenu au-delà de la zone visible, contrairement à une translation
      SVG qui est cullée par le moteur de rendu sur les grandes largeurs).
      La scrollbar est masquée en CSS (scroll auto + molette conservés).
    -->
    <div
      ref="viewportEl"
      class="progress-viewport"
      @wheel.passive="onWheel"
    >
      <div
        class="progress-content"
        :class="{ 'content-right': alignRight }"
        :style="{ width: timelineWidthPx + 'px' }"
      >
        <svg
          ref="svgEl"
          :viewBox="`0 0 ${timelineWidthPx} ${totalHeight}`"
          :style="{ width: timelineWidthPx + 'px', height: totalHeight + 'px' }"
          class="progress-graph-svg"
          @click="onTimelineClick"
          @dblclick="onTimelineDblClick"
          @mousemove="onMouseMove"
          @mouseleave="onMouseLeave"
        >
          <!--
            Segments NON verrouillés : trait rouge en haut de la zone RdV
            (état par défaut). Disparaît quand un segment est verrouillé
            (mode validation ou bascule manuelle).
          -->
          <g v-if="!editionStore.pauseMode && !editionStore.labelMode" class="zone-rdv-locks">
            <rect
              v-for="(s, idx) in unlockedSegmentRects"
              :key="'lock-' + idx"
              :x="s.x"
              :y="lockBarY"
              :width="s.width"
              :height="lockBarHeight"
              fill="#FF5252"
            />
          </g>

          <!--
            Segments **hérités** de la trace principale : même emplacement que
            le trait rouge, en cyan. Double-clic = détachement confirmé.
          -->
          <g v-if="!editionStore.pauseMode && !editionStore.labelMode" class="zone-rdv-inherited">
            <rect
              v-for="(s, idx) in inheritedSegmentRects"
              :key="'inherited-' + idx"
              :x="s.x"
              :y="lockBarY"
              :width="s.width"
              :height="lockBarHeight"
              fill="#26C6DA"
            >
              <title>
                Validé sur la trace principale — hérité (double-clic pour détacher)
              </title>
            </rect>
          </g>

          <!--
            Changements de cap : bande colorée **entre deux ticks consécutifs**,
            pour **tous** les segments. Couleur = sens (teal horaire /
            deep-purple anti-horaire) ; **épaisseur** = intensité du taux
            (trait 2 px sous le seuil, puis +2 px par bande de 30 °/km :
            45, 75, 105, 135…). Sous le curseur orange pour ne pas le masquer.
          -->
          <g v-if="!editionStore.pauseMode && !editionStore.labelMode" class="zone-rdv-heading">
            <rect
              v-for="(h, idx) in headingChangeRects"
              :key="'hdc-' + idx"
              :x="h.x"
              :y="h.y"
              :width="h.width"
              :height="h.height"
              :fill="h.color"
            >
              <title>{{ h.title }}</title>
            </rect>
          </g>

          <!-- Curseur d'avancement (3px) — au-dessus des bandes, sous les ticks
               RdV. Couleur pilotée par le paramètre Edition.Couleurs.curseur. -->
          <rect
            :x="cursorX - CURSOR_WIDTH / 2"
            :y="rdvZoneY"
            :width="CURSOR_WIDTH"
            :height="advanceBarY + advanceBarHeight - rdvZoneY"
            :fill="cursorColorRgba"
          />

          <!--
            ZONE 1 : Points de RdV (keyframes) — tick en **deux zones** verticales :
            zone supérieure = ZOOM, zone inférieure = PITCH. Vert (Material 500)
            si la valeur est égale au défaut (paramètres `zoomDefaut`/`pitchDefaut`),
            sinon orange (pitch ≠ défaut) / rouge (zoom ≠ défaut). Permet d'identifier
            les RdV « inhabituels » (changement de tilt/zoom au lieu d'un cap).
          -->
          <g v-if="!editionStore.pauseMode && !editionStore.labelMode" class="zone-rdv">
            <template v-for="kf in keyframeTicks" :key="'rdv-' + kf.distance_from_start_m">
              <!-- Zone supérieure : ZOOM -->
              <rect
                :x="kf.x - RDV_WIDTH / 2"
                :y="rdvTickY"
                :width="RDV_WIDTH"
                :height="rdvTickHeight / 2"
                :fill="kf.zoom === editionStore.defaultZoom ? RDV_DEFAULT_COLOR : RDV_ZOOM_COLOR"
                class="rdv-tick"
              >
                <title>Zoom {{ kf.zoom.toFixed(1) }}{{ kf.zoom === editionStore.defaultZoom ? '' : ` (défaut ${editionStore.defaultZoom.toFixed(1)})` }}</title>
              </rect>
              <!-- Zone inférieure : PITCH -->
              <rect
                :x="kf.x - RDV_WIDTH / 2"
                :y="rdvTickY + rdvTickHeight / 2"
                :width="RDV_WIDTH"
                :height="rdvTickHeight / 2"
                :fill="kf.pitch === editionStore.defaultPitch ? RDV_DEFAULT_COLOR : RDV_PITCH_COLOR"
                class="rdv-tick"
              >
                <title>Pitch {{ kf.pitch.toFixed(0) }}°{{ kf.pitch === editionStore.defaultPitch ? '' : ` (défaut ${editionStore.defaultPitch.toFixed(0)}°)` }}</title>
              </rect>
            </template>
          </g>

          <!--
            Segments « signalés » en mode validation (touche Entrée ou clic
            carte) : trait vertical bleu au départ du segment. Disparaît quand
            le segment est verrouillé.
          -->
          <g v-if="!editionStore.pauseMode && !editionStore.labelMode" class="zone-rdv-marks">
            <rect
              v-for="(m, idx) in markedSegmentRects"
              :key="'mark-' + idx"
              :x="m.x - MARK_WIDTH / 2"
              :y="rdvZoneY"
              :width="MARK_WIDTH"
              :height="rdvZoneHeight"
              fill="#2196F3"
            >
              <title>Segment signalé — déverrouillé (Entrée / clic carte)</title>
            </rect>
          </g>

          <!--
            Pauses caméra : traits verticaux orange sur toute la zone RdV.
            **Uniquement en mode pauses** : la timeline des keyframes ne montre
            aucun repère de pause. Clic = seek exact sur la distance.
          -->
          <g v-if="editionStore.pauseMode" class="zone-pauses">
            <template v-for="p in pauseTicks" :key="'pause-' + p.distance">
              <!-- Zone de clic élargie du trait de pause. -->
              <rect
                :x="p.x - PAUSE_HIT_WIDTH / 2"
                :y="rdvZoneY"
                :width="PAUSE_HIT_WIDTH"
                :height="rdvZoneHeight"
                fill="transparent"
                class="pause-tick-hit"
                @click.stop="onPauseClick(p.distance)"
                @dblclick.stop
              />
              <rect
                :x="p.x - PAUSE_WIDTH / 2"
                :y="rdvZoneY"
                :width="PAUSE_WIDTH"
                :height="rdvZoneHeight"
                :fill="PAUSE_COLOR"
                class="pause-tick"
                @click.stop="onPauseClick(p.distance)"
                @dblclick.stop
              >
                <title>{{ p.label }}</title>
              </rect>
            </template>
            <!-- Pause sous le curseur : liseré blanc de mise en évidence. -->
            <rect
              v-if="currentPauseX !== null"
              :x="currentPauseX - PAUSE_WIDTH / 2 - 2"
              :y="rdvZoneY"
              :width="PAUSE_WIDTH + 4"
              :height="rdvZoneHeight"
              fill="none"
              stroke="#FFFFFF"
              stroke-width="1"
              pointer-events="none"
            />
          </g>

          <!--
            Étiquettes SVG : rectangles bleus couvrant la fenêtre pré/post de
            chaque étiquette, avec un tick d'ancre. **Uniquement en mode
            étiquettes** : la timeline des keyframes n'affiche aucun repère
            d'étiquette. Clic = seek sur l'ancre ; glisser = déplacer l'ancre.
          -->
          <g v-if="editionStore.labelMode" class="zone-labels">
            <template v-for="l in labelRects" :key="'label-' + l.id">
              <rect
                :x="l.x"
                :y="l.y"
                :width="l.width"
                :height="l.height"
                :fill="l.color"
                :fill-opacity="l.current ? 0.95 : 0.78"
                :stroke="l.current ? '#FFFFFF' : 'rgba(0, 0, 0, 0.55)'"
                :stroke-width="l.current ? 1.5 : 1"
                rx="1.5"
                class="label-rect"
                @mousedown.stop="onLabelDragStart($event, l.id, l.distance)"
                @click.stop
                @dblclick.stop
              >
                <title>{{ l.label }}</title>
              </rect>
              <!-- Tick d'ancre de l'étiquette, au centre de sa piste. -->
              <rect
                :x="l.anchorX - LABEL_ANCHOR_WIDTH / 2"
                :y="l.y"
                :width="LABEL_ANCHOR_WIDTH"
                :height="l.height"
                fill="#FFFFFF"
                pointer-events="none"
              />
            </template>
          </g>

          <!-- Séparateur fin -->
          <line
            :x1="0" :y1="rdvZoneY + rdvZoneHeight"
            :x2="timelineWidthPx" :y2="rdvZoneY + rdvZoneHeight"
            stroke="rgba(255,255,255,0.1)" stroke-width="1"
          />

          <!-- ZONE 2 : Avancement -->
          <g class="zone-advance">
            <!-- Piste (fond) -->
            <rect
              :x="0" :y="advanceBarY"
              :width="timelineWidthPx" :height="advanceBarHeight"
              fill="rgba(255,255,255,0.12)" rx="2"
            />
            <!-- Jauge jaune (avancement) — z-index inférieur -->
            <rect
              :x="0" :y="advanceBarY"
              :width="progressWidthPx" :height="advanceBarHeight"
              fill="#FFD600" rx="2"
            />
            <!-- Repères tous les 10 km — z-index supérieur (rendus après la jauge) -->
            <g v-for="mark in kmMarks" :key="'km-' + mark.distance" class="km-mark">
              <line
                :x1="mark.x" :y1="advanceBarY"
                :x2="mark.x" :y2="advanceBarY + advanceBarHeight"
                stroke="rgba(255,255,255,0.6)" stroke-width="1"
              />
              <!-- Zone de clic élargie autour du repère (invisible mais cliquable) -->
              <rect
                :x="mark.x - 5" :y="advanceBarY"
                :width="10" :height="advanceBarHeight"
                fill="transparent" class="km-mark-hit"
              />
            </g>
          </g>

          <!-- Séparateur fin -->
          <line
            :x1="0" :y1="advanceZoneY + advanceZoneHeight"
            :x2="timelineWidthPx" :y2="advanceZoneY + advanceZoneHeight"
            stroke="rgba(255,255,255,0.1)" stroke-width="1"
          />

          <!-- ZONE 3 : Graduation (libellés « X km » tous les 10 km) -->
          <g class="zone-grad">
            <text
              v-for="mark in kmMarks"
              :key="'lbl-' + mark.distance"
              :x="mark.x"
              :y="gradZoneY + 12"
              fill="rgba(255,255,255,0.7)"
              font-size="10"
              font-family="monospace"
              :text-anchor="mark.anchor"
            >{{ mark.label }}</text>
          </g>

          <!--
            Tooltip de survol, positionné au niveau de la zone graduation.
            Suivant la souris horizontalement. Texte blanc.
          -->
          <g v-if="tooltip.visible" :transform="`translate(${tooltip.x}, ${gradZoneY})`">
            <rect
              x="-58" y="2" width="116" height="16" rx="3"
              fill="rgba(0,0,0,0.9)" stroke="rgba(255,255,255,0.2)" stroke-width="1"
            />
            <text
              x="0" y="14" text-anchor="middle"
              fill="#FFFFFF" font-size="10" font-family="monospace"
            >{{ tooltip.text }}</text>
          </g>
        </svg>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Graphe SVG d'avancement (spec §4.6).
 *
 * Timeline horizontale dont la **longueur est proportionnelle à la longueur
 * de la trace** : 3 px pour 100 m (soit 30 px/km). Si la timeline dépasse la
 * largeur de la fenêtre, un mécanisme de **scroll automatique centré sur le
 * curseur** entre en jeu.
 *
 * **Scroll DOM natif** : un conteneur viewport (`overflow-x: auto`) contient
 * un content div de largeur `timelineWidthPx`, lui-même contenant le SVG
 * (width = timelineWidthPx = viewBox width → rendu 1:1, sans scaling). Le
 * navigateur gère nativement le rendu du contenu scrollé (fiable sur les
 * grandes largeurs, contrairement à une translation SVG qui est « cullée »
 * par le moteur de rendu). La scrollbar est masquée en CSS.
 *
 * Trois zones, de haut en bas :
 *   1. **Points de RdV** (keyframes) — ticks larges (3px) cliquables ;
 *   2. **Ligne d'avancement** — piste de fond + jauge jaune (progression) +
 *      repères verticaux tous les 10 km (cliquables pour seek direct) +
 *      curseur rouge (3px). z-index : jauge < repères < curseur ;
 *   3. **Graduation** — libellés « X km » tous les 10 km (non cliquable) +
 *      tooltip de survol (blanc) qui suit la souris horizontalement et affiche
 *      distance + altitude au point survolé.
 *
 * **Mode pauses** : les calques keyframes (ticks RdV, bandes de cap, verrous,
 * marques de validation) sont masqués ; la zone RdV n'affiche que les traits
 * orange des pauses caméra, cliquables pour un seek exact. Hors mode pauses,
 * les pauses ne sont **pas** représentées sur la timeline des keyframes.
 *
 * **Mode étiquettes** : mêmes masquages, la zone RdV n'affiche que les
 * rectangles bleus des fenêtres pré/post (clic = seek sur l'ancre, glisser =
 * déplacement de l'ancre).
 *
 * Hauteur compacte (~58px). Échelle : 3 px / 100 m.
 */
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue'
import { useEditionStore } from '../../stores/edition'
import { useLabelsStore } from '../../stores/labels'
import { extractLabelColor } from '../../algorithms/labelGeometry'
import { hexToRgbaString } from '../../utils/materialColors'
import {
  headingChangeThickness,
  ROTATION_BASE_COLORS,
} from '../../algorithms/headingChanges'

const editionStore = useEditionStore()
const labelsStore = useLabelsStore()

/** Demande le détachement confirmé d'un segment hérité (géré par EditionCamera). */
const emit = defineEmits<{
  (e: 'request-inherited-unlock', fromDistanceM: number): void
}>()

// --- Références ---

const graphContainer = ref<HTMLDivElement | null>(null)
const viewportEl = ref<HTMLDivElement | null>(null)
const svgEl = ref<SVGSVGElement | null>(null)

let resizeObserver: ResizeObserver | null = null

/**
 * `true` quand les keyframes affichés correspondent à la trace sélectionnée.
 * Évite le flash de l'ancienne timeline : tant que keyframeSet.trace_id ne
 * correspond pas à selectedTraceId (chargement en cours), le graphe est
 * masqué.
 */
const isCurrentTraceLoaded = computed(
  () =>
    !!editionStore.keyframeSet &&
    editionStore.keyframeSet.trace_id === editionStore.selectedTraceId,
)

// --- Constantes de mise en page ---

/** Échelle : 3 px pour 100 m (30 px/km). */
const PX_PER_METER = 3 / 100

/** Largeur des ticks Points de RdV (px, cliquables). */
const RDV_WIDTH = 3
/** Largeur du curseur rouge (px). */
const CURSOR_WIDTH = 3
/** Largeur des traits de pause (px). */
const PAUSE_WIDTH = 3
/** Largeur de la zone de clic d'une pause en mode pauses (px). */
const PAUSE_HIT_WIDTH = 14
/** Pas des repères / graduation (m). */
const KM_MARK_STEP_M = 10000 // 10 km

// Hauteurs des zones (alignées avec les rangées de boutons de PlaybackControls).
// Rangée 1 (RdV) et rangée 2 (avancement) ont la même hauteur (28px),
// alignée sur les boutons (size="small"). La graduation fait 18px.
const rdvZoneHeight = 28
const advanceZoneHeight = 28
const advanceBarHeight = 16
const gradZoneHeight = 18

/** Ordonnées de chaque zone. */
const rdvZoneY = 0
const advanceZoneY = rdvZoneY + rdvZoneHeight
const gradZoneY = advanceZoneY + advanceZoneHeight

// Les ticks RdV ne font pas toute la hauteur de la zone : ils sont limités et
// centrés verticalement.
const rdvTickHeight = 20
const rdvTickY = rdvZoneY + (rdvZoneHeight - rdvTickHeight) / 2

// Trait rouge des segments NON verrouillés : fin, ancré en haut de la zone RdV.
const lockBarHeight = 3
const lockBarY = rdvZoneY

// La barre d'avancement est centrée verticalement dans sa zone (réduit la
// zone neutre entre la barre et l'axe des abscisses).
const advanceBarY = advanceZoneY + (advanceZoneHeight - advanceBarHeight) / 2

/** Hauteur totale du SVG. */
const totalHeight = rdvZoneHeight + advanceZoneHeight + gradZoneHeight

// --- Dimensions ---

/** Largeur totale de la timeline (px, proportionnelle à la trace). */
const timelineWidthPx = computed(() =>
  Math.ceil(editionStore.totalDistanceM * PX_PER_METER),
)

/**
 * Largeur visible du viewport (px), mesurée au ResizeObserver.
 * Sert à décider si la timeline remplit toute la largeur ou doit être
 * alignée à droite (trace courte).
 */
const viewportWidthPx = ref(0)

/**
 * `true` si la timeline est plus courte que le viewport : on l'aligne alors
 * à droite (au lieu de la laisser collée à gauche).
 */
const alignRight = computed(
  () => viewportWidthPx.value > 0 && timelineWidthPx.value < viewportWidthPx.value,
)

// --- Auto-scroll (rAF continue pendant le playback) ---

/**
 * Indique si l'utilisateur est en train de défiler manuellement. Pendant ce
 * temps, l'auto-scroll est suspendu.
 */
let userScrolling = false
let userScrollTimer: ReturnType<typeof setTimeout> | null = null

/**
 * Dernière valeur de scrollLeft que NOUS avons assignée programmatiquement.
 * Permet de distinguer un event `scroll` déclenché par notre rAF (valeur
 * identique) d'un scroll utilisateur réel (valeur différente).
 *
 * On ne peut pas utiliser un simple flag booléen levé autour de l'assignation
 * car l'event `scroll` est différé (asynchrone) : il se déclenche APRÈS la
 * frame courante, quand le flag est déjà revenu à false.
 */
let lastProgrammaticScrollLeft = -1

function suspendAutoScroll() {
  userScrolling = true
  if (userScrollTimer) clearTimeout(userScrollTimer)
  userScrollTimer = setTimeout(() => {
    userScrolling = false
  }, 1500)
}

/**
 * Défilement natif détecté sur le viewport. Ignore les scrolls que NOUS
 * déclenchons en comparant scrollLeft à la dernière valeur programmatique.
 * Seul un scroll utilisateur réel (valeur différente) suspend l'auto-scroll.
 */
function onManualScroll() {
  const vp = viewportEl.value
  if (vp && Math.abs(vp.scrollLeft - lastProgrammaticScrollLeft) < 1) return
  suspendAutoScroll()
}

/**
 * Molette : convertit le défilement vertical en défilement horizontal (la
 * timeline n'a pas de contenu vertical). passive car on ne fait que lire
 * deltaY et modifier scrollLeft (pas de preventDefault).
 */
function onWheel(event: WheelEvent) {
  if (event.deltaY !== 0 && viewportEl.value) {
    viewportEl.value.scrollLeft += event.deltaY
    suspendAutoScroll()
  }
}

/**
 * Identifiant de la boucle requestAnimationFrame de scroll, ou null si
 * inactive. Une seule boucle tourne à la fois, démarrée/arrêtée selon
 * l'état de lecture du store.
 */
let scrollRafId: number | null = null

/**
 * Applique le scroll directement (sans interpolation) : scrollLeft =
 * max(0, cursorX - viewport*0.3). Le curseur rouge est maintenu à ~30% du
 * viewport depuis le bord gauche.
 *
 * Sans lerp ni epsilon : le scroll suit le curseur **exactement** à chaque
 * frame, exactement comme applyInterpolatedState fait un jumpTo. C'est le
 * playback lui-même (rAF du store, ~60 fps) qui pilote la fluidité.
 */
function applyAutoScroll() {
  const vp = viewportEl.value
  if (!vp || userScrolling) return
  if (vp.clientWidth <= 0) return
  let target: number
  if (timelineWidthPx.value <= vp.clientWidth) {
    target = 0
  } else {
    target = Math.max(0, cursorX.value - vp.clientWidth * 0.3)
  }
  // Comparaison avant affectation pour éviter des events scroll inutiles
  // quand la position n'a pas bougé.
  if (Math.abs(vp.scrollLeft - target) >= 1) {
    vp.scrollLeft = target
    // Mémoriser la valeur assignée pour que l'event `scroll` différé qui
    // en découle soit reconnu comme programmatique par onManualScroll.
    lastProgrammaticScrollLeft = target
  }
}

/** Callback d'une frame de la boucle de scroll continue. */
function onScrollRaf() {
  scrollRafId = null
  applyAutoScroll()
  // Relancer tant que la lecture est en cours.
  if (editionStore.isPlaying) {
    scrollRafId = requestAnimationFrame(onScrollRaf)
  }
}

/** Démarre la boucle de scroll continue (si inactive). */
function startScrollLoop() {
  if (scrollRafId !== null) return
  scrollRafId = requestAnimationFrame(onScrollRaf)
}

/** Arrête la boucle de scroll continue (si active). */
function stopScrollLoop() {
  if (scrollRafId !== null) {
    cancelAnimationFrame(scrollRafId)
    scrollRafId = null
  }
}

// --- Données dérivées du store ---

const totalDistanceM = computed(() => editionStore.totalDistanceM)
const currentDistanceM = computed(() => editionStore.currentDistanceM)
const progressRatio = computed(() => editionStore.progressRatio)

/**
 * Couleur du curseur d'avancement au format `rgba()` (SVG fill), depuis le
 * paramètre Edition.Couleurs.curseur (#RRGGBBAA).
 */
const cursorColorRgba = computed(
  () => hexToRgbaString(editionStore.cursorColor) || '#FF9800',
)

/** Largeur de la jauge jaune (px). */
const progressWidthPx = computed(() =>
  Math.max(0, timelineWidthPx.value * progressRatio.value),
)

/** Position X du curseur rouge (px). */
const cursorX = computed(() => currentDistanceM.value * PX_PER_METER)

/** Couleurs des zones des ticks RdV (Material Design). */
const RDV_DEFAULT_COLOR = '#4CAF50' // vert : valeur par défaut (pitch ET zoom)
const RDV_PITCH_COLOR = '#FF9800'   // orange : pitch ≠ défaut
const RDV_ZOOM_COLOR = '#F44336'    // rouge : zoom ≠ défaut

/** Orange des pauses caméra (même charte que la toolbar et le ViewPort). */
const PAUSE_COLOR = '#FF9800'

/** Bleu des étiquettes SVG (même charte que la toolbar et le ViewPort). */
const LABEL_COLOR = '#2196F3'
/** Largeur minimale (px) du rectangle d'une étiquette sans fenêtre. */
const LABEL_MIN_WIDTH = 6
/** Largeur (px) du tick d'ancre d'une étiquette. */
const LABEL_ANCHOR_WIDTH = 3
/** Hauteur (px) d'une piste verticale de rectangle d'étiquette. */
const LABEL_LANE_HEIGHT = 8
/** Espacement (px) entre deux pistes de rectangles d'étiquette. */
const LABEL_LANE_GAP = 1
/** Nombre maximal de pistes tenant dans la zone RdV. */
const LABEL_MAX_LANES = 3

/**
 * Ticks des Points de RdV (keyframes) avec X pré-calculé et les valeurs caméra
 * (zoom / pitch) — la zone supérieure du tick code le zoom, la zone inférieure
 * le pitch (couleur ≠ défaut).
 */
const keyframeTicks = computed(() => {
  const kf = editionStore.keyframeSet?.keyframes ?? []
  return kf.map(k => ({
    distance_from_start_m: k.distance_from_start_m,
    x: k.distance_from_start_m * PX_PER_METER,
    zoom: k.cam.zoom,
    pitch: k.cam.pitch,
  }))
})

/** Traits des pauses caméra (orange), positionnés à leur distance. */
const pauseTicks = computed(() =>
  editionStore.activePauses.map(p => ({
    distance: p.distance_from_start_m,
    x: p.distance_from_start_m * PX_PER_METER,
    label: p.duration_s === 0 ? 'Pause · ∞' : `Pause · ${p.duration_s} s`,
  })),
)

/** Position X de la pause sous le curseur (mise en évidence), ou null. */
const currentPauseX = computed(() => {
  const pause = editionStore.currentPause
  return pause ? pause.distance_from_start_m * PX_PER_METER : null
})

/** Identifiant de l'étiquette sous le curseur (mise en évidence), ou null. */
const currentLabelId = computed(() => editionStore.currentLabel?.id ?? null)

/**
 * Rectangles des étiquettes : fenêtre `[ancre − pré, ancre + post]` bornée à
 * la trace, centrée sur l'ancre (largeur minimale pour une fenêtre nulle).
 *
 * Les rectangles n'occupent qu'une **piste** de la zone RdV : plusieurs
 * fenêtres qui se chevauchent sont réparties verticalement (glouton par début
 * croissant), et le fond prend la **couleur de l'étiquette** (dégradé du SVG).
 */
const labelRects = computed(() => {
  const total = totalDistanceM.value
  const maxX = timelineWidthPx.value

  const items = editionStore.activeLabels
    .map(label => {
      const fromM = Math.max(0, label.distance_from_start_m - label.pre_m)
      const toM = Math.min(total, label.distance_from_start_m + label.post_m)
      return { label, fromM, toM }
    })
    .sort((a, b) => a.fromM - b.fromM)

  // Répartition verticale : chaque rectangle prend la première piste dont la
  // dernière fenêtre est terminée avant son début.
  const laneEnds: number[] = []
  return items.map(item => {
    let lane = laneEnds.findIndex(end => end <= item.fromM)
    if (lane === -1) {
      lane = laneEnds.length
      laneEnds.push(0)
    }
    laneEnds[lane] = item.toM

    const label = item.label
    const spanX = Math.max(0, (item.toM - item.fromM) * PX_PER_METER)
    const width = Math.max(LABEL_MIN_WIDTH, spanX)
    const rawX = item.fromM * PX_PER_METER + (spanX - width) / 2
    const svg = labelsStore.cachedSvg(label.folder, label.base, label.orientation)
    const laneIndex = lane % LABEL_MAX_LANES

    return {
      id: label.id,
      distance: label.distance_from_start_m,
      anchorX: label.distance_from_start_m * PX_PER_METER,
      x: Math.max(0, Math.min(maxX - width, rawX)),
      width,
      y: rdvZoneY + laneIndex * (LABEL_LANE_HEIGHT + LABEL_LANE_GAP),
      height: LABEL_LANE_HEIGHT,
      color: (svg && extractLabelColor(svg)) || LABEL_COLOR,
      current: label.id === currentLabelId.value,
      label:
        `${label.base} · ${label.orientation} · ` +
        `−${label.pre_m} m / +${label.post_m} m · ${label.zoom_pct} %`,
    }
  })
})

/**
 * Rectangles de changement de cap **entre deux ticks RdV consécutifs** (du bord
 * droit du tick de départ au bord gauche du tick d'arrivée), pour **tous** les
 * segments. Couleur = sens (teal horaire / deep-purple anti-horaire) ;
 * **épaisseur** (hauteur, ancrée au bas de la zone RdV) = intensité : trait
 * 2 px sous le seuil, puis +2 px par bande de 30 °/km. Tooltip SVG au survol.
 */
const headingChangeRects = computed(() => {
  const threshold = editionStore.headingChangeThresholdDegPerKm
  return editionStore.headingChanges.map(h => {
    const height = headingChangeThickness(h.rateDegPerKm, threshold)
    const delta = h.deltaDeg
    const sign = delta > 0 ? '+' : ''
    return {
      x: h.fromDistanceM * PX_PER_METER + RDV_WIDTH / 2,
      width: Math.max(
        0,
        (h.toDistanceM - h.fromDistanceM) * PX_PER_METER - RDV_WIDTH,
      ),
      height,
      y: rdvZoneY + rdvZoneHeight - height,
      color: ROTATION_BASE_COLORS[h.direction],
      title:
        `Δcap ${sign}${delta.toFixed(0)}° · ${(h.distM / 1000).toFixed(2)} km · ` +
        `${h.rateDegPerKm.toFixed(0)} °/km ` +
        `(${h.direction === 'horaire' ? 'horaire' : 'anti-horaire'})`,
    }
  })
})

/**
 * Trait rouge des segments **non verrouillés** (état par défaut, modifiables),
 * en haut de la zone RdV. Un segment verrouillé (validation ou bascule
 * manuelle) n'a plus de trait rouge.
 */
const unlockedSegmentRects = computed(() => {
  const locked = editionStore.lockedSegmentFromDistances
  return editionStore.headingChanges
    .filter(h => !locked.has(h.fromDistanceM))
    .map(h => ({
      x: h.fromDistanceM * PX_PER_METER + RDV_WIDTH / 2,
      width: Math.max(
        0,
        (h.toDistanceM - h.fromDistanceM) * PX_PER_METER - RDV_WIDTH,
      ),
    }))
})

/** Trait cyan des segments hérités **et validés** sur la principale. */
const inheritedSegmentRects = computed(() =>
  editionStore.headingChanges
    .filter(
      h =>
        editionStore.isSegmentInherited(h.fromDistanceM) &&
        editionStore.isSegmentLocked(h.fromDistanceM),
    )
    .map(h => ({
      x: h.fromDistanceM * PX_PER_METER + RDV_WIDTH / 2,
      width: Math.max(
        0,
        (h.toDistanceM - h.fromDistanceM) * PX_PER_METER - RDV_WIDTH,
      ),
    })),
)

/** Largeur (px) du trait bleu des segments signalés (Entrée / clic carte). */
const MARK_WIDTH = 2

/**
 * Traits bleus de validation : un trait vertical par marque **persistée** dans
 * le fichier keyframes (`Keyframe.marks`), positionné à la distance du curseur
 * d'avancement au moment de la pose (plusieurs par segment). Un segment
 * verrouillé n'a plus de marques (`lockSegment` les supprime).
 */
const markedSegmentRects = computed(() => {
  const marks: { x: number }[] = []
  for (const kf of editionStore.keyframeSet?.keyframes ?? []) {
    for (const m of kf.marks ?? []) {
      marks.push({ x: m * PX_PER_METER })
    }
  }
  return marks
})

/**
 * Repères tous les 10 km (ligne verticale dans la barre + libellé graduation).
 * Chaque repère est cliquable pour seek direct.
 */
const kmMarks = computed(() => {
  const total = totalDistanceM.value
  if (total <= 0) return []
  const marks: { distance: number; x: number; label: string; anchor: string }[] = []
  for (let d = 0; d <= total; d += KM_MARK_STEP_M) {
    marks.push({
      distance: d,
      x: d * PX_PER_METER,
      label: `${Math.round(d / 1000)} km`,
      anchor: 'middle',
    })
  }
  const last = marks[marks.length - 1]
  if (last && last.distance < total) {
    marks.push({
      distance: total,
      x: total * PX_PER_METER,
      label: `${(total / 1000).toFixed(1)} km`,
      anchor: 'end',
    })
  }
  // Premier repère (km 0, en bordure gauche) : aligné à gauche pour rester visible.
  if (marks.length > 0) marks[0].anchor = 'start'
  // Dernier repère (bordure droite) : aligné à droite pour rester visible.
  const lastMark = marks[marks.length - 1]
  if (lastMark) lastMark.anchor = 'end'

  // Éviter le chevauchement en fin de timeline : si le total est à moins de
  // 2,5 km (KM_MARK_STEP_M / 4) de la dernière dizaine (hors km 0), on retire
  // cette dernière dizaine (son libellé chevaucherait celui du total).
  if (marks.length >= 2) {
    const penultimate = marks[marks.length - 2]
    if (penultimate && penultimate.distance > 0 &&
        total - penultimate.distance < KM_MARK_STEP_M / 4) {
      marks.splice(marks.length - 2, 1)
    }
  }
  return marks
})

// --- Tooltip de survol + clic ---

const tooltip = ref({ visible: false, x: 0, text: '' })

/**
 * Convertit un clientX (écran) en coordonnée X de la timeline via la matrice
 * native du SVG (getScreenCTM). Robuste face au scroll DOM, au scaling et
 * au positionnement, quel que soit l'état du scroll.
 */
function clientXToTimelineX(clientX: number): number {
  const svg = svgEl.value
  if (!svg) return 0
  const ctm = svg.getScreenCTM()
  if (!ctm) return 0
  const pt = svg.createSVGPoint()
  pt.x = clientX
  pt.y = 0
  const transformed = pt.matrixTransform(ctm.inverse())
  return Math.max(0, Math.min(timelineWidthPx.value, transformed.x))
}

function timelineXToDistance(x: number): number {
  return Math.max(0, Math.min(totalDistanceM.value, x / PX_PER_METER))
}

function onMouseMove(event: MouseEvent) {
  const x = clientXToTimelineX(event.clientX)
  const dist = timelineXToDistance(x)
  tooltip.value = { visible: true, x, text: formatTooltip(dist) }
}

function onMouseLeave() {
  tooltip.value.visible = false
}

function formatTooltip(distanceM: number): string {
  const km = (distanceM / 1000).toFixed(2)
  const alt = editionStore.altitudeAtDistance(distanceM)
  if (alt !== null) {
    return `${km} km · ${Math.round(alt).toLocaleString('fr-FR')} m`
  }
  return `${km} km`
}

// --- Interactions clic ---

/**
 * Distance en dessous de laquelle un clic est considéré comme « sur » un
 * keyframe (moitié du pas d'échantillonnage). Au-delà, simple seek.
 */
const KEYFRAME_HIT_TOLERANCE_M = 500

/**
 * Délai (ms) pour distinguer un clic simple d'un double-clic : le seek du clic
 * est différé de ce délai ; si un second clic arrive avant, il est annulé
 * (le double-clic bascule le verrou **sans bouger le curseur d'avancement**).
 */
const DBLCLICK_DELAY_MS = 250

/** Timer du clic simple différé (annulé si un double-clic suit). */
let singleClickTimer: ReturnType<typeof setTimeout> | null = null

/**
 * Clic sur la timeline : **diffère** le seek de `DBLCLICK_DELAY_MS` pour ne pas
 * bouger le curseur d'avancement quand le clic fait partie d'un double-clic
 * (bascule de verrou). Un second clic avant l'échéance annule le seek en cours.
 */
function onTimelineClick(event: MouseEvent) {
  if (singleClickTimer) clearTimeout(singleClickTimer)
  const clientX = event.clientX
  singleClickTimer = setTimeout(() => {
    singleClickTimer = null
    performTimelineSeek(clientX)
  }, DBLCLICK_DELAY_MS)
}

/** Seek au point cliqué + sélection du keyframe le plus proche s'il est atteint. */
function performTimelineSeek(clientX: number) {
  const x = clientXToTimelineX(clientX)
  const dist = timelineXToDistance(x)
  editionStore.seekToDistance(dist)

  // En modes pauses / étiquettes, la timeline ne montre pas les keyframes :
  // pas de sélection.
  if (editionStore.pauseMode || editionStore.labelMode) return

  // Sélectionner le keyframe le plus proche si le clic tombe dessus.
  const kfs = editionStore.keyframeSet?.keyframes ?? []
  let nearest: (typeof kfs)[number] | null = null
  let nearestGap = Infinity
  for (const kf of kfs) {
    const gap = Math.abs(kf.distance_from_start_m - dist)
    if (gap < nearestGap) {
      nearestGap = gap
      nearest = kf
    }
  }
  if (nearest && nearestGap <= KEYFRAME_HIT_TOLERANCE_M) {
    editionStore.selectKeyframe(nearest.distance_from_start_m)
  }
}

/**
 * Clic sur un trait de pause : seek exact sur sa distance. Le clic est stoppé
 * pour ne pas déclencher le seek différé de la timeline (qui viserait la
 * position du pointeur, pas la pause).
 */
function onPauseClick(distanceM: number) {
  if (singleClickTimer) {
    clearTimeout(singleClickTimer)
    singleClickTimer = null
  }
  editionStore.seekToDistance(distanceM)
}

// --- Étiquettes : glisser le rectangle pour déplacer l'ancre ---

/** État d'un glisser de rectangle d'étiquette en cours. */
interface LabelDragState {
  id: string
  startX: number
  startDistance: number
  moved: boolean
}

let labelDrag: LabelDragState | null = null

/** Démarre le glisser d'une étiquette (ou un simple clic si aucun mouvement). */
function onLabelDragStart(event: MouseEvent, id: string, distanceM: number) {
  if (event.button !== 0) return
  event.preventDefault()
  if (singleClickTimer) {
    clearTimeout(singleClickTimer)
    singleClickTimer = null
  }
  labelDrag = { id, startX: event.clientX, startDistance: distanceM, moved: false }
  window.addEventListener('mousemove', onLabelDragMove)
  window.addEventListener('mouseup', onLabelDragEnd)
}

/** Déplace l'ancre de l'étiquette glissée (snap au mètre, auto-persisté). */
function onLabelDragMove(event: MouseEvent) {
  const drag = labelDrag
  if (!drag) return
  if (!drag.moved && Math.abs(event.clientX - drag.startX) < 3) return
  drag.moved = true
  const x = clientXToTimelineX(event.clientX)
  labelsStore.moveLabel(drag.id, Math.round(timelineXToDistance(x)))
}

/** Termine le glisser ; un simple clic (sans mouvement) seek sur l'ancre. */
function onLabelDragEnd() {
  const drag = labelDrag
  labelDrag = null
  window.removeEventListener('mousemove', onLabelDragMove)
  window.removeEventListener('mouseup', onLabelDragEnd)
  if (drag && !drag.moved) editionStore.seekToDistance(drag.startDistance)
}

// --- Double-clic : bascule du verrou d'un segment ---

/** Segment (bornes de distance) contenant `dist`, ou null. */
function findSegmentAt(dist: number): { fromDistanceM: number } | null {
  const changes = editionStore.headingChanges
  for (const h of changes) {
    if (dist >= h.fromDistanceM && dist < h.toDistanceM) {
      return { fromDistanceM: h.fromDistanceM }
    }
  }
  // Fin de trace : clamp au dernier segment.
  const last = changes[changes.length - 1]
  if (last && dist >= last.toDistanceM) return { fromDistanceM: last.fromDistanceM }
  return null
}

/**
 * Double-clic sur un segment de la timeline : **bascule** l'état du verrou
 * (Verrouiller si déverrouillé, Déverrouiller si verrouillé), sans passer par
 * un menu. Le curseur d'avancement **ne bouge pas** : le seek des clics
 * constituants est annulé ici.
 */
function onTimelineDblClick(event: MouseEvent) {
  if (singleClickTimer) {
    clearTimeout(singleClickTimer)
    singleClickTimer = null
  }
  // En modes pauses / étiquettes, la timeline ne montre pas les segments de
  // keyframes : le double-clic de verrouillage n'a pas de cible.
  if (editionStore.pauseMode || editionStore.labelMode) return
  const x = clientXToTimelineX(event.clientX)
  const dist = timelineXToDistance(x)
  const seg = findSegmentAt(dist)
  if (!seg) return
  // Un segment hérité ne se bascule pas directement : confirmation explicite.
  if (editionStore.isSegmentInherited(seg.fromDistanceM)) {
    emit('request-inherited-unlock', seg.fromDistanceM)
    return
  }
  editionStore.toggleSegmentLock(seg.fromDistanceM)
}

// --- Watchers ---

// Boucle de scroll : démarre en lecture, s'arrête en pause (comme la boucle
// applyInterpolatedState du EditionMap). Pendant la pause, un scroll
// ponctuel est appliqué via le watcher currentTimeMs ci-dessous.
watch(
  () => editionStore.isPlaying,
  (playing) => {
    if (playing) startScrollLoop()
    else stopScrollLoop()
  },
)

// En pause (seek, positionnement initial) : appliquer le scroll une fois
// quand le temps change. Pendant la lecture, la boucle rAF s'en charge déjà.
watch(
  () => editionStore.currentTimeMs,
  () => {
    if (!editionStore.isPlaying) applyAutoScroll()
  },
)

// Charge les SVG des étiquettes pour colorer leurs rectangles (couleur du
// dégradé de la bulle), quand le mode étiquettes est actif.
const labelSvgSignature = computed(() =>
  editionStore.activeLabels
    .map(label => `${label.folder}|${label.base}|${label.orientation}`)
    .join(';'),
)
watch(
  [labelSvgSignature, () => editionStore.labelMode],
  () => {
    if (!editionStore.labelMode) return
    for (const label of editionStore.activeLabels) {
      void labelsStore.loadEtiquetteSvg(
        label.folder,
        label.base,
        label.orientation,
      )
    }
  },
  { immediate: true },
)

// --- Cycle de vie ---

onMounted(() => {
  if (viewportEl.value) {
    viewportEl.value.addEventListener('scroll', onManualScroll, { passive: true })
  }

  if (viewportEl.value) {
    resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        viewportWidthPx.value = entry.contentRect.width
      }
    })
    resizeObserver.observe(viewportEl.value)
  }

  watch(
    isCurrentTraceLoaded,
    async (loaded) => {
      if (loaded) {
        // Nouvelle trace : stopper la boucle et réinitialiser le scroll.
        stopScrollLoop()
        if (viewportEl.value) viewportEl.value.scrollLeft = 0
        await nextTick()
        applyAutoScroll()
        // Si déjà en lecture, redémarrer la boucle.
        if (editionStore.isPlaying) startScrollLoop()
      }
    },
    { immediate: true },
  )
})

onUnmounted(() => {
  stopScrollLoop()
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
  if (viewportEl.value) {
    viewportEl.value.removeEventListener('scroll', onManualScroll)
  }
  if (userScrollTimer) clearTimeout(userScrollTimer)
  if (singleClickTimer) {
    clearTimeout(singleClickTimer)
    singleClickTimer = null
  }
  labelDrag = null
  window.removeEventListener('mousemove', onLabelDragMove)
  window.removeEventListener('mouseup', onLabelDragEnd)
})
</script>

<style scoped>
.progress-graph {
  width: 100%;
  padding: 0 12px;
  /* Hauteur = SVG (78px) + petit padding vertical. */
  height: 82px;
}

.progress-viewport {
  width: 100%;
  height: 100%;
  overflow-x: auto;
  overflow-y: hidden;
  /* Flex pour permettre l'alignement à droite du contenu court (margin auto). */
  display: flex;
  /* Scrollbar masquée (scroll auto + molette conservés) */
  scrollbar-width: none;
  -ms-overflow-style: none;
}

/* Scrollbar masquée (WebKit) */
.progress-viewport::-webkit-scrollbar {
  display: none;
}

.progress-content {
  height: 100%;
  position: relative;
  flex-shrink: 0; /* ne pas compresser la timeline dans le flex */
}

/* Timeline plus courte que le viewport : alignée à droite. */
.progress-content.content-right {
  margin-left: auto;
}

.progress-graph-svg {
  display: block;
  cursor: pointer;
}

/* Curseur pointeur sur les ticks RdV pour signaler qu'ils sont cliquables */
.rdv-tick {
  cursor: pointer;
}
.rdv-tick:hover {
  fill: #2196F3;
}

/* Trait de pause caméra : cliquable, éclairci au survol. */
.pause-tick {
  cursor: pointer;
}
.pause-tick:hover {
  fill: #FFB74D;
}
.pause-tick-hit {
  cursor: pointer;
}

/* Repères 10 km : zone de clic élargie + curseur pointer */
.km-mark-hit {
  cursor: pointer;
}
</style>
