<template>
  <div v-if="editionStore.hasKeyframes" class="camera-editor">
    <!-- Cible éditable : point de RdV (mode normal) ou pause (mode pauses). -->
    <template v-if="editCam">
      <!-- Croix de visée bleue au centre de l'écran (Cible ON ou télécommande). -->
      <div v-if="targetingMode || editionStore.remoteTargeting" class="crosshair" />

      <!-- Bloc droit : switch Cible (à gauche) + sliders Pitch/Zoom (à droite) -->
      <div class="right-stack">
        <!-- Badge verrou : le keyframe borde un segment verrouillé (non modifiable).
             Icône de branche quand le segment est hérité de la trace principale. -->
        <div
          v-if="isLocked"
          class="lock-badge"
          :title="
            isCurrentKeyframeInherited
              ? 'Validé sur la trace principale — hérité (détachement par confirmation)'
              : 'Keyframe verrouillé (segment validé) — non modifiable'
          "
        >
          <v-icon size="small">
            {{ isCurrentKeyframeInherited ? 'mdi-source-branch' : 'mdi-lock' }}
          </v-icon>
        </div>

        <!-- Switch mode visée (hors du bloc sliders pour ne pas être étiré) -->
        <div class="switch-col">
          <span class="slider-label">Cible</span>
          <v-switch
            v-model="targetingMode"
            color="primary"
            hide-details
            density="compact"
            class="target-switch"
            :disabled="isLocked"
          />
          <span class="slider-value">{{ targetingMode ? 'ON' : 'OFF' }}</span>
        </div>

        <div class="sliders-block">
          <div
            class="slider-col"
            @wheel.prevent="!isLocked && onSliderWheel($event, 'pitch')"
          >
            <span class="slider-label">Pitch</span>
            <div
              ref="pitchTrackEl"
              class="vs-track"
              :class="{ 'vs-default': isPitchDefault, 'vs-locked': isLocked }"
              @mousedown="!isLocked && onSliderStart($event, 'pitch')"
              @dblclick="!isLocked && resetPitch()"
            >
              <div class="vs-fill" :style="{ height: pitchFillPct + '%' }" />
              <div class="vs-thumb" :style="{ bottom: pitchFillPct + '%' }" />
            </div>
            <span
              class="slider-value"
              :class="{ 'value-modified': !isPitchDefault }"
              :title="isPitchDefault ? undefined : `Clic pour remettre ${editionStore.defaultPitch}°`"
              @click="!isPitchDefault && !isLocked && resetPitch()"
            >
              {{ pitchModel?.toFixed(0) }}°
            </span>
          </div>
          <div
            class="slider-col"
            @wheel.prevent="!isLocked && onSliderWheel($event, 'zoom')"
          >
            <span class="slider-label">Zoom</span>
            <div
              ref="zoomTrackEl"
              class="vs-track"
              :class="{ 'vs-default': isZoomDefault, 'vs-locked': isLocked }"
              @mousedown="!isLocked && onSliderStart($event, 'zoom')"
              @dblclick="!isLocked && resetZoom()"
            >
              <div class="vs-fill" :style="{ height: zoomFillPct + '%' }" />
              <div class="vs-thumb" :style="{ bottom: zoomFillPct + '%' }" />
            </div>
            <span
              class="slider-value"
              :class="{ 'value-modified': !isZoomDefault }"
              :title="isZoomDefault ? undefined : `Clic pour remettre ${editionStore.defaultZoom.toFixed(1)}`"
              @click="!isZoomDefault && !isLocked && resetZoom()"
            >
              {{ zoomModel?.toFixed(1) }}
            </span>
          </div>
          <!-- Timer de la pause : 0 = infinie (affiché ∞). -->
          <div
            v-if="isEditingPause"
            class="slider-col"
            @wheel.prevent="onSliderWheel($event, 'timer')"
          >
            <span class="slider-label">Timer</span>
            <div
              ref="timerTrackEl"
              class="vs-track"
              :class="{ 'vs-default': isTimerDefault }"
              @mousedown="onSliderStart($event, 'timer')"
              @dblclick="resetTimer()"
            >
              <div class="vs-fill" :style="{ height: timerFillPct + '%' }" />
              <div class="vs-thumb" :style="{ bottom: timerFillPct + '%' }" />
            </div>
            <span
              class="slider-value"
              :class="{ 'value-modified': !isTimerDefault }"
              :title="isTimerDefault ? undefined : `Clic pour remettre ${DEFAULT_PAUSE_DURATION_S} s`"
              @click="!isTimerDefault && resetTimer()"
            >
              {{ timerModel === 0 ? '∞' : `${timerModel} s` }}
            </span>
          </div>
        </div>
      </div>

      <!-- CompassBandeau (coin inférieur droit) : cap ±90°, drag + molette -->
      <div
        ref="compassEl"
        class="compass-bandeau"
        :class="{ 'vs-locked': isLocked }"
        @mousedown="!isLocked && onCompassDragStart($event)"
        @wheel.prevent="!isLocked && onCompassWheel($event)"
      >
        <div class="compass-tick" />
        <div
          class="compass-strip"
          :style="{ transform: `translateX(${compassTranslateX}px)` }"
        >
          <template v-for="mark in compassMarks" :key="mark.deg">
            <span
              class="compass-mark"
              :class="{ 'compass-mark-major': mark.major }"
              :style="{ left: mark.x + 'px' }"
            >
              {{ mark.label }}
            </span>
          </template>
        </div>
      </div>
    </template>

    <!--
      Barre du bas (droite) : HUD distance à gauche + boutons d'action à
      droite. Visible dans les deux modes (sur RdV et hors RdV).
    -->
    <div class="bottom-bar">
      <DistanceHud />
      <!-- Mode pauses : ajouter / supprimer la pause sous le curseur -->
      <div v-if="isPauseMode" class="pause-actions">
        <template v-if="isEditingPause">
          <v-btn
            v-if="pauseDirty"
            size="small"
            color="primary"
            variant="flat"
            prepend-icon="mdi-undo"
            title="Annuler les modifications"
            @click="cancelPauseEdits"
          >
            Annuler
          </v-btn>
          <v-btn
            v-if="pauseDirty"
            size="small"
            color="#FF9800"
            variant="flat"
            prepend-icon="mdi-content-save"
            title="Enregistrer les modifications de la pause"
            @click="savePauseEdits"
          >
            Modifier la pause
          </v-btn>
          <v-btn
            v-else
            size="small"
            color="error"
            variant="flat"
            prepend-icon="mdi-delete"
            title="Supprimer la pause"
            @click="removePauseHere"
          >
            Supprimer la pause
          </v-btn>
        </template>
        <v-btn
          v-else
          size="small"
          color="#FF9800"
          variant="flat"
          prepend-icon="mdi-plus"
          title="Ajouter une pause à la position du curseur"
          @click="addPauseHere"
        >
          Ajouter une pause
        </v-btn>
      </div>
      <!-- Mode 1 : hors RdV → bouton Ajouter -->
      <div v-else-if="!isOnRdv" class="add-rdv">
        <v-btn
          size="small"
          color="primary"
          variant="flat"
          prepend-icon="mdi-plus"
          :disabled="isCurrentSegmentLocked"
          :title="
            isCurrentSegmentLocked
              ? 'Segment verrouillé — ajout de keyframe impossible'
              : 'Ajouter un point de RdV'
          "
          @click="addKeyframeHere"
        >
          Ajouter un point de RdV
        </v-btn>
      </div>
      <!-- Mode 2 : sur RdV → Undo / Supprimer / Sauvegarder -->
      <div v-else class="kf-actions">
        <v-btn
          size="small"
          variant="text"
          color="white"
          :disabled="!dirty || isCurrentKeyframeLocked"
          title="Annuler les modifications"
          @click="undoKeyframe"
        >
          <v-icon>mdi-undo</v-icon>
          <span class="action-label">Undo</span>
        </v-btn>
        <v-btn
          size="small"
          color="error"
          variant="text"
          :disabled="isStartKeyframe || isCurrentKeyframeDeleteLocked"
          :title="
            isStartKeyframe
              ? 'Le point de départ (km 0) ne peut pas être supprimé'
              : isCurrentKeyframeDeleteLocked
                ? 'Keyframe bordant un segment validé — suppression impossible'
                : 'Supprimer ce point de RdV'
          "
          @click="removeKeyframeHere"
        >
          <v-icon>mdi-delete</v-icon>
          <span class="action-label">Supprimer</span>
        </v-btn>
        <v-btn
          size="small"
          color="primary"
          variant="flat"
          :disabled="!dirty"
          title="Sauvegarder les modifications"
          @click="saveKeyframe"
        >
          <v-icon>mdi-content-save</v-icon>
          <span class="action-label">Sauvegarder</span>
        </v-btn>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * Composant B — Édition des keyframes (spec « Interface de contrôle MapBox »).
 *
 * L'affichage est **piloté par la position de lecture** (`currentKeyframe`) :
 *   - le curseur n'est **pas sur un point de RdV** → un seul bouton
 *     « Ajouter un point de RdV » ;
 *   - le curseur est **sur un point de RdV** → widgets d'édition (switch
 *     Cible, sliders Pitch/Zoom, CompassBandeau) + barre d'actions
 *     (Undo / Supprimer / Sauvegarder).
 *
 * Widgets de manipulation directe, pour un usage exclusif à la souris :
 *   - **Switch Cible** : passe le pitch à 0° (vue du dessus), affiche une
 *     croix bleue au centre et permet de déplacer le point observé
 *     (cam.lng/lat) en drag & drop sur toute la carte.
 *   - **PitchSlider** / **ZoomSlider** : sliders verticaux (bord droit).
 *   - **CompassBandeau** : bandeau horizontal (coin bas droit) — drag
 *     horizontal et molette (±1°) pour le cap. Le cap courant reste centré
 *     sur le repère central fixe (trait rouge) ; la bande défile en continu.
 *
 * La sauvegarde est **explicite** : toute modification marque l'état
 * `dirty` (bouton Sauvegarder dégrisé) ; le bouton Sauvegarder persiste
 * (`saveKeyframes`), le bouton Undo restaure l'état précédent.
 *
 * **Mode pauses** (`editionStore.pauseMode`) : la cible éditée est la pause
 * sous le curseur (jamais un keyframe). Les mêmes widgets s'appliquent
 * (Cible, Pitch, Zoom, Cap) avec un curseur **Timer** supplémentaire
 * (0..60 s, 0 = ∞). Les réglages d'une pause existante sont **staged** : le
 * bouton « Modifier la pause » (orange) les enregistre, « Annuler » restaure
 * l'état d'arrivée, et l'on revient ensuite à « Supprimer la pause ».
 * Quitter la pause ou le mode avec des réglages non enregistrés les annule.
 * Aucune notion de verrou sur une pause.
 */
