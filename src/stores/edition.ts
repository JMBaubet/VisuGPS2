/**
 * Store Pinia de la vue d'édition caméra.
 *
 * Pattern Setup Store (cf. app.ts, traces.ts).
 *
 * Porte l'état de la phase d'édition (Phase 2 de la spec) :
 *   - trace sélectionnée, ratio d'écran de destination (16:9 / 4:3) et
 *     visibilité du cadre ViewPort ;
 *   - lecture (playback) : jeu de keyframes, lecture/pause, vitesse, temps
 *     courant, et getters d'interpolation caméra/marqueur consommés par la
 *     boucle d'animation (`EditionMap`) et le HUD (`TelemetryHud`).
 *
 * Aucune persistance : l'état est perdu au rechargement de la page (la vue
 * redirige alors vers l'accueil si aucune trace n'est sélectionnée).
 */

import { defineStore } from 'pinia'
import { ref, computed, watch, reactive } from 'vue'
import {
  type KeyframeSet,
  type Keyframe,
  type CamState,
  type TraceurPoint,
  type PolyVertex,
  type ViewportAspect,
  findSegment,
  interpolateCam,
  blendCam,
  buildTracePolyline,
  buildTracePolylineFromPoints,
  samplePolylineAt,
  MS_PER_METER,
} from '../algorithms/keyframeGenerator'
import {
  computeHeadingChanges,
  type HeadingChange,
} from '../algorithms/headingChanges'
import {
  findNextPause,
  findPrevPause,
  findPauseAt,
  findPauseAhead,
  easeInOutCubic,
  PAUSE_EPSILON_M,
  type TracePause,
} from '../algorithms/pauses'
import {
  clampPrePost,
  clampZoomPct,
  findLabelAt,
  findNextLabel,
  findPrevLabel,
  labelsVisibleAt,
  LABEL_ZOOM_DEFAULT_PCT,
  type LabelOrientation,
  type TraceLabel,
} from '../algorithms/labels'
import type { AutoLabelSettings } from '../algorithms/autoLabels'
import { bearing, bearingDelta, haversineMeters } from '../utils/geo'
import { useKeyframesStore } from './keyframes'
import { usePausesStore } from './pauses'
import { useLabelsStore } from './labels'
import { useSettingsStore } from './settings'
import type { TraceVariant } from './traces'
import { isValidHexAlpha } from '../utils/materialColors'

/** Vitesse par défaut : 4000 ms/km (spec §7). Exposé pour l'affichage UI. */
export const DEFAULT_SPEED_MS_PER_KM = 4000

/** Tolérance (m) pour considérer le curseur « sur » un point de RdV. */
export const ON_KEYFRAME_EPSILON_M = 1

/** Phases de lecture d'une pause caméra. */
type PausePhase = 'idle' | 'entering' | 'holding' | 'leaving'

// --- Chemins des paramètres d'édition (panneau Paramètres, settings.default.toml) ---

const SETTING_ALGORITHM = 'Edition.Generation.algorithme'
const SETTING_GAP_MIN = 'Edition.Generation.gapMin'
const SETTING_ZOOM_DEFAULT = 'Edition.Camera.zoomDefaut'
const SETTING_PITCH_DEFAULT = 'Edition.Camera.pitchDefaut'
const SETTING_VIEWPORT_DEFAULT = 'Edition.Camera.viewportDefaut'
const SETTING_FLY_TO_DURATION = 'Edition.Camera.dureeFlyTo'
const SETTING_SHOW_TELEMETRY = 'Edition.Camera.afficherTelemetrie'
const SETTING_SHOW_HEADING_CHANGES = 'Edition.Camera.afficherCapBrutaux'
const SETTING_PLAYBACK_ACCELERATION = 'Edition.Playback.acceleration'
const SETTING_TRACE_COLOR = 'Edition.Couleurs.trace'
const SETTING_CURSOR_COLOR = 'Edition.Couleurs.curseur'
const SETTING_TRACE_WIDTH = 'Edition.Couleurs.epaisseurTrace'
const SETTING_LABEL_ORIENTATION = 'Edition.Etiquettes.orientationDefaut'
const SETTING_LABEL_PRE = 'Edition.Etiquettes.preVisualisationDefautM'
const SETTING_LABEL_POST = 'Edition.Etiquettes.postVisualisationDefautM'
const SETTING_LABEL_ZOOM = 'Edition.Etiquettes.zoomDefautPct'