import { computed, ref, watch, onUnmounted } from 'vue'
import type { CamState } from '../../algorithms/keyframeGenerator'
import {
  DEFAULT_PAUSE_DURATION_S,
  PAUSE_MAX_DURATION_S,
  clampPauseDuration,
  type TracePause,
} from '../../algorithms/pauses'
import { useEditionStore } from '../../stores/edition'
import { usePausesStore } from '../../stores/pauses'
import { useEditionMap } from '../../composables/useEditionMap'
import {
  applyBearing as applyBearingCommand,
  applyPitch as applyPitchCommand,
  applyZoom as applyZoomCommand,
} from '../../composables/editionCameraCommands'
import {
  applyPauseBearing as applyPauseBearingCommand,
  applyPausePitch as applyPausePitchCommand,
  applyPauseZoom as applyPauseZoomCommand,
} from '../../composables/editionPauseCommands'
import DistanceHud from './DistanceHud.vue'

const editionStore = useEditionStore()
const pausesStore = usePausesStore()
const { map } = useEditionMap()

/** Instantané des réglages d'une pause avant modification (annulation). */
interface PauseBaseline {
  distance: number
  cam: CamState
  duration_s: number
}

// --- Point de RdV courant (dépend de la position du curseur) ---

const currentKeyframe = computed(() => editionStore.currentKeyframe)
const isOnRdv = computed(() => !!currentKeyframe.value)

/** Distance (m) du point de RdV courant, ou null hors RdV. */
const kfDistance = computed(() => currentKeyframe.value?.distance_from_start_m ?? null)

/** `true` si le point de RdV courant est le départ (km 0, non supprimable). */
const isStartKeyframe = computed(() => {
  const kfs = editionStore.keyframeSet?.keyframes ?? []
  return kfDistance.value !== null && kfDistance.value === kfs[0]?.distance_from_start_m
})

/**
 * `true` si la **caméra** du keyframe courant est figée : le segment qui en
 * part est validé (ou le keyframe est hérité). Les widgets d'édition sont
 * alors désactivés, quel que soit l'état du segment précédent.
 */
const isCurrentKeyframeLocked = computed(() => {
  const kf = currentKeyframe.value
  return kf ? editionStore.isKeyframeCamLocked(kf.distance_from_start_m) : false
})

/** `true` si le keyframe courant borde un segment verrouillé : non supprimable. */
const isCurrentKeyframeDeleteLocked = computed(() => {
  const kf = currentKeyframe.value
  return kf ? editionStore.isKeyframeLocked(kf.distance_from_start_m) : false
})

/** `true` si le keyframe courant est hérité de la trace principale. */
const isCurrentKeyframeInherited = computed(
  () => currentKeyframe.value?.inherited === true,
)

/** `true` si le segment courant (hors RdV) est verrouillé : ajout bloqué. */
const isCurrentSegmentLocked = computed(() => {
  const from = editionStore.currentSegmentFromDistance
  return from !== null && editionStore.isSegmentLocked(from)
})

// --- Cible de l'éditeur : keyframe (mode normal) ou pause (mode pauses) ---

/** Mode pauses actif : l'éditeur cible les pauses, pas les keyframes. */
const isPauseMode = computed(() => editionStore.pauseMode)

/** Pause sous le curseur, ou null. */
const currentPause = computed(() => editionStore.currentPause)

/** Pause effectivement éditée (mode pauses + pause sous le curseur). */
const isEditingPause = computed(() => isPauseMode.value && !!currentPause.value)

/**
 * Caméra éditée : celle de la pause en mode pauses, sinon celle du keyframe.
 * En mode pauses sans pause, aucune caméra n'est éditable (pas de repli sur un
 * keyframe, qui ne doit pas être modifié dans ce mode).
 */
const editCam = computed<CamState | null>(() => {
  if (isPauseMode.value) return currentPause.value?.cam ?? null
  return currentKeyframe.value?.cam ?? null
})

/** Distance (m) de la cible éditée (pause ou keyframe), ou null. */
const editDistance = computed<number | null>(() => {
  if (isPauseMode.value) return currentPause.value?.distance_from_start_m ?? null
  return kfDistance.value
})

/** `true` si la cible éditée est verrouillée (keyframes uniquement). */
const isLocked = computed(
  () => !isPauseMode.value && isCurrentKeyframeLocked.value,
)

/** Instantané de la pause courante avant la première modification. */
let pauseBaseline: PauseBaseline | null = null

/** `true` dès qu'un réglage de la pause courante attend un enregistrement. */
const pauseDirty = ref(false)

// --- Sliders Pitch / Zoom ---

const pitchModel = ref(60)
const zoomModel = ref(16)
const timerModel = ref(DEFAULT_PAUSE_DURATION_S)

/** Sync des sliders quand la cible éditée change (keyframe ou pause). */
watch(
  editCam,
  cam => {
    if (!cam) return
    pitchModel.value = cam.pitch
    zoomModel.value = cam.zoom
  },
  { immediate: true },
)