export const useEditionStore = defineStore('edition', () => {
  /** Store des pauses caméra (persistance et jeu de la source courante). */
  const pausesStore = usePausesStore()

  /** Store des étiquettes SVG (catalogue et jeu de la source courante). */
  const labelsStore = useLabelsStore()

  /**
   * Identifiant de la trace en cours d'édition, ou null.
   * Positionné par le bouton « Éditer » de Circuit.vue avant la
   * navigation vers la route `editionCamera`.
   */
  const selectedTraceId = ref<string | null>(null)

  /**
   * Source éditée : trace principale ou trace alternative publiée.
   *
   * L'alternative a ses propres fichiers de keyframes
   * (`alternative/keyframes_169.json` / `_43.json`) et sa propre progression.
   */
  const selectedVariant = ref<TraceVariant>('main')

  /**
   * Visibilité du cadre ViewPort (overlay CSS pur).
   * Le cadre représente la zone de rendu finale (export vidéo) ; il est
   * purement informatif et ne modifie pas le rendu MapBox. Affiché par défaut
   * (16:9).
   */
  const showViewportFrame = ref(true)

  /**
   * `true` pendant un déplacement de la cible depuis la télécommande : la
   * croix de visée est affichée au centre de la carte, comme avec le switch
   * Cible sur ON. État purement visuel, non persisté.
   */
  const remoteTargeting = ref(false)

  /**
   * `true` quand la vue d'édition est prête à être **révélée** : la carte est
   * positionnée au point de départ (km 0) et les tuiles visibles sont
   * chargées. Tant que c'est `false`, la carte reste masquée (écran vierge)
   * et la vue affiche le curseur d'attente système.
   */
  const editionViewReady = ref(false)

  /**
   * Ratio d'écran de destination : détermine le fichier keyframes exploité
   * (`{trace_id}_169.json` / `{trace_id}_43.json`) **et** le cadre ViewPort
   * affiché. Défaut : 16:9. Un changement charge/génère le jeu du ratio choisi.
   */
  const viewportAspect = ref<ViewportAspect>('16:9')

  // --- Lecture (playback) ---

  /** Jeu de keyframes courant, ou null tant qu'aucune trace n'est chargée. */
  const keyframeSet = ref<KeyframeSet | null>(null)

  /**
   * Polyligne de la trace indexée par distance cumulée (tous les points GPX).
   * Sert au déplacement du marker : celui-ci avance **le long de la trace
   * réelle**, pas entre les keyframes échantillonnés — sinon il tracerait
   * des cordes droites à travers les virages.
   */
  const tracePolyline = ref<PolyVertex[]>([])

  /** `true` si la lecture est en cours (boucle rAF active côté EditionMap). */
  const isPlaying = ref(false)

  /**
   * Facteur d'accélération de la lecture (paramètre
   * `Edition.Playback.acceleration`), appliqué quand le mode accéléré est
   * actif. Bornes 1.5–8. Défaut : 2.
   */
  const acceleration = ref(2)

  /** `true` si la lecture accélérée (bouton double chevron) est active. */
  const accelerated = ref(false)

  /**
   * Vitesse de lecture effective : 1× en lecture normale, sinon le facteur
   * d'accélération (`acceleration`). La durée « réelle » du parcours est
   * multipliée par `1 / speed` pendant la lecture.
   */
  const speed = computed(() => (accelerated.value ? acceleration.value : 1))

  /** Temps absolu courant depuis le départ (ms), dans [0, total_duration_ms]. */
  const currentTimeMs = ref(0)

  // --- Lecture : phases de pause caméra ---

  /**
   * Phase de lecture relative aux pauses : `idle` (aucune), `entering` (vol
   * vers la vue de la pause), `holding` (maintien) ou `leaving` (retour vers
   * la caméra de la trace).
   */
  const pausePhase = ref<PausePhase>('idle')
  /** Distance (m) de la pause en cours de lecture, ou null. */
  const activePauseDistance = ref<number | null>(null)
  /** Temps de maintien restant (ms), ou null pour une pause infinie. */
  const pauseHoldRemainingMs = ref<number | null>(null)
  /** Temps écoulé dans la transition d'entrée/sortie (ms). */
  const pauseTransitionElapsedMs = ref(0)
  /** Caméra de départ de la transition d'entrée (vue de la trace). */
  let pauseEntryCam: CamState | null = null
  /** Caméra d'arrivée de la transition de sortie (vue de la trace). */
  let pauseExitCam: CamState | null = null

  /**
   * Algorithme de génération des keyframes : `'frustum'` (placement récursif
   * par visibilité, spec §3.3) ou `'simple'` (échantillonnage régulier MVP).
   * Défaut : frustum. Un changement force la régénération du jeu.
   */
  const keyframeAlgorithm = ref<'frustum' | 'simple'>('frustum')

  /**
   * Distance minimale entre keyframes (m) pour l'algorithme frustum
   * (anti-surabondance). Bornes 200–5000, pas de 50. Défaut : 1000.
   */
  const minKeyframeGapM = ref(1000)

  /**
   * Seuil de détection des changements de cap « brutaux » (taux de rotation en
   * °/km). Bornes 10–1000, pas de 5. Défaut : 45. Simple **filtre d'affichage**
   * (timeline + tableau) : ne régénère pas les keyframes.
   */
  const headingChangeThresholdDegPerKm = ref(45)

  // --- Paramètres d'édition (panneau Paramètres de la vue) ---

  /**
   * Zoom par défaut de la caméra (paramètre `Edition.Camera.zoomDefaut`).
   * Appliqué aux nouveaux keyframes générés et valeur de référence du reset des
   * sliders du CameraEditor. Défaut : 16.0.
   */
  const defaultZoom = ref(16)

  /**
   * Pitch par défaut de la caméra (paramètre `Edition.Camera.pitchDefaut`).
   * Même usage que `defaultZoom`. Défaut : 60.
   */
  const defaultPitch = ref(60)

  /**
   * Couleur de la LineString de la trace (paramètre `Edition.Couleurs.trace`),
   * au format #RRGGBBAA. Défaut : rouge Material 500.
   */
  const traceColor = ref('#F44336FF')

  /**
   * Couleur du curseur d'avancement (paramètre `Edition.Couleurs.curseur`) —
   * marqueur carte + curseur timeline. Format #RRGGBBAA. Défaut : jaune A400.
   */
  const cursorColor = ref('#FFD600FF')

  /**
   * Épaisseur de la LineString de la trace (paramètre
   * `Edition.Couleurs.epaisseurTrace`), en pixels. Bornes 1–20. Défaut : 4.
   */
  const traceWidth = ref(4)

  /**
   * Durée de l'animation caméra quand la position du curseur change
   * (paramètre `Edition.Camera.dureeFlyTo`), en ms. Bornes 100–1000.
   * Défaut : 250.
   */
  const flyToDurationMs = ref(250)

  /**
   * Visibilité du HUD de télémétrie (paramètre
   * `Edition.Camera.afficherTelemetrie`). Masqué par défaut.
   */
  const showTelemetryHud = ref(false)

  /** Visibilité du panneau « Changements de cap brutaux » (tableau à la demande). */
  const showHeadingChangesPanel = ref(false)

  /**
   * Valeurs par défaut des nouvelles étiquettes (paramètres
   * `Edition.Etiquettes.*`) : orientation de la queue, fenêtres pré/post (m)
   * et zoom de rendu (%).
   */
  const labelDefaultOrientation = ref<LabelOrientation>('center')
  const labelDefaultPreM = ref(1000)
  const labelDefaultPostM = ref(1000)
  const labelDefaultZoomPct = ref(LABEL_ZOOM_DEFAULT_PCT)

  /** Configuration vide d'un set automatique (base absente = set inactif). */
  function emptyAutoSettings(): AutoLabelSettings {
    return {
      folder: '',
      base: '',
      orientation: 'center',
      preM: 1000,
      postM: 1000,
      zoomPct: LABEL_ZOOM_DEFAULT_PCT,
    }
  }

  /**
   * Configurations des trois sets d'étiquettes automatiques (paramètres
   * `Edition.Etiquettes.{Depart,Distance,Arrivee}.*`), relues à chaque
   * sauvegarde de paramètre.
   */
  const labelAutoStart = ref<AutoLabelSettings>(emptyAutoSettings())
  const labelAutoDistance = ref<AutoLabelSettings>(emptyAutoSettings())
  const labelAutoEnd = ref<AutoLabelSettings>(emptyAutoSettings())

  /**
   * Mode **validation** : pendant la lecture, un clic sur la carte signale un
   * « problème » sur le segment courant (il reste déverrouillé) ; les segments
   * traversés sans clic sont **verrouillés** automatiquement. Bascule via le
   * bouton `mdi-camera-lock` de la toolbar.
   */
  const validationMode = ref(false)

  /**
   * Mode **pauses** : l'éditeur du bas cible les pauses (création, caméra,
   * durée) et la timeline masque les keyframes. Exclusif avec le mode
   * validation. Bascule via le bouton `mdi-panorama-outline`.
   */
  const pauseMode = ref(false)

  /**
   * Mode **étiquettes** : l'éditeur du bas cible les étiquettes SVG (pose,
   * orientation, fenêtre pré/post, zoom) et la timeline masque les keyframes.
   * Exclusif avec les modes validation et pauses. Bascule via le bouton
   * `mdi-label`.
   */
  const labelMode = ref(false)

  /**
   * Distance (m) du keyframe sélectionné pour l'édition (Composant B), ou
   * `null` si aucun keyframe n'est en cours d'édition. Alimenté par le clic
   * sur un tick RdV de la timeline ou par les boutons RdV précédent/suivant.
   */
  const selectedKeyframeDistance = ref<number | null>(null)

  // --- Getters ---

  const hasKeyframes = computed(() => !!keyframeSet.value)
  const totalDistanceM = computed(() => keyframeSet.value?.total_distance_m ?? 0)
  const totalDistanceKm = computed(() => totalDistanceM.value / 1000)
  const totalDurationMs = computed(() => keyframeSet.value?.total_duration_ms ?? 0)

  /** Distance cumulée courante le long de la trace (m). */
  const currentDistanceM = computed(() => currentTimeMs.value / MS_PER_METER)
  const currentDistanceKm = computed(() => currentDistanceM.value / 1000)

  /** Progression normalisée sur [0, 1]. */
  const progressRatio = computed(() =>
    totalDurationMs.value > 0
      ? Math.min(1, Math.max(0, currentTimeMs.value / totalDurationMs.value))
      : 0,
  )

  /** Segment encadrant le temps courant (ou null si pas de keyframes). */
  const currentSegment = computed(() => {
    const kf = keyframeSet.value?.keyframes
    if (!kf || kf.length === 0) return null
    return findSegment(kf, currentTimeMs.value)
  })

  /**
   * Pauses de la trace courante. Tant que le jeu chargé appartient à une autre
   * trace (chargement en cours), la liste est vide : aucun repère de la trace
   * précédente ne fuit dans la vue.
   */
  const activePauses = computed<TracePause[]>(() => {
    const set = pausesStore.pauseSet
    return set && set.trace_id === selectedTraceId.value ? set.pauses : []
  })

  /** Pause située à la position du curseur (tolérance 1 m), ou null. */
  const currentPause = computed<TracePause | null>(() =>
    findPauseAt(activePauses.value, currentDistanceM.value),
  )

  /** Pause en cours de lecture (entrée, maintien ou sortie), ou null. */
  const activePause = computed<TracePause | null>(() => {
    const distance = activePauseDistance.value
    if (distance === null) return null
    return findPauseAt(activePauses.value, distance, PAUSE_EPSILON_M)
  })

  /** Pause suivante (strictement après le curseur), ou null. */
  const nextPause = computed<TracePause | null>(() =>
    findNextPause(activePauses.value, currentDistanceM.value),
  )

  /** Pause précédente (strictement avant le curseur), ou null. */
  const prevPause = computed<TracePause | null>(() =>
    findPrevPause(activePauses.value, currentDistanceM.value),
  )

  /** `true` si une pause suivant le curseur existe. */
  const canGoNextPause = computed(() => nextPause.value !== null)

  /** `true` si une pause précédant le curseur existe. */
  const canGoPrevPause = computed(() => prevPause.value !== null)

  /**
   * Étiquettes de la trace courante. Tant que le jeu chargé appartient à une
   * autre trace (chargement en cours), la liste est vide.
   */
  const activeLabels = computed<TraceLabel[]>(() => {
    const set = labelsStore.labelSet
    return set && set.trace_id === selectedTraceId.value ? set.labels : []
  })

  /** Étiquettes dont la fenêtre pré/post contient la distance courante. */
  const visibleLabels = computed<TraceLabel[]>(() =>
    labelsVisibleAt(activeLabels.value, currentDistanceM.value),
  )

  /** Étiquette dont l'ancre est sous le curseur (tolérance 1 m), ou null. */
  const currentLabel = computed<TraceLabel | null>(() =>
    findLabelAt(activeLabels.value, currentDistanceM.value),
  )

  /** Étiquette suivante (ancre strictement après le curseur), ou null. */
  const nextLabel = computed<TraceLabel | null>(() =>
    findNextLabel(activeLabels.value, currentDistanceM.value),
  )

  /** Étiquette précédente (ancre strictement avant le curseur), ou null. */
  const prevLabel = computed<TraceLabel | null>(() =>
    findPrevLabel(activeLabels.value, currentDistanceM.value),
  )

  /** `true` si une étiquette suivant le curseur existe. */
  const canGoNextLabel = computed(() => nextLabel.value !== null)

  /** `true` si une étiquette précédant le curseur existe. */
  const canGoPrevLabel = computed(() => prevLabel.value !== null)

  /** Caméra interpolée de la trace, sans override de pause (base des blends). */
  function baseCamAtCurrentTime(): CamState | null {
    const seg = currentSegment.value
    return seg ? interpolateCam(seg) : null
  }

  /** État interpolé de la caméra à l'instant courant (ou null). */
  const interpolatedCam = computed<CamState | null>(() => {
    // Phase de pause en cours : blend d'entrée/sortie ou maintien.
    const pause = activePause.value
    if (pause) {
      const duration = Math.max(1, flyToDurationMs.value)
      if (pausePhase.value === 'holding') return pause.cam
      if (pausePhase.value === 'entering') {
        const t = Math.min(1, pauseTransitionElapsedMs.value / duration)
        const from = pauseEntryCam ?? pause.cam
        return blendCam(from, pause.cam, easeInOutCubic(t))
      }
      if (pausePhase.value === 'leaving') {
        const t = Math.min(1, pauseTransitionElapsedMs.value / duration)
        const to = pauseExitCam ?? baseCamAtCurrentTime() ?? pause.cam
        return blendCam(pause.cam, to, easeInOutCubic(t))
      }
    }
    // En mode pauses, la pause sous le curseur impose son point de vue : les
    // widgets d'édition et la carte montrent la vue enregistrée.
    if (pauseMode.value && currentPause.value) return currentPause.value.cam
    return baseCamAtCurrentTime()
  })

  /**
   * Position interpolée du traceur à l'instant courant (ou null).
   *
   * Échantillonnée **le long de la polyligne réelle** à la distance cumulée
   * courante (et non interpolée entre les keyframes), de sorte que le
   * marker suive fidèlement les virages de la trace au lieu de tirer des
   * cordes droites entre keyframes échantillonnés.
   */
  const interpolatedTraceur = computed<TraceurPoint | null>(() => {
    if (tracePolyline.value.length === 0) return null
    const p = samplePolylineAt(tracePolyline.value, currentDistanceM.value)
    if (!p) return null
    return { lng: p.lng, lat: p.lat, altitude: p.altitude }
  })

  /**
   * Distance (m) entre le point de vue caméra et le marqueur. Aux keyframes
   * la caméra est sur le traceur → ~0 ; entre deux keyframes le marqueur peut
   * dériver latéralement.
   */
  const markerDistanceM = computed(() => {
    const cam = interpolatedCam.value
    const tr = interpolatedTraceur.value
    if (!cam || !tr) return 0
    return haversineMeters(cam.lat, cam.lng, tr.lat, tr.lng)
  })

  /**
   * Cap (°) entre la direction de la caméra et la ligne caméra→marqueur,
   * normalisé sur [-180, 180]. Proche de 0 quand le marqueur est dans l'axe
   * de visée ; positif à droite, négatif à gauche.
   */
  const markerRelativeBearing = computed(() => {
    const cam = interpolatedCam.value
    const tr = interpolatedTraceur.value
    if (!cam || !tr) return 0
    const capToMarker = bearing(cam.lat, cam.lng, tr.lat, tr.lng)
    return bearingDelta(cam.bearing, capToMarker)
  })

  /**
   * Fonction retournant l'altitude (m) à une distance donnée le long de la
   * polyligne réelle, ou `null` si non disponible.
   *
   * Exposée comme computed (closure) plutôt que getter paramétré, car Pinia
   * ne supporte pas les getters à arguments. La closure capture la
   * tracePolyline réactive : le résultat se met à jour automatiquement quand
   * la polyligne change (nouvelle trace chargée).
   */
  const altitudeAtDistance = computed<(m: number) => number | null>(() => {
    const poly = tracePolyline.value
    return (distanceM: number): number | null => {
      if (poly.length === 0) return null
      const p = samplePolylineAt(poly, distanceM)
      return p?.altitude ?? null
    }
  })

  /**
   * Position (lng/lat) sur la trace à une distance cumulée donnée, ou null.
   *
   * Closure computed sur la polyligne courante : sert à placer les marqueurs
   * d'étiquettes sur la carte, y compris hors du curseur courant.
   */
  const positionAtDistance = computed<
    (m: number) => { lng: number; lat: number } | null
  >(() => {
    const poly = tracePolyline.value
    return (distanceM: number) => {
      if (poly.length === 0) return null
      const p = samplePolylineAt(poly, distanceM)
      return p ? { lng: p.lng, lat: p.lat } : null
    }
  })

  /**
   * Keyframe sélectionné pour l'édition (Composant B), ou `null`.
   * Résolu par `selectedKeyframeDistance` contre le jeu de keyframes courant.
   */
  const selectedKeyframe = computed(() => {
    if (selectedKeyframeDistance.value === null) return null
    const kfs = keyframeSet.value?.keyframes ?? []
    return (
      kfs.find(k => k.distance_from_start_m === selectedKeyframeDistance.value) ?? null
    )
  })

  /**
   * Keyframe situé à la position courante du curseur (dans une tolérance),
   * ou `null` si le curseur n'est pas sur un point de RdV.
   *
   * C'est ce getter qui pilote le mode du CameraEditor : sur un RdV on
   * affiche les widgets d'édition ; hors RdV on affiche le bouton « Ajouter
   * un point de RdV ».
   */
  const currentKeyframe = computed(() => {
    const kfs = keyframeSet.value?.keyframes ?? []
    const dist = currentDistanceM.value
    return (
      kfs.find(k => Math.abs(k.distance_from_start_m - dist) <= ON_KEYFRAME_EPSILON_M) ??
      null
    )
  })

  // --- Changements de cap (analyse des virages entre keyframes consécutifs) ---

  /** Tous les changements de cap (un par segment entre keyframes consécutifs). */
  const headingChanges = computed<HeadingChange[]>(() =>
    computeHeadingChanges(keyframeSet.value?.keyframes ?? []),
  )

  /** Sous-ensemble « brutal » : taux de rotation ≥ seuil réglable. */
  const brutalHeadingChanges = computed(() =>
    headingChanges.value.filter(
      h => h.rateDegPerKm >= headingChangeThresholdDegPerKm.value,
    ),
  )

  // --- Verrous de segments (mode validation) ---

  /**
   * Distances (m) du keyframe de départ des segments **verrouillés**, dérivées
   * des flags `locked` portés par chaque keyframe (verrou du segment qui en
   * part). Set construit pour les recherches O(1) des consommateurs.
   */
  const lockedSegmentFromDistances = computed<Set<number>>(() => {
    const set = new Set<number>()
    for (const kf of keyframeSet.value?.keyframes ?? []) {
      if (kf.locked) set.add(kf.distance_from_start_m)
    }
    return set
  })

  /** Distance (m) du keyframe de départ du segment courant (ou null). */
  const currentSegmentFromDistance = computed<number | null>(() => {
    const seg = currentSegment.value
    return seg ? seg.prev.distance_from_start_m : null
  })

  /** `true` si le segment partant de `fromDistanceM` est verrouillé. */
  function isSegmentLocked(fromDistanceM: number): boolean {
    return lockedSegmentFromDistances.value.has(fromDistanceM)
  }

  /**
   * `true` si le segment partant de `fromDistanceM` est **hérité** de la trace
   * principale (partie commune hors zone de raccord). Un tel segment est
   * verrouillé et n'est pas déverrouillable sans détachement explicite.
   */
  function isSegmentInherited(fromDistanceM: number): boolean {
    return (
      keyframeSet.value?.keyframes.find(
        keyframe => keyframe.distance_from_start_m === fromDistanceM,
      )?.inherited === true
    )
  }

  /**
   * `true` si la **caméra** du keyframe à `distanceM` est figée.
   *
   * Seul le segment qui **part** de ce keyframe compte : la validation porte
   * sur la portion suivante, donc retoucher le point de RdV pour corriger un
   * segment invalide reste possible quel que soit l'état du segment précédent.
   * Un keyframe hérité reste figé : il est recopié depuis la principale à la
   * prochaine synchronisation (le détachement passe par `overrideInheritedSegment`).
   */
  function isKeyframeCamLocked(distanceM: number): boolean {
    const kfs = keyframeSet.value?.keyframes ?? []
    const idx = kfs.findIndex(k => k.distance_from_start_m === distanceM)
    if (idx === -1) return false
    return kfs[idx].locked === true || kfs[idx].inherited === true
  }

  /**
   * `true` si le keyframe à `distanceM` **borde** un segment verrouillé (il est
   * le `from` d'un segment verrouillé, ou le `to` du segment précédent) : le
   * supprimer effacerait la validation d'une portion voisine.
   */
  function isKeyframeLocked(distanceM: number): boolean {
    const kfs = keyframeSet.value?.keyframes ?? []
    const idx = kfs.findIndex(k => k.distance_from_start_m === distanceM)
    if (idx === -1) return false
    return kfs[idx].locked === true || (idx > 0 && kfs[idx - 1].locked === true)
  }

  // --- Actions : sélection / cadre ViewPort ---

  /**
   * Sélectionne la trace à éditer (appelé par le bouton Éditer de l'accueil
   * avant la navigation). À chaque **ouverture** de la vue d'édition :
   *   - le mode validation repart **désactivé** (même s'il était actif lors
   *     d'une session précédente) ;
   *   - la vue repart en « écran vierge » (`editionViewReady` false) — l'icône
   *     ViewPort est alors neutre jusqu'au chargement de la trace.
   * Les verrous persistés des segments ne sont pas touchés.
   */
  function selectTrace(traceId: string, variant: TraceVariant = 'main') {
    selectedTraceId.value = traceId
    selectedVariant.value = variant
    validationMode.value = false
    pauseMode.value = false
    labelMode.value = false
    resetPausePlayback()
    remoteTargeting.value = false
    validationClicks.clear()
    previousSegmentFromDistance = null
    suppressAutoLock = false
    editionViewReady.value = false
  }

  function clearSelection() {
    selectedTraceId.value = null
    selectedVariant.value = 'main'
  }

  function toggleViewportFrame() {
    showViewportFrame.value = !showViewportFrame.value
  }

  /**
   * Change le ratio d'écran de destination et **affiche le cadre ViewPort**
   * (choisir un ratio, c'est vouloir le voir). La sélection du keyframe en
   * cours est remise à zéro car le jeu de keyframes va être rechargé/généré
   * pour le nouveau ratio (EditionMap écoute ce changement).
   */
  function setViewportAspect(aspect: ViewportAspect) {
    if (viewportAspect.value === aspect) return
    viewportAspect.value = aspect
    showViewportFrame.value = true
    selectedKeyframeDistance.value = null
  }

  // --- Actions : lecture ---

  /**
   * Définit le jeu de keyframes et la polyligne de la trace associée.
   *
   * La polyligne sert au déplacement du marker le long de la trace réelle.
   * Deux sources possibles :
   *   - `tracePoints` (priorité) : points riches du backend avec altitude.
   *     Les distances cumulées sont recalculées en 2D (Haversine) pour
   *     rester cohérentes avec les keyframes (distances 2D). L'apport
   *     est l'altitude réelle par point pour le HUD.
   *   - `feature` (fallback) : GeoJSON LineString 2D → polyligne Haversine 2D,
   *     sans altitude.
   * Réinitialise le temps courant à 0 et met la lecture en pause.
   */
  function setKeyframeSet(
    set: KeyframeSet | null,
    feature: GeoJSON.Feature | null = null,
    tracePoints: { lat: number; lon: number; alt: number | null; distance_m: number }[] | null = null,
  ) {
    keyframeSet.value = set
    // Les marques transitoires du mode validation référencent les segments de
    // l'ancien jeu (régénération, changement de ratio) : on les réinitialise.
    validationClicks.clear()
    if (tracePoints && tracePoints.length > 0) {
      tracePolyline.value = buildTracePolylineFromPoints(tracePoints)
    } else {
      tracePolyline.value = feature ? buildTracePolyline(feature) : []
    }
    currentTimeMs.value = 0
    isPlaying.value = false
    resetPausePlayback()
    // Nouveau jeu de keyframes : état de validation reparti à zéro (le segment
    // « précédent » de l'ancien jeu n'existe plus).
    previousSegmentFromDistance = null
    suppressAutoLock = false
    // Sélectionner le premier keyframe pour rendre l'éditeur (Composant B)
    // immédiatement utilisable au chargement.
    selectedKeyframeDistance.value = set?.keyframes[0]?.distance_from_start_m ?? null
  }

  // --- Actions : édition des keyframes (Composant B) ---

  /** Timer de debounce de la sauvegarde automatique. */
  let saveTimer: ReturnType<typeof setTimeout> | null = null
  /** Sauvegarde en attente, avec sa source figée au moment de la programmation. */
  let pendingSave: { set: KeyframeSet; variant: TraceVariant } | null = null

  /** Sauvegarde le jeu de keyframes courant sur disque (best-effort, debounce). */
  function scheduleSave() {
    const set = keyframeSet.value
    if (!set) return
    // La variante est figée ici : une bascule principale ↔ alternative avant
    // l'échéance ne doit pas écrire ce jeu dans le fichier de l'autre source.
    pendingSave = { set, variant: selectedVariant.value }
    if (saveTimer) clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      void flushPendingSave()
    }, 300)
  }

  /**
   * Écrit immédiatement la sauvegarde debouncée en attente, si elle existe.
   *
   * Utile avant une opération qui relit les fichiers sur disque (héritage des
   * keyframes) : une modification récente ne doit pas être écrasée par une
   * écriture plus ancienne arrivée après coup.
   */
  async function flushPendingSave(): Promise<void> {
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    const pending = pendingSave
    pendingSave = null
    if (!pending) return
    try {
      await useKeyframesStore().saveKeyframes(pending.set, pending.variant)
    } catch {
      // Échec best-effort : silencieux (la sauvegarde initiale l'est aussi).
    }
  }

  /** Sélectionne un keyframe (par sa distance) pour l'édition. */
  function selectKeyframe(distanceM: number) {
    const exists = keyframeSet.value?.keyframes.some(
      k => k.distance_from_start_m === distanceM,
    )
    selectedKeyframeDistance.value = exists ? distanceM : null
  }

  /**
   * Met à jour les champs `cam` d'un keyframe identifié par sa distance.
   * Les champs fournis sont écrasés (Partial), les autres conservés.
   *
   * La sauvegarde est **explicite** (bouton Sauvegarder du CameraEditor) :
   * cette action ne persiste pas elle-même, elle marque seulement l'état en
   * mémoire (le bouton Sauvegarder est dégrisé dès qu'une modification
   * intervient).
   */
  function updateKeyframe(distanceM: number, updates: Partial<CamState>) {
    const kf = keyframeSet.value?.keyframes.find(
      k => k.distance_from_start_m === distanceM,
    )
    if (!kf) return
    // Verrouillage : la caméra d'un keyframe dont le segment sortant est validé
    // n'est pas modifiable (l'état du segment précédent n'entre pas en compte).
    if (isKeyframeCamLocked(distanceM)) return
    Object.assign(kf.cam, updates)
  }

  /**
   * Sauvegarde **immédiate** du jeu de keyframes courant sur disque
   * (best-effort). Appelée par le bouton Sauvegarder du CameraEditor.
   */
  function saveKeyframes() {
    const set = keyframeSet.value
    if (!set) return
    // Ne pas perdre une sauvegarde en attente sur l'autre ratio.
    void flushPendingSave()
    void useKeyframesStore()
      .saveKeyframes(set, selectedVariant.value)
      .catch(() => {
        // Échec best-effort : silencieux.
      })
  }

  /**
   * Insère un keyframe à la distance donnée.
   *
   * La caméra est interpolée depuis les keyframes voisins (l'insertion ne
   * modifie pas la trajectoire de la caméra) ; le **traceur** est prélevé sur
   * la trace réelle à cette distance, et non interpolé en corde entre deux
   * keyframes — sinon un keyframe ajouté au milieu d'un long segment se
   * retrouve hors de la trace.
   * Si un keyframe existe déjà à cette distance, la demande est ignorée.
   */
  function addKeyframe(
    distanceM: number,
    cam?: CamState,
    traceur?: TraceurPoint,
  ) {
    const set = keyframeSet.value
    if (!set) return
    const kfs = set.keyframes
    if (kfs.some(k => k.distance_from_start_m === distanceM)) return
    // Verrouillage : on ne peut pas insérer un keyframe dans un segment verrouillé.
    if (distanceM < kfs[0].distance_from_start_m) return
    const insertSeg = findSegment(kfs, distanceM * MS_PER_METER)
    if (isSegmentLocked(insertSeg.prev.distance_from_start_m)) return

    // Interpolation depuis les voisins si valeurs non fournies. La position
    // (caméra et traceur) est prélevée sur la **trace réelle** : interpoller
    // entre deux keyframes éloignés placerait le point sur une corde, hors de
    // la trace. L'orientation, le zoom et le pitch restent interpolés.
    let resolvedCam = cam
    let resolvedTraceur = traceur
    if (!resolvedCam || !resolvedTraceur) {
      const time = distanceM * MS_PER_METER
      const seg = findSegment(kfs, time)
      const sampled =
        tracePolyline.value.length > 0
          ? samplePolylineAt(tracePolyline.value, distanceM)
          : null
      if (!resolvedCam) {
        const interpolated = interpolateCam(seg)
        resolvedCam = sampled
          ? { ...interpolated, lng: sampled.lng, lat: sampled.lat }
          : interpolated
      }
      if (!resolvedTraceur) {
        resolvedTraceur = sampled
          ? {
              lng: sampled.lng,
              lat: sampled.lat,
              altitude: sampled.altitude,
            }
          : {
              // Repli sans polyligne : interpolation entre les voisins.
              lng: seg.prev.traceur.lng +
                (seg.next.traceur.lng - seg.prev.traceur.lng) * seg.ratio,
              lat: seg.prev.traceur.lat +
                (seg.next.traceur.lat - seg.prev.traceur.lat) * seg.ratio,
              altitude:
                seg.prev.traceur.altitude !== null &&
                seg.next.traceur.altitude !== null
                  ? seg.prev.traceur.altitude +
                    (seg.next.traceur.altitude - seg.prev.traceur.altitude) *
                      seg.ratio
                  : null,
            }
      }
    }

    const kf = {
      time_ms: distanceM * MS_PER_METER,
      distance_from_start_m: distanceM,
      cam: resolvedCam,
      traceur: resolvedTraceur!,
    }
    // Insérer en conservant le tri par distance croissante.
    const index = kfs.findIndex(k => k.distance_from_start_m > distanceM)
    if (index === -1) kfs.push(kf)
    else kfs.splice(index, 0, kf)

    // Bornes mises à jour si le keyframe est en extrémité.
    set.total_distance_m = Math.max(set.total_distance_m, distanceM)
    set.total_duration_ms = Math.max(set.total_duration_ms, kf.time_ms)

    selectKeyframe(distanceM)
    scheduleSave()
  }

  /**
   * Supprime un keyframe identifié par sa distance.
   * Le point de départ (km 0, premier keyframe) ne peut pas être supprimé.
   * Au minimum 2 keyframes sont conservés (début + fin de trace).
   * Si le keyframe supprimé était sélectionné, la sélection est effacée.
   */
  function removeKeyframe(distanceM: number) {
    const set = keyframeSet.value
    if (!set || set.keyframes.length <= 2) return
    // Le point de départ (km 0) est intouchable.
    if (distanceM === set.keyframes[0].distance_from_start_m) return
    // Verrouillage : un keyframe bordant un segment verrouillé n'est pas supprimable.
    if (isKeyframeLocked(distanceM)) return
    const index = set.keyframes.findIndex(k => k.distance_from_start_m === distanceM)
    if (index === -1) return
    set.keyframes.splice(index, 1)
    if (selectedKeyframeDistance.value === distanceM) {
      selectedKeyframeDistance.value = null
    }
    scheduleSave()
  }

  function play() {
    if (!keyframeSet.value) return
    // Une phase de pause en cours est reprise telle quelle (entrée, maintien
    // temporisé ou sortie). Seule la pause infinie déclenche la sortie.
    if (activePauseDistance.value !== null) {
      if (
        pausePhase.value === 'holding' &&
        pauseHoldRemainingMs.value === null
      ) {
        startPauseExit()
      }
      isPlaying.value = true
      return
    }
    // Si la lecture est terminée, repartir du début (repositionnement neutre).
    if (currentTimeMs.value >= totalDurationMs.value) {
      currentTimeMs.value = 0
      suppressAutoLock = true
      resetPausePlayback()
    }
    isPlaying.value = true
  }

  function pause() {
    isPlaying.value = false
  }

  function togglePlay() {
    if (isPlaying.value) pause()
    else play()
  }

  /** Bascule la lecture accélérée (bouton double chevron). */
  function toggleAccelerated() {
    accelerated.value = !accelerated.value
  }

  /**
   * Change l'algorithme de génération des keyframes et force la régénération
   * (EditionMap écoute ce changement). La sélection du keyframe est remise à
   * zéro car le jeu de keyframes va être reconstruit.
   */
  function setKeyframeAlgorithm(algo: 'frustum' | 'simple') {
    if (keyframeAlgorithm.value === algo) return
    keyframeAlgorithm.value = algo
    selectedKeyframeDistance.value = null
  }

  /**
   * Change la distance minimale entre keyframes (m) pour l'algorithme frustum.
   * Clampée à [200, 5000] et arrondie au pas de 50. Force la régénération.
   */
  function setMinKeyframeGapM(m: number) {
    const clamped = Math.min(5000, Math.max(200, m))
    const stepped = Math.round(clamped / 50) * 50
    if (minKeyframeGapM.value === stepped) return
    minKeyframeGapM.value = stepped
    selectedKeyframeDistance.value = null
  }

  /**
   * Applique les paramètres d'édition du panneau Paramètres au store.
   *
   * Lit les valeurs par dotted path dans `settingsStore.settings` (avec repli
   * sur les défauts) et les répercute sur l'état. `includeViewport` ne vaut
   * `true` qu'à **l'ouverture** de la vue : le « viewport par défaut » fixe
   * alors le ratio initial. En cours de session (`false`), le viewport n'est
   * **pas** touché ici — un watch dédié sur la valeur persistée du paramètre
   * (EditionCamera.vue) bascule le ratio actif quand **c'est ce paramètre** qui
   * change, sans écraser le flip-flop ViewPort à la sauvegarde d'un autre
   * paramètre.
   *
   * Algorithme / gap min : les watchers d'EditionMap déclenchent la
   * régénération. Couleurs / zoom / pitch : consommés réactivement.
   */
  function applySettings(includeViewport: boolean) {
    const settings = useSettingsStore()
    const read = (path: string, fallback: unknown) =>
      settings.settings.find(d => d.path === path)?.value ?? fallback

    const algo = read(SETTING_ALGORITHM, 'frustum')
    if (algo === 'frustum' || algo === 'simple') keyframeAlgorithm.value = algo

    const gap = Number(read(SETTING_GAP_MIN, 1000))
    if (!Number.isNaN(gap)) minKeyframeGapM.value = Math.min(5000, Math.max(200, gap))

    const zoom = Number(read(SETTING_ZOOM_DEFAULT, 16))
    if (!Number.isNaN(zoom)) defaultZoom.value = Math.min(22, Math.max(1, zoom))

    const pitch = Number(read(SETTING_PITCH_DEFAULT, 60))
    if (!Number.isNaN(pitch)) defaultPitch.value = Math.min(85, Math.max(0, pitch))

    const trace = read(SETTING_TRACE_COLOR, '#F44336FF')
    if (typeof trace === 'string' && isValidHexAlpha(trace)) traceColor.value = trace

    const cursor = read(SETTING_CURSOR_COLOR, '#FFD600FF')
    if (typeof cursor === 'string' && isValidHexAlpha(cursor)) cursorColor.value = cursor

    const width = Number(read(SETTING_TRACE_WIDTH, 4))
    if (!Number.isNaN(width)) traceWidth.value = Math.min(20, Math.max(1, width))

    const fly = Number(read(SETTING_FLY_TO_DURATION, 250))
    if (!Number.isNaN(fly)) flyToDurationMs.value = Math.min(1000, Math.max(100, fly))

    const accel = Number(read(SETTING_PLAYBACK_ACCELERATION, 2))
    if (!Number.isNaN(accel)) acceleration.value = Math.min(8, Math.max(1.5, accel))

    // Valeurs par défaut des étiquettes (mode étiquettes).
    const orientation = read(SETTING_LABEL_ORIENTATION, 'center')
    if (
      orientation === 'center' ||
      orientation === 'left' ||
      orientation === 'right'
    ) {
      labelDefaultOrientation.value = orientation
    }
    const pre = Number(read(SETTING_LABEL_PRE, 1000))
    if (!Number.isNaN(pre)) labelDefaultPreM.value = clampPrePost(pre, 1000)
    const post = Number(read(SETTING_LABEL_POST, 1000))
    if (!Number.isNaN(post)) labelDefaultPostM.value = clampPrePost(post, 1000)
    const labelZoom = Number(read(SETTING_LABEL_ZOOM, LABEL_ZOOM_DEFAULT_PCT))
    if (!Number.isNaN(labelZoom)) {
      labelDefaultZoomPct.value = clampZoomPct(labelZoom)
    }

    // Étiquettes automatiques : trois sets `Edition.Etiquettes.<Set>.*`.
    // Départ : pas de pré-visualisation (début de trace) ; Arrivée : pas de
    // post-visualisation (fin de trace) — les paramètres correspondants
    // n'existent pas.
    const readAutoSettings = (
      prefix: string,
      fixedPre?: number,
      fixedPost?: number,
    ): AutoLabelSettings => {
      const raw = read(`${prefix}.etiquette`, '')
      let folder = ''
      let base = ''
      if (typeof raw === 'string') {
        const separator = raw.indexOf('|')
        if (separator >= 0) {
          folder = raw.slice(0, separator)
          base = raw.slice(separator + 1)
        }
      }
      const orientation = read(`${prefix}.orientation`, 'center')
      const zoom = Number(read(`${prefix}.zoom`, LABEL_ZOOM_DEFAULT_PCT))
      const pre = fixedPre ?? Number(read(`${prefix}.pre`, 1000))
      const post = fixedPost ?? Number(read(`${prefix}.post`, 1000))
      return {
        folder,
        base,
        orientation:
          orientation === 'left' || orientation === 'right' ? orientation : 'center',
        zoomPct: clampZoomPct(zoom),
        preM: clampPrePost(pre, fixedPre ?? 1000),
        postM: clampPrePost(post, fixedPost ?? 1000),
      }
    }
    labelAutoStart.value = readAutoSettings('Edition.Etiquettes.Depart', 0)
    labelAutoDistance.value = readAutoSettings('Edition.Etiquettes.Distance')
    labelAutoEnd.value = readAutoSettings('Edition.Etiquettes.Arrivee', undefined, 0)

    // Viewport / affichages (télémétrie, caps) : appliqués à l'ouverture
    // (`includeViewport`) — la valeur initiale. En cours de session, les mises à
    // jour live sont pilotées par des watchers dédiés sur les valeurs persistées
    // (cf. EditionCamera.vue), pour ne pas écraser les bascules manuelles
    // (flip-flop ViewPort, boutons Fermer) quand un autre paramètre change.
    if (includeViewport) {
      const vp = read(SETTING_VIEWPORT_DEFAULT, '16:9')
      if (vp === '16:9' || vp === '4:3') viewportAspect.value = vp
      const telemetry = read(SETTING_SHOW_TELEMETRY, false)
      showTelemetryHud.value = telemetry === true
      const hcp = read(SETTING_SHOW_HEADING_CHANGES, false)
      showHeadingChangesPanel.value = hcp === true
    }
  }

  /**
   * Change le seuil de détection des changements de cap « brutaux » (°/km).
   * Clampé à [10, 1000] et arrondi au pas de 5. Simple filtre d'affichage :
   * aucune régénération des keyframes.
   */
  function setHeadingChangeThreshold(rate: number) {
    const clamped = Math.min(1000, Math.max(10, rate))
    const stepped = Math.round(clamped / 5) * 5
    if (headingChangeThresholdDegPerKm.value === stepped) return
    headingChangeThresholdDegPerKm.value = stepped
  }

  /** Affiche / masque le panneau « Changements de cap brutaux ». */
  function toggleHeadingChangesPanel() {
    showHeadingChangesPanel.value = !showHeadingChangesPanel.value
  }

  /** Fixe l'affichage du panneau « Changements de cap brutaux » (paramètre). */
  function setHeadingChangesPanel(visible: boolean) {
    showHeadingChangesPanel.value = visible
  }

  /** Fixe l'affichage du HUD de télémétrie (fermeture via son bouton). */
  function setTelemetryHud(visible: boolean) {
    showTelemetryHud.value = visible
  }

  /** Active/désactive la croix de visée pilotée par la télécommande. */
  function setRemoteTargeting(active: boolean) {
    remoteTargeting.value = active
  }

  // --- Mode validation & verrous de segments ---

  /**
   * Segments « signalés » pendant le **parcours courant** en mode validation
   * (touche Entrée ou clic carte). Set transitoire : sert uniquement de garde
   * anti re-verrouillage automatique du watcher. Les traits bleus, eux, sont
   * **persistés** dans `Keyframe.marks` (fichier keyframes).
   */
  const validationClicks = reactive(new Set<number>())
  /** Dernier segment parcouru (pour verrouiller à la sortie). */
  let previousSegmentFromDistance: number | null = null
  /**
   * `true` pendant un **seek manuel** (clic timeline, navigation RdV, km0,
   * animation fly-to) : l'auto-verrouillage est alors **neutre** — aucun
   * verrouillage ni consommation de marque. Levé à la prochaine avancée
   * naturelle `tick()`.
   */
  let suppressAutoLock = false

  /** Bascule le mode validation (réinitialise l'état transitoire). */
  function toggleValidationMode() {
    validationMode.value = !validationMode.value
    if (validationMode.value) {
      pauseMode.value = false
      labelMode.value = false
    }
    validationClicks.clear()
    previousSegmentFromDistance = currentSegmentFromDistance.value
    suppressAutoLock = false
  }

  /**
   * Bascule le mode pauses (exclusif avec les modes validation et étiquettes).
   * En entrant dans le mode, l'état transitoire du parcours de validation est
   * remis à zéro : aucun segment ne doit être verrouillé par un reste de
   * session.
   */
  function togglePauseMode() {
    pauseMode.value = !pauseMode.value
    if (!pauseMode.value) return
    validationMode.value = false
    labelMode.value = false
    validationClicks.clear()
    previousSegmentFromDistance = null
    suppressAutoLock = false
  }

  /**
   * Bascule le mode étiquettes (exclusif avec les modes validation et pauses).
   * En entrant dans le mode, l'état transitoire du parcours de validation est
   * remis à zéro et toute pause de lecture est annulée.
   */
  function toggleLabelMode() {
    labelMode.value = !labelMode.value
    if (!labelMode.value) return
    validationMode.value = false
    pauseMode.value = false
    resetPausePlayback()
    validationClicks.clear()
    previousSegmentFromDistance = null
    suppressAutoLock = false
  }

  /**
   * En mode validation : signale un « problème » sur le segment courant — il
   * reste **déverrouillé dans tous les cas** : on mémorise le segment (il ne
   * sera pas re-verrouillé à sa sortie pendant **ce parcours**) **et** on le
   * déverrouille explicitement s'il était déjà verrouillé. Un trait bleu
   * **persisté** est posé à la distance du curseur d'avancement (plusieurs
   * possibles par segment). Appelé par un clic sur la carte ou la touche Entrée.
   */
  function markValidationClick() {
    if (!validationMode.value) return
    const d = currentSegmentFromDistance.value
    if (d === null) return
    // Un segment hérité reste verrouillé : le détachement passe par une
    // confirmation explicite (`overrideInheritedSegment`).
    if (isSegmentInherited(d)) return
    const set = keyframeSet.value
    const kf = set?.keyframes.find(k => k.distance_from_start_m === d)
    if (!set || !kf) return
    if (!kf.marks) kf.marks = []
    kf.marks.push(currentDistanceM.value)
    validationClicks.add(d)
    if (isSegmentLocked(d)) unlockSegment(d)
    saveKeyframes()
  }

  /** Verrouille le segment partant de `fromDistanceM` et persiste. */
  function lockSegment(fromDistanceM: number) {
    const set = keyframeSet.value
    if (!set) return
    const kf = set.keyframes.find(k => k.distance_from_start_m === fromDistanceM)
    if (!kf || kf.locked) return
    kf.locked = true
    // Un segment verrouillé n'est plus « signalé » : ses traits bleus
    // persistés sont supprimés et sa protection de parcours levée.
    delete kf.marks
    validationClicks.delete(fromDistanceM)
    saveKeyframes()
  }

  /**
   * Déverrouille le segment partant de `fromDistanceM` et persiste.
   *
   * Le déverrouillage manuel protège le segment du **re-verrouillage
   * automatique** — uniquement pendant **ce parcours** (la garde est consommée
   * à la sortie par le watcher) : sans cela, naviguer vers un autre segment
   * (le seek du double-clic) ferait « quitter » ce segment au watcher, qui le
   * reverrouillerait aussitôt. Aucune marque persistée n'est posée ici
   * (contrairement à l'Entrée / clic carte).
   */
  function unlockSegment(fromDistanceM: number) {
    // Un segment hérité ne se déverrouille pas directement : il doit d'abord
    // être détaché de la principale (action confirmée).
    if (isSegmentInherited(fromDistanceM)) return
    validationClicks.add(fromDistanceM)
    const set = keyframeSet.value
    if (!set) return
    const kf = set.keyframes.find(k => k.distance_from_start_m === fromDistanceM)
    if (!kf?.locked) return
    kf.locked = false
    saveKeyframes()
  }

  /** Bascule l'état du verrou d'un segment (appui long sur la timeline RdV). */
  function toggleSegmentLock(fromDistanceM: number) {
    if (isSegmentLocked(fromDistanceM)) unlockSegment(fromDistanceM)
    else lockSegment(fromDistanceM)
  }

  /**
   * Valide explicitement le segment courant depuis la télécommande : il est
   * verrouillé et persisté, comme une traversée sans clic en mode validation.
   * Un segment hérité n'est pas modifiable sans détachement explicite.
   */
  function validateCurrentSegment() {
    const from = currentSegmentFromDistance.value
    if (from === null || isSegmentInherited(from)) return
    lockSegment(from)
  }

  /**
   * Invalide le segment courant depuis la télécommande : il est déverrouillé
   * et une marque persistée est posée à la position du curseur, sans exiger
   * le mode validation (contrairement à `markValidationClick`).
   */
  function invalidateCurrentSegment() {
    const from = currentSegmentFromDistance.value
    if (from === null || isSegmentInherited(from)) return
    const set = keyframeSet.value
    const keyframe = set?.keyframes.find(k => k.distance_from_start_m === from)
    if (!set || !keyframe) return
    if (!keyframe.marks) keyframe.marks = []
    keyframe.marks.push(currentDistanceM.value)
    validationClicks.add(from)
    if (keyframe.locked) keyframe.locked = false
    saveKeyframes()
  }

  /**
   * **Détache** un segment hérité de la trace principale, après confirmation
   * de l'opérateur : il devient propre à l'alternative (déverrouillé et
   * éditable) et la synchronisation suivante ne le réécrase plus.
   */
  function overrideInheritedSegment(fromDistanceM: number): void {
    const set = keyframeSet.value
    const kf = set?.keyframes.find(
      keyframe => keyframe.distance_from_start_m === fromDistanceM,
    )
    if (!set || !kf || kf.inherited !== true) return
    kf.inherited = false
    delete kf.inheritedFromDistance
    kf.locked = false
    kf.localOverride = true
    saveKeyframes()
  }

  // En validation : quand le curseur quitte un segment —
  //   - sans marque posée pendant **ce parcours** → le segment est verrouillé
  //     et ses traits bleus persistés sont supprimés ;
  //   - avec une marque posée pendant ce parcours → il reste déverrouillé, et
  //     la marque est **consommée** (elle ne protège plus les parcours
  //     suivants : un re-parcours sans Entrée le reverrouillera).
  // Un **seek manuel** (clic timeline, navigation RdV, km0, animation fly-to —
  // signal `suppressAutoLock`) est totalement **neutre** : ni verrouillage,
  // ni consommation de marque. Seule la progression naturelle de la lecture
  // (`tick`) traverse et verrouille.
  watch(currentSegmentFromDistance, (newFrom) => {
    if (!validationMode.value) return
    const prev = previousSegmentFromDistance
    previousSegmentFromDistance = newFrom
    if (prev === null || prev === newFrom) return
    if (suppressAutoLock) return
    if (!validationClicks.has(prev)) {
      lockSegment(prev)
    }
    validationClicks.delete(prev)
  })

  /** Se positionne à une distance cumulée donnée (m), clampée à la trace. */
  function seekToDistance(distanceM: number) {
    // Un seek manuel annule toute pause en cours de lecture.
    resetPausePlayback()
    // Seek manuel : **neutre** pour le mode validation — les segments
    // traversés ne sont pas verrouillés. Le signal est levé jusqu'à la
    // prochaine avancée naturelle `tick()` (et couvre aussi les frames de
    // l'animation fly-to qui suivent).
    suppressAutoLock = true
    const t = distanceM * MS_PER_METER
    currentTimeMs.value = Math.min(
      totalDurationMs.value,
      Math.max(0, t),
    )
  }

  // --- Navigation entre points de RdV ---

  /**
   * Distance en dessous de laquelle on considère qu'on est déjà sur un RdV
   * (pour passer au RdV précédent/suivant **de ce point**).
   */
  const RDV_EPSILON_M = 0.5

  /** Point de RdV suivant (strictement après la position courante), ou null. */
  const nextRdv = computed(() => {
    const kfs = keyframeSet.value?.keyframes ?? []
    const cur = currentDistanceM.value
    return kfs.find(k => k.distance_from_start_m > cur + RDV_EPSILON_M) ?? null
  })

  /** Point de RdV précédent (strictement avant la position courante), ou null. */
  const prevRdv = computed(() => {
    const kfs = keyframeSet.value?.keyframes ?? []
    const cur = currentDistanceM.value
    let prev: Keyframe | undefined
    for (const k of kfs) {
      if (k.distance_from_start_m < cur - RDV_EPSILON_M) prev = k
      else break
    }
    return prev ?? null
  })

  /** `true` si un point de RdV suivant existe (grise le bouton sinon). */
  const canGoNextRdv = computed(() => nextRdv.value !== null)

  /** `true` si un point de RdV précédent existe (grise le bouton sinon). */
  const canGoPrevRdv = computed(() => prevRdv.value !== null)

  /**
   * Va au point de RdV suivant et le sélectionne pour l'édition.
   * **Met en pause** si la lecture est active.
   */
  function goToNextRdv() {
    const next = nextRdv.value
    if (!next) return
    if (isPlaying.value) pause()
    seekToDistance(next.distance_from_start_m)
    selectKeyframe(next.distance_from_start_m)
  }

  /**
   * Va au point de RdV précédent et le sélectionne pour l'édition.
   * **Met en pause** si la lecture est active.
   */
  function goToPrevRdv() {
    const prev = prevRdv.value
    if (!prev) return
    if (isPlaying.value) pause()
    seekToDistance(prev.distance_from_start_m)
    selectKeyframe(prev.distance_from_start_m)
  }

  /**
   * Va à la pause suivante et la place sous le curseur pour l'édition.
   * **Met en pause** si la lecture est active.
   */
  function goToNextPause() {
    const target = nextPause.value
    if (!target) return
    if (isPlaying.value) pause()
    seekToDistance(target.distance_from_start_m)
  }

  /**
   * Va à la pause précédente et la place sous le curseur pour l'édition.
   * **Met en pause** si la lecture est active.
   */
  function goToPrevPause() {
    const target = prevPause.value
    if (!target) return
    if (isPlaying.value) pause()
    seekToDistance(target.distance_from_start_m)
  }

  /**
   * Va à l'étiquette suivante et place son ancre sous le curseur.
   * **Met en pause** si la lecture est active.
   */
  function goToNextLabel() {
    const target = nextLabel.value
    if (!target) return
    if (isPlaying.value) pause()
    seekToDistance(target.distance_from_start_m)
  }

  /**
   * Va à l'étiquette précédente et place son ancre sous le curseur.
   * **Met en pause** si la lecture est active.
   */
  function goToPrevLabel() {
    const target = prevLabel.value
    if (!target) return
    if (isPlaying.value) pause()
    seekToDistance(target.distance_from_start_m)
  }

  // --- Lecture : phases de pause caméra ---

  /** Remet la lecture dans l'état sans pause (fin, seek, nouveau jeu). */
  function resetPausePlayback(): void {
    activePauseDistance.value = null
    pausePhase.value = 'idle'
    pauseHoldRemainingMs.value = null
    pauseTransitionElapsedMs.value = 0
    pauseEntryCam = null
    pauseExitCam = null
  }

  /** Démarre la transition de sortie d'une pause (retour à la trace). */
  function startPauseExit(): void {
    const pause = activePause.value
    if (!pause) {
      resetPausePlayback()
      return
    }
    pauseExitCam = baseCamAtCurrentTime()
    pausePhase.value = 'leaving'
    pauseTransitionElapsedMs.value = 0
    pauseHoldRemainingMs.value = null
  }

  // Une pause supprimée pendant sa lecture ne doit pas bloquer le curseur.
  watch(activePause, pause => {
    if (activePauseDistance.value !== null && !pause) resetPausePlayback()
  })

  /**
   * Avance le temps courant du delta écoulé (multiplié par la vitesse).
   * À appeler à chaque frame par la boucle d'animation.
   *
   * Une pause franchie par l'avancement naturel déclenche une séquence
   * `entering → holding → leaving` : la distance est **gelée** pendant toute la
   * séquence, la caméra rejoint la vue de la pause puis revient à celle de la
   * trace. Une durée `0` arrête la lecture en fin d'entrée (reprise manuelle).
   *
   * @param deltaMs - Temps réel écoulé depuis la frame précédente (ms).
   */
  function tick(deltaMs: number) {
    if (!isPlaying.value || !keyframeSet.value) return
    // La progression naturelle de la lecture réactive l'auto-verrouillage
    // après un seek manuel : les traversées suivantes verrouillent à nouveau.
    suppressAutoLock = false

    // Phase de pause active : la distance et le temps de parcours sont gelés.
    if (activePauseDistance.value !== null) {
      const duration = Math.max(1, flyToDurationMs.value)

      if (pausePhase.value === 'entering') {
        pauseTransitionElapsedMs.value += deltaMs * speed.value
        if (pauseTransitionElapsedMs.value >= duration) {
          pauseTransitionElapsedMs.value = duration
          const pause = activePause.value
          if (!pause) {
            resetPausePlayback()
            return
          }
          pausePhase.value = 'holding'
          if (pause.duration_s === 0) {
            // Pause infinie : arrêt en fin d'entrée, reprise manuelle.
            pauseHoldRemainingMs.value = null
            isPlaying.value = false
          } else {
            pauseHoldRemainingMs.value = pause.duration_s * 1000
          }
        }
        return
      }

      if (pausePhase.value === 'holding') {
        if (pauseHoldRemainingMs.value === null) {
          // Pause infinie : l'arrêt a été posé à la fin de l'entrée.
          isPlaying.value = false
          return
        }
        pauseHoldRemainingMs.value -= deltaMs * speed.value
        if (pauseHoldRemainingMs.value <= 0) startPauseExit()
        return
      }

      if (pausePhase.value === 'leaving') {
        pauseTransitionElapsedMs.value += deltaMs * speed.value
        if (pauseTransitionElapsedMs.value >= duration) resetPausePlayback()
        return
      }

      // Phase incohérente (ne devrait pas arriver) : on nettoie.
      resetPausePlayback()
      return
    }

    // Détection de la prochaine pause franchie par l'avancement naturel.
    const next = currentTimeMs.value + deltaMs * speed.value
    const upcoming = findPauseAhead(activePauses.value, currentDistanceM.value)
    if (upcoming && upcoming.distance_from_start_m * MS_PER_METER <= next) {
      pauseEntryCam = baseCamAtCurrentTime()
      currentTimeMs.value = upcoming.distance_from_start_m * MS_PER_METER
      activePauseDistance.value = upcoming.distance_from_start_m
      pausePhase.value = 'entering'
      pauseTransitionElapsedMs.value = 0
      pauseHoldRemainingMs.value = null
      return
    }

    if (next >= totalDurationMs.value) {
      currentTimeMs.value = totalDurationMs.value
      isPlaying.value = false // pause automatique à la fin
    } else {
      currentTimeMs.value = next
    }
  }

  return {
    // État : sélection / cadre
    selectedTraceId,
    selectedVariant,
    showViewportFrame,
    remoteTargeting,
    editionViewReady,
    viewportAspect,
    // État : lecture
    keyframeSet,
    isPlaying,
    speed,
    acceleration,
    accelerated,
    currentTimeMs,
    // Getters
    hasKeyframes,
    totalDistanceM,
    totalDistanceKm,
    totalDurationMs,
    currentDistanceM,
    currentDistanceKm,
    progressRatio,
    currentSegment,
    interpolatedCam,
    interpolatedTraceur,
    markerDistanceM,
    markerRelativeBearing,
    altitudeAtDistance,
    selectedKeyframe,
    currentKeyframe,
    activePauses,
    currentPause,
    canGoNextPause,
    canGoPrevPause,
    activeLabels,
    visibleLabels,
    currentLabel,
    canGoNextLabel,
    canGoPrevLabel,
    positionAtDistance,
    // État : analyse des changements de cap
    headingChanges,
    brutalHeadingChanges,
    headingChangeThresholdDegPerKm,
    showHeadingChangesPanel,
    // État : verrous de segments (mode validation)
    validationMode,
    pauseMode,
    labelMode,
    lockedSegmentFromDistances,
    currentSegmentFromDistance,
    // État : édition keyframes
    selectedKeyframeDistance,
    // État : algorithme de génération
    keyframeAlgorithm,
    minKeyframeGapM,
    // État : paramètres d'édition (panneau Paramètres)
    defaultZoom,
    defaultPitch,
    labelDefaultOrientation,
    labelDefaultPreM,
    labelDefaultPostM,
    labelDefaultZoomPct,
    labelAutoStart,
    labelAutoDistance,
    labelAutoEnd,
    traceColor,
    cursorColor,
    traceWidth,
    flyToDurationMs,
    showTelemetryHud,
    // Actions : sélection / cadre
    selectTrace,
    clearSelection,
    toggleViewportFrame,
    setViewportAspect,
    // Actions : paramètres d'édition
    applySettings,
    // Actions : analyse des changements de cap
    setHeadingChangeThreshold,
    toggleHeadingChangesPanel,
    setHeadingChangesPanel,
    setTelemetryHud,
    setRemoteTargeting,
    // Actions : mode validation & verrous
    toggleValidationMode,
    togglePauseMode,
    toggleLabelMode,
    markValidationClick,
    toggleSegmentLock,
    validateCurrentSegment,
    invalidateCurrentSegment,
    isSegmentLocked,
    isSegmentInherited,
    overrideInheritedSegment,
    isKeyframeCamLocked,
    isKeyframeLocked,
    // Actions : édition keyframes
    selectKeyframe,
    updateKeyframe,
    saveKeyframes,
    flushPendingSave,
    addKeyframe,
    removeKeyframe,
    // Actions : lecture
    setKeyframeSet,
    play,
    pause,
    togglePlay,
    toggleAccelerated,
    setKeyframeAlgorithm,
    setMinKeyframeGapM,
    seekToDistance,
    tick,
    // Navigation entre points de RdV
    canGoNextRdv,
    canGoPrevRdv,
    goToNextRdv,
    goToPrevRdv,
    // Navigation entre pauses caméra
    goToNextPause,
    goToPrevPause,
    // Navigation entre étiquettes
    goToNextLabel,
    goToPrevLabel,
  }
})