/** Sync du timer quand la pause éditée change ou que sa durée change. */
watch(
  () => (isPauseMode.value ? currentPause.value?.duration_s : undefined),
  duration => {
    if (typeof duration === 'number') timerModel.value = duration
  },
  { immediate: true },
)

/**
 * Changement de pause (ou sortie du mode) : une édition non enregistrée est
 * annulée, puis la nouvelle pause devient la référence d'édition.
 */
watch(
  () => (isPauseMode.value ? currentPause.value : null),
  pause => {
    if (pauseDirty.value) restorePauseBaseline()
    capturePauseBaseline(pause)
  },
  { immediate: true },
)

// --- Sauvegarde explicite / dirty / undo ---

/**
 * Instantané du `cam` du point de RdV courant, pris à l'arrivée sur le RdV
 * ou après une sauvegarde. Sert de référence au bouton Undo.
 */
let baselineCam: CamState | null = null

/** `true` dès qu'un paramètre du point de RdV courant a été modifié. */
const dirty = ref(false)

/** Capture la baseline à l'arrivée sur un nouveau point de RdV. */
watch(
  currentKeyframe,
  () => {
    const kf = currentKeyframe.value
    baselineCam = kf ? { ...kf.cam } : null
    dirty.value = false
  },
  { immediate: true },
)

/** Restaure l'état précédent (baseline) sur la carte et dans le keyframe. */
function undoKeyframe() {
  const kf = currentKeyframe.value
  if (!kf || !baselineCam) return
  editionStore.updateKeyframe(kf.distance_from_start_m, { ...baselineCam })
  applyCamToMap(baselineCam)
  dirty.value = false
}

/** Sauvegarde explicitement le jeu de keyframes et rafraîchit la baseline. */
function saveKeyframe() {
  editionStore.saveKeyframes()
  const kf = currentKeyframe.value
  baselineCam = kf ? { ...kf.cam } : null
  dirty.value = false
}

/** Applique un état caméra à la carte (pour Undo). */
function applyCamToMap(cam: CamState) {
  const m = map.value
  if (!m) return
  m.jumpTo({ center: [cam.lng, cam.lat], zoom: cam.zoom, bearing: cam.bearing, pitch: cam.pitch })
}

/** Ratio 0-100 (height %) du remplissage pour le slider custom. */
const pitchFillPct = computed(() => (pitchModel.value / 85) * 100)
const zoomFillPct = computed(() => (zoomModel.value / 22) * 100)
/** Ratio 0-100 (height %) du timer (0..60 s). */
const timerFillPct = computed(
  () => (timerModel.value / PAUSE_MAX_DURATION_S) * 100,
)

/** `true` si le pitch est sur sa valeur par défaut (paramètre Edition). */
const isPitchDefault = computed(() => pitchModel.value === editionStore.defaultPitch)
/** `true` si le zoom est sur sa valeur par défaut (paramètre Edition). */
const isZoomDefault = computed(() => zoomModel.value === editionStore.defaultZoom)
/** `true` si le timer est sur la durée par défaut d'une nouvelle pause. */
const isTimerDefault = computed(
  () => timerModel.value === DEFAULT_PAUSE_DURATION_S,
)

/** Remet le pitch à sa valeur par défaut (paramètre Edition). */
function resetPitch() {
  applySliderValue('pitch', editionStore.defaultPitch)
}

/** Remet le zoom à sa valeur par défaut (paramètre Edition). */
function resetZoom() {
  applySliderValue('zoom', editionStore.defaultZoom)
}

/** Remet le timer à la durée par défaut d'une nouvelle pause. */
function resetTimer() {
  applySliderValue('timer', DEFAULT_PAUSE_DURATION_S)
}

// --- Sliders verticaux customs (Pitch / Zoom) ---

const pitchTrackEl = ref<HTMLDivElement | null>(null)
const zoomTrackEl = ref<HTMLDivElement | null>(null)
const timerTrackEl = ref<HTMLDivElement | null>(null)

type SliderKind = 'pitch' | 'zoom' | 'timer'

let sliderDragging: SliderKind | null = null

/** Piste du slider demandé. */
function trackElement(kind: SliderKind): HTMLDivElement | null {
  if (kind === 'pitch') return pitchTrackEl.value
  if (kind === 'zoom') return zoomTrackEl.value
  return timerTrackEl.value
}

/** Calcule la valeur normalisée d'un slider selon la position Y de la souris. */
function sliderValueFromY(
  trackEl: HTMLElement,
  kind: SliderKind,
  clientY: number,
): number {
  const rect = trackEl.getBoundingClientRect()
  const ratio = 1 - Math.min(1, Math.max(0, (clientY - rect.top) / rect.height))
  if (kind === 'pitch') return Math.round(ratio * 85)
  if (kind === 'zoom') return Math.round(ratio * 22 * 2) / 2 // pas 0.5
  return Math.round(ratio * PAUSE_MAX_DURATION_S) // timer : pas 1 s
}

function onSliderStart(event: MouseEvent, kind: SliderKind) {
  if (!map.value) return
  const trackEl = trackElement(kind)
  if (!trackEl) return
  sliderDragging = kind
  map.value.dragPan.disable()
  applySliderValue(kind, sliderValueFromY(trackEl, kind, event.clientY))
  window.addEventListener('mousemove', onSliderMove)
  window.addEventListener('mouseup', onSliderEnd)
}

function onSliderMove(event: MouseEvent) {
  if (!sliderDragging || !map.value) return
  const trackEl = trackElement(sliderDragging)
  if (!trackEl) return
  applySliderValue(sliderDragging, sliderValueFromY(trackEl, sliderDragging, event.clientY))
}

function onSliderEnd() {
  sliderDragging = null
  window.removeEventListener('mousemove', onSliderMove)
  window.removeEventListener('mouseup', onSliderEnd)
  syncMapInteractions()
}

/** Applique la valeur au keyframe ou à la pause courante. */
function applySliderValue(kind: SliderKind, v: number) {
  const distance = editDistance.value
  if (distance === null) return

  // Timer : durée de la pause (0 = infinie), enregistrement explicite.
  if (kind === 'timer') {
    beginPauseEdit()
    const duration = clampPauseDuration(v)
    pausesStore.setPauseDuration(distance, duration)
    timerModel.value = duration
    return
  }

  // Pause : primitives dédiées, enregistrement explicite (bouton Modifier).
  if (isPauseMode.value) {
    beginPauseEdit()
    const applied =
      kind === 'pitch' ? applyPausePitchCommand(v) : applyPauseZoomCommand(v)
    if (applied === null) return
    if (kind === 'pitch') pitchModel.value = applied
    else zoomModel.value = applied
    return
  }

  // Keyframe : comportement existant (sauvegarde explicite via dirty).
  if (kind === 'pitch') {
    const applied = applyPitchCommand(v)
    if (applied === null) return
    pitchModel.value = applied
  } else {
    const applied = applyZoomCommand(v)
    if (applied === null) return
    zoomModel.value = applied
  }
  dirty.value = true
}

/**
 * Molette sur un slider (spec §6.2) : ±1 pas par cran
 * (pitch 1°, zoom 0.5, timer 1 s). `prevent` pour ne pas zoomer la carte.
 */
function onSliderWheel(event: WheelEvent, kind: SliderKind) {
  const delta = event.deltaY > 0 ? -1 : 1
  if (kind === 'pitch') {
    applySliderValue(kind, pitchModel.value + delta)
  } else if (kind === 'zoom') {
    applySliderValue(kind, zoomModel.value + delta * 0.5)
  } else {
    applySliderValue(kind, timerModel.value + delta)
  }
}

// --- Mode visée (v-switch Cible) ---

const targetingMode = ref(false)
/** Handler moveend Mapbox pour le mode visée (sauve le centre vers la cible). */
function onTargetingMoveEnd() {
  const m = map.value
  const distance = editDistance.value
  if (!m || distance === null) return
  const c = m.getCenter()
  if (isPauseMode.value) {
    beginPauseEdit()
    pausesStore.updatePauseCam(distance, { lng: c.lng, lat: c.lat })
    return
  }
  editionStore.updateKeyframe(distance, { lng: c.lng, lat: c.lat })
  dirty.value = true
}

/**
 * Active ou désactive **toutes** les interactions souris de la carte
 * (drag, molette, double-clic, rotation, boîte). Quand on est sur un point
 * de RdV, la carte est verrouillée tant que le bouton Cible n'est pas actif :
 * le seul moyen de la déplacer est alors le mode visée.
 */
function setMapInteractions(enabled: boolean) {
  const m = map.value
  if (!m) return
  const controls = [
    m.dragPan,
    m.scrollZoom,
    m.doubleClickZoom,
    m.dragRotate,
    m.boxZoom,
    m.touchZoomRotate,
    m.touchPitch,
  ]
  for (const ctrl of controls) {
    if (!ctrl) continue
    if (enabled) ctrl.enable()
    else ctrl.disable()
  }
}

/**
 * Réapplique l'état des interactions selon le mode courant :
 * carte libre sans cible éditable, verrouillée sur une cible si Cible est OFF.
 */
function syncMapInteractions() {
  setMapInteractions(!editCam.value || targetingMode.value)
}

watch(
  [editCam, targetingMode],
  ([cam, target]) => {
    const m = map.value
    if (!m) return
    if (!cam) {
      // Hors cible éditable (mode ajout) : navigation libre.
      m.off('moveend', onTargetingMoveEnd)
      targetingMode.value = false
      setMapInteractions(true)
      return
    }
    if (target) {
      // Mode visée : vue du dessus + déplacement libre (drag → moveend).
      m.easeTo({ pitch: 0 })
      m.on('moveend', onTargetingMoveEnd)
      setMapInteractions(true)
    } else {
      // Édition verrouillée : interactions off, pitch de la cible restauré.
      m.off('moveend', onTargetingMoveEnd)
      m.easeTo({ pitch: cam.pitch })
      setMapInteractions(false)
    }
  },
  { immediate: true },
)

/**
 * Bascule du mode pauses : réapplique la caméra effective. En entrant sur une
 * pause, la carte montre la vue de la pause ; en sortant, elle revient à la
 * caméra de la trace. Aucun changement de `currentTimeMs` ne déclenche
 * `applyInterpolatedState` dans ces cas.
 */
watch(isPauseMode, () => {
  const cam = editionStore.interpolatedCam
  if (cam) applyCamToMap(cam)
})

// --- CompassBandeau ---

/** Largeur du bandeau (px) — champ visible de ±90°. */
const COMPASS_WIDTH_PX = 360
/** Échelle de défilement : 2 px par degré. */
const PX_PER_DEG = 2
/** Position (px dans la bande) du repère central. */
const CENTER_PX = COMPASS_WIDTH_PX / 2

/** Offset de copie (deg) utilisé pour centrer le cap sur la bande. */
const STRIP_CENTER_OFFSET_DEG = 360

/**
 * Génère 3 copies de la bande 0..360° (une à gauche, une au centre, une à
 * droite) pour obtenir un défilement infini : les graduations du côté
 * « wrapping » (270°…360°…90°) sont toujours visibles près de 0°/360°.
 *
 * La bande couvre -360°…720° (1080° → 2160 px).
 */
const compassMarks = computed(() => {
  const marks: { deg: number; x: number; label: string; major: boolean }[] = []
  for (let copy = -1; copy <= 1; copy++) {
    for (let deg = 0; deg < 360; deg += 15) {
      const absoluteDeg = deg + copy * 360
      marks.push({
        deg: absoluteDeg,
        x: absoluteDeg * PX_PER_DEG,
        label: compassLabel(deg),
        major: deg % 45 === 0,
      })
    }
  }
  return marks
})

/** Libellé d'une graduation : point cardinal si multiple de 45°, sinon « deg° ». */
function compassLabel(deg: number): string {
  const d = ((deg % 360) + 360) % 360
  const cardinals: Record<number, string> = {
    0: 'N', 45: 'NE', 90: 'E', 135: 'SE',
    180: 'S', 225: 'SO', 270: 'O', 315: 'NO',
  }
  return cardinals[d] ?? `${d}°`
}

/**
 * Cap « affiché » non normalisé, utilisé pour le défilement **continu** de la
 * bande. Alors que le keyframe stocke un bearing normalisé [0, 360), cette
 * valeur évolue au-delà de 360 pour que le wrapping au franchissement du 0°
 * soit fluide (pas de saut de translateX).
 */
const displayBearing = ref(0)

/** Au changement de cible (keyframe ou pause), initialise le cap d'affichage. */
watch(
  editCam,
  cam => {
    if (cam) displayBearing.value = cam.bearing
  },
  { immediate: true },
)

/**
 * Translation X de la bande pour garder le cap courant sur le repère central.
 * On centre la copie du milieu (offset +360°) ; displayBearing peut dépasser
 * 360 ou descendre sous 0 pour assurer le défilement infini continu.
 */
const compassTranslateX = computed(() => {
  return CENTER_PX - (displayBearing.value + STRIP_CENTER_OFFSET_DEG) * PX_PER_DEG
})

let compassDragging = false
let compassStartX = 0
let compassStartBearing = 0

function onCompassDragStart(event: MouseEvent) {
  if (!map.value) return
  compassDragging = true
  compassStartX = event.clientX
  compassStartBearing = displayBearing.value // capturé avant défilement
  map.value.dragPan.disable()
  window.addEventListener('mousemove', onCompassDragMove)
  window.addEventListener('mouseup', onCompassDragEnd)
}

function onCompassDragMove(event: MouseEvent) {
  if (!compassDragging || !map.value) return
  const dx = event.clientX - compassStartX // cumulé depuis le début du drag
  applyBearing(compassStartBearing + dx)
}

function onCompassDragEnd() {
  compassDragging = false
  window.removeEventListener('mousemove', onCompassDragMove)
  window.removeEventListener('mouseup', onCompassDragEnd)
  syncMapInteractions()
}

function onCompassWheel(event: WheelEvent) {
  const delta = event.deltaY > 0 ? 1 : -1
  applyBearing(displayBearing.value + delta)
}

/** Applique un bearing à la carte et à la cible éditée. Le keyframe reçoit la
 * valeur normalisée [0,360), mais `displayBearing` garde la valeur continue
 * (peut dépasser 360) pour le défilement fluide du bandeau. */
function applyBearing(raw: number) {
  if (!map.value || editDistance.value === null) return
  if (isPauseMode.value) {
    beginPauseEdit()
    const applied = applyPauseBearingCommand(raw)
    if (applied === null) return
    displayBearing.value = raw
    return
  }
  const applied = applyBearingCommand(raw)
  if (applied === null) return
  // Le bandeau suit la valeur continue (peut dépasser 360), le keyframe la
  // valeur normalisée : la synchro ci-dessous compare modulo 360.
  displayBearing.value = raw
  dirty.value = true
}

// --- Sync des valeurs éditées depuis la télécommande ---
// Le pont remote modifie le keyframe courant via les primitives partagées :
// les widgets desktop reflètent la nouvelle valeur sans interrompre un drag
// local ni le défilement continu de la boussole.

const normalizeDeg = (deg: number) => ((deg % 360) + 360) % 360

watch(
  () => [editCam.value?.pitch, editCam.value?.zoom] as const,
  ([pitch, zoom]) => {
    if (sliderDragging !== null) return
    if (typeof pitch === 'number') pitchModel.value = pitch
    if (typeof zoom === 'number') zoomModel.value = zoom
  },
)

watch(
  () => editCam.value?.bearing,
  bearing => {
    if (compassDragging || typeof bearing !== 'number') return
    if (Math.abs(normalizeDeg(displayBearing.value) - bearing) < 1e-6) return
    displayBearing.value = bearing
  },
)

// --- Ajouter / Supprimer un point de RdV ---

/** Ajoute un point de RdV à la position courante du curseur. */
function addKeyframeHere() {
  editionStore.addKeyframe(editionStore.currentDistanceM)
}

/** Supprime le point de RdV courant (le curseur est dessus). */
function removeKeyframeHere() {
  const dist = kfDistance.value
  if (dist !== null) editionStore.removeKeyframe(dist)
}

// --- Ajouter / Modifier / Annuler / Supprimer une pause (mode pauses) ---

/** Capture l'état de référence de la pause (ou l'efface). */
function capturePauseBaseline(pause: TracePause | null) {
  pauseBaseline = pause
    ? {
        distance: pause.distance_from_start_m,
        cam: { ...pause.cam },
        duration_s: pause.duration_s,
      }
    : null
  pauseDirty.value = false
}

/** Restaure l'état de référence de la pause courante (bouton Annuler). */
function restorePauseBaseline() {
  const baseline = pauseBaseline
  if (!baseline) return
  pausesStore.updatePauseCam(baseline.distance, { ...baseline.cam })
  pausesStore.setPauseDuration(baseline.distance, baseline.duration_s)
  applyCamToMap(baseline.cam)
  pauseDirty.value = false
}

/**
 * Débute une modification de la pause courante : capture la référence si
 * nécessaire, solde une sauvegarde d'ajout/suppression en attente (pour que
 * les réglages staged ne soient pas entraînés par elle), puis marque la pause
 * comme modifiée.
 */
function beginPauseEdit() {
  const pause = currentPause.value
  if (!pause) return
  const starting = !pauseDirty.value
  if (
    !pauseBaseline ||
    pauseBaseline.distance !== pause.distance_from_start_m
  ) {
    pauseBaseline = {
      distance: pause.distance_from_start_m,
      cam: { ...pause.cam },
      duration_s: pause.duration_s,
    }
  }
  if (starting) {
    // Une sauvegarde d'ajout/suppression en attente ne doit pas emporter les
    // réglages en cours : elle est écrite maintenant, avant la modification.
    void pausesStore.flushPendingSave()
  }
  pauseDirty.value = true
}

/** Enregistre les réglages de la pause courante (bouton Modifier). */
async function savePauseEdits() {
  const pause = currentPause.value
  if (!pause || !pauseDirty.value) return
  try {
    await pausesStore.saveNow()
    // La pause a pu changer pendant l'écriture : ne pas écraser la référence
    // de la nouvelle pause.
    if (
      currentPause.value?.distance_from_start_m ===
      pause.distance_from_start_m
    ) {
      capturePauseBaseline(pause)
    }
  } catch (error) {
    console.error('[édition] Enregistrement de la pause échoué :', error)
  }
}

/** Annule les réglages en cours (bouton Annuler). */
function cancelPauseEdits() {
  restorePauseBaseline()
}

/**
 * Ajoute une pause à la position du curseur (caméra interpolée courante).
 * **Arrête la lecture** au préalable : sinon le curseur repart aussitôt et la
 * pause ne peut pas être paramétrée.
 */
function addPauseHere() {
  if (editionStore.isPlaying) editionStore.pause()
  const cam = editionStore.interpolatedCam
  if (!cam) return
  pausesStore.addPause(editionStore.currentDistanceM, cam)
}

/** Supprime la pause sous le curseur et réapplique la caméra de la trace. */
function removePauseHere() {
  const pause = currentPause.value
  if (!pause) return
  pausesStore.removePause(pause.distance_from_start_m)
  // La pause supprimée n'impose plus sa caméra : revenir à la vue de la trace.
  const cam = editionStore.interpolatedCam
  if (cam) applyCamToMap(cam)
}

// --- Lifecycle : nettoyage des listeners globaux au démontage ---

onUnmounted(() => {
  if (compassDragging) onCompassDragEnd()
  if (sliderDragging) onSliderEnd()
  map.value?.off('moveend', onTargetingMoveEnd)
  // Toujours réactiver les interactions au démontage (ne jamais laisser
  // la carte verrouillée après avoir quitté l'éditeur).
  setMapInteractions(true)
})
</script>

<style scoped>
.camera-editor {
  position: absolute;
  inset: 0;
  z-index: 7;
  pointer-events: none;
}

/* --- Barre du bas (droite) : HUD distance + boutons d'action --- */
.bottom-bar {
  position: absolute;
  right: 12px;
  bottom: 12px; /* tout en bas */
  display: flex;
  align-items: center;
  gap: 10px;
  pointer-events: auto;
}
/* Le HUD distance est intégré au flux de la barre (position relative). */
.bottom-bar :deep(.distance-hud) {
  position: static;
  transform: none;
}

/* --- Mode hors RdV : bouton « Ajouter un point de RdV » --- */
.add-rdv {
  pointer-events: auto;
}

/* --- Mode pauses : boutons Ajouter / Modifier + Annuler / Supprimer --- */
.pause-actions {
  pointer-events: auto;
  display: flex;
  align-items: center;
  gap: 8px;
}

/* --- Barre d'actions du point de RdV --- */
.kf-actions {
  display: flex;
  gap: 8px;
  padding: 6px 10px;
  background: rgba(0, 0, 0, 0.7);
  border-radius: 8px;
  pointer-events: auto;
}
.action-label {
  margin-left: 4px;
  font-size: 12px;
}

/* --- Croix de visée (centre écran, mode visée) --- */
.crosshair {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 52px;
  height: 52px;
  margin: -26px 0 0 -26px;
  pointer-events: none;
  filter: drop-shadow(0 0 1.5px rgba(0, 0, 0, 0.9));
}
.crosshair::before,
.crosshair::after {
  content: '';
  position: absolute;
  background: rgb(var(--v-theme-primary));
  box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.45);
}
.crosshair::before {
  left: 50%;
  top: 0;
  width: 4px;
  height: 100%;
  transform: translateX(-50%);
}
.crosshair::after {
  top: 50%;
  left: 0;
  height: 4px;
  width: 100%;
  transform: translateY(-50%);
}

/* --- Bloc droit : switch Cible + sliders Pitch/Zoom (au-dessus du compas) --- */
.right-stack {
  position: absolute;
  right: 12px;
  bottom: 112px; /* au-dessus du compas (44px) + boutons (~36px) + gaps */
  display: flex;
  align-items: flex-end; /* le switch et les sliders alignés par le bas */
  gap: 12px;
  pointer-events: auto;
}
.sliders-block {
  display: flex;
  gap: 12px;
}
.slider-col {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  background: rgba(0, 0, 0, 0.6);
  border-radius: 6px;
  padding: 8px 4px;
}
.slider-label {
  color: rgba(255, 255, 255, 0.85);
  font-size: 10px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
}
.slider-value {
  color: #ffffff;
  font-family: monospace;
  font-size: 11px;
}
/* Colonne du switch Cible : même fond/police que les sliders, hauteur propre. */
.switch-col {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-end;
  gap: 4px;
  background: rgba(0, 0, 0, 0.6);
  border-radius: 6px;
  padding: 8px 6px;
}
/* Le v-switch : hauteur strictement minimale (piste fine, pouce compact). */
.target-switch {
  margin: 0;
  height: 20px;
}
.target-switch :deep(.v-input__control) {
  min-height: 0;
  height: 20px;
}
.target-switch :deep(.v-selection-control) {
  min-height: 0;
  height: 20px;
  justify-content: center;
  padding: 0;
}
.target-switch :deep(.v-selection-control__input) {
  height: 20px;
  width: 32px;
  margin: 0;
}
.target-switch :deep(.v-switch__track) {
  width: 28px;
  height: 14px;
}
.target-switch :deep(.v-switch__thumb) {
  width: 12px;
  height: 12px;
}
/* Sliders verticaux customs (piste + remplissage + pouce). */
.vs-track {
  position: relative;
  width: 8px;
  height: 200px;
  background: rgba(255, 255, 255, 0.15);
  border-radius: 4px;
  cursor: pointer;
  flex-shrink: 0;
}

/* Keyframe verrouillé : widgets grisés, non interactifs. */
.vs-locked {
  opacity: 0.45;
  pointer-events: none;
}

/* Badge cadenas (keyframe verrouillé — non modifiable). */
.lock-badge {
  align-self: flex-start;
  color: #ffd600;
  opacity: 0.9;
}
.vs-fill {
  position: absolute;
  bottom: 0;
  left: 0;
  right: 0;
  background: rgb(var(--v-theme-primary));
  border-radius: 4px;
}
.vs-thumb {
  position: absolute;
  left: 50%;
  width: 16px;
  height: 16px;
  margin-left: -8px;
  margin-bottom: -8px;
  background: rgb(var(--v-theme-primary));
  border: 2px solid #ffffff;
  border-radius: 50%;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
}
/* Valeur par défaut → remplissage et pouce en vert (sinon bleu primary). */
.vs-track.vs-default .vs-fill,
.vs-track.vs-default .vs-thumb {
  background: #4caf50;
}

/* Valeur hors défaut : orange + cliquable (clic = remise à la valeur par défaut). */
.slider-value.value-modified {
  color: #ff9800;
  cursor: pointer;
}
.slider-value.value-modified:hover {
  color: #ffb74d;
}

/* --- CompassBandeau (coin inférieur droit) --- */
.compass-bandeau {
  position: absolute;
  right: 12px;
  bottom: 56px; /* au-dessus des boutons d'action (~36px) + marge */
  width: 360px;
  height: 44px;
  overflow: hidden;
  background: rgba(0, 0, 0, 0.6);
  border-radius: 6px;
  pointer-events: auto;
  cursor: ew-resize;
  user-select: none;
  -webkit-user-select: none;
}
/* Repère central fixe (trait rouge). */
.compass-tick {
  position: absolute;
  top: 0;
  left: 50%;
  width: 2px;
  height: 100%;
  background: #ff5252;
  transform: translateX(-50%);
  z-index: 2;
}
/* Bande défilante des graduations. */
.compass-strip {
  position: absolute;
  top: 0;
  left: 0;
  width: 2160px; /* 3 copies de 360° × 2 px/deg */
  height: 100%;
}
.compass-mark {
  position: absolute;
  top: 26px;
  transform: translateX(-50%);
  color: rgba(255, 255, 255, 0.6);
  font-size: 9px;
  font-family: monospace;
  white-space: nowrap;
}
/* Graduation majeure (45°) : plus haute + ligne. */
.compass-mark-major {
  top: 18px;
  color: #ffffff;
  font-size: 11px;
  font-weight: 600;
}
</style>
