// Store Pinia du module Audit GPX.
//
// Miroir exact des structs Rust définies dans src-tauri/src/gpx_audit/types.rs
// (elles-mêmes sérialisées en camelCase). Pattern Setup Store (conforme à
// docs/CONVENTIONS.md).
//
// Point de contrat : le store ne fait **aucun calcul métier**. Il délègue tout
// le travail lourd aux commandes Tauri (src-tauri/src/gpx_audit/commands.rs) et
// se contente de conserver l'état, d'exposer des getters dérivés et
// d'orchestrer les appels.
//
// État **archivé** (avenant à la décision 6) : le travail est écrit sur disque
// au fil des actions, via `audit_save_state` (`traces/{trace_id}/audit.json`).
// L'archive sert la **reprise** d'une session interrompue (`needs_review`) et la
// **consultation** d'un audit validé (`clean`). La consultation est verrouillée
// en lecture seule tant que l'édition caméra dépasse le seuil paramétré ;
// `unlockEdition` la lève pour la session, et la réapplication réécrit le GPX.

import { defineStore } from 'pinia'
import { ref, shallowRef, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { useCommunesStore } from './communes'
import { useTunnelsStore } from './tunnels'
import { useKeyframesStore } from './keyframes'
import { usePausesStore } from './pauses'
import { useLabelsStore } from './labels'
import { useTracesStore } from './traces'
import { useUiStore } from './ui'
import { EDITION_ASPECTS } from '../utils/editionProgress'
import {
  auditSignature,
  planAuditExit,
  type AuditExitAction,
} from '../utils/auditExit'
import { cumulativeDistances } from '../utils/altitudeProfile'
import type { TraceMetadata } from './traces'

// ─── Types primaires ──────────────────────────────────────────────────

export type FindingKind = 'ar' | 'rp'
export type FindingStatus = 'pending' | 'corrected' | 'fp'
export type CorrectionType = 'delete' | 'route-car' | 'route-bike'
export type PartRole = 'warn' | 'info'

// ─── Structures ───────────────────────────────────────────────────────

export interface AuditPoint {
  id: number
  lat: number
  lon: number
  ele?: number | null
}

export interface LatLon {
  lat: number
  lon: number
  /** Altitude ORS (m), quand le service la renvoie. */
  ele?: number | null
}

export interface FindingPair {
  aid: number
  bid: number
  a: number
  b: number
  d: number
}

export interface FindingPart {
  s: number
  e: number
  role: PartRole
  text: string
}

export interface FindingContext {
  up: number | null
  dn: number | null
}

export interface FindingContextIds {
  up: number | null
  dn: number | null
}

export interface UndoDelete {
  type: 'delete'
  origPts: AuditPoint[]
  anchorLeftId: number | null
  anchorRightId: number | null
  firstNo: number
  absorbedFp: Finding[]
}

export interface UndoRoute {
  type: 'route'
  origPts: AuditPoint[]
  insertedIds: number[]
  routePts: LatLon[]
  startPt: LatLon
  endPt: LatLon
  firstNo: number
  absorbedFp: Finding[]
}

export type UndoRecord = UndoDelete | UndoRoute

export interface Finding {
  id: string
  kind: FindingKind
  label: string
  summary: string
  peak: number
  peakId: number
  pairs: FindingPair[]
  pairIdx: number[]

  // AR uniquement
  ecart: number | null
  d1: number | null
  d2: number | null

  // RP uniquement
  totalAngle: number | null
  turnText: string | null
  coreIds: number[]

  zoneIds: number[]
  ctxIds: FindingContextIds
  ctx: FindingContext
  parts: FindingPart[]

  status: FindingStatus
  correction: CorrectionType | null
  undo: UndoRecord | null

  // Champ technique côté front (non sérialisé par Rust).
  // Rempli par le composant carte après calcul des bornes LngLatBounds.
  _bounds?: unknown
}

export interface AuditParams {
  consolM: number
  tolDeg: number
  pairM: number
  maxpairs: number
  segM: number
  closeM: number
  angleDeg: number
}

export interface AuditDetectionResult {
  traceId: string
  points: AuditPoint[]
  totalDistanceM: number
  findings: Finding[]
  params: AuditParams
  durationMs: number
}

export interface AuditState {
  points: AuditPoint[]
  findings: Finding[]
}

// ─── Éditions manuelles de la trace (mini éditeur) ────────────────────

/** Nature d'une édition : déport d'une extrémité ou portion remplacée. */
export type EditKind = 'start' | 'end' | 'portion'
/** Profil d'un segment : routé voiture, routé vélo, ou tracé manuel (droit). */
export type EditProfile = 'car' | 'bike' | 'manual'

export interface EditSegment {
  profile: EditProfile
  startId: number
  endId: number
  pointIds: number[]
  /** Nombre de ré-routages subis depuis la création. */
  reroutes: number
}

export interface EditUndo {
  origPts: AuditPoint[]
  firstNo: number
  absorbedFp: Finding[]
}

/** Édition appliquée à la trace de travail (miroir de `TraceEdit`). */
export interface TraceEdit {
  id: string
  kind: EditKind
  segments: EditSegment[]
  insertedIds: number[]
  /** Ancre conservée avant le bloc inséré (arrivée, portion), si elle existe. */
  anchorBeforeId?: number | null
  /** Ancre conservée après le bloc inséré (départ, portion), si elle existe. */
  anchorAfterId?: number | null
  undo: EditUndo
}

/** État retourné par les commandes d'édition. */
export interface AuditEditState {
  points: AuditPoint[]
  findings: Finding[]
  edits: TraceEdit[]
}

/** Borne d'un segment demandé : point du bloc inséré ou ancre conservée. */
export type EditBoundary = { pointIndex: number } | { anchorId: number }

export interface EditSegmentInput {
  profile: EditProfile
  start: EditBoundary
  end: EditBoundary
}

export interface EditInputPoint {
  lat: number
  lon: number
  ele?: number | null
}

/** Charge utile d'une édition (`audit_apply_edit`). */
export interface ApplyEditPayload {
  kind: EditKind
  /** Plage remplacée (indexes inclusifs), ou `null` pour un prolongement. */
  removed: { start: number; end: number } | null
  /** Points insérés, dans l'ordre de la trace, bornes comprises. */
  points: EditInputPoint[]
  segments: EditSegmentInput[]
}

/** Segment sélectionné sur la carte (menu de ré-routage du panneau). */
export interface SelectedEditSegment {
  editId: string
  segmentIndex: number
  /** Cadrer toute la modification (clic dans la liste) plutôt qu'un segment. */
  whole?: boolean
}

// ─── Éditeur de trace (état de la session en cours) ───────────────────

/** Mode de l'éditeur : déport du départ, de l'arrivée, ou portion. */
export type EditorMode = 'start' | 'end' | 'portion'

/**
 * Nœud du chemin en cours de construction : ancre de la trace (`anchorId`
 * renseigné) ou point de passage libre.
 */
export interface EditNode {
  lat: number
  lon: number
  /** Altitude du point libre, quand ORS la fournit. */
  ele?: number | null
  anchorId: number | null
}

/** État d'un segment en cours : en attente de calcul, prêt, ou en échec. */
export type EditSegmentStatus = 'idle' | 'pending' | 'ready' | 'error'

// ─── Archive disque de l'audit (`traces/{trace_id}/audit.json`) ───────

/**
 * Miroir de `gpx_audit::archive::AuditArchive` : l'état complet d'un audit
 * (trace de travail, findings, traitements) tel qu'il est écrit sur disque.
 */
export interface AuditArchive {
  version: number
  traceId: string
  updatedAt: string
  validated: boolean
  params: AuditParams
  totalDistanceM: number
  points: AuditPoint[]
  findings: Finding[]
  /** Éditions manuelles de la trace (absentes des archives antérieures). */
  edits?: TraceEdit[]
}

// ─── Éléments de rendu de la carte (commande `audit_map_overlay`) ─────

export interface RpAnchors {
  up: number
  dn: number
  natural: boolean
  center: LatLon | null
  radiusM: number | null
}

export interface LabelItem {
  index: number
  lat: number
  lon: number
  no: number
  cls: string
  dx: number
  dy: number
}

export interface MapOverlay {
  id: string
  anchors: RpAnchors | null
  labels: LabelItem[]
}

// ─── Aperçu d'une suppression (commande `audit_delete_preview`) ───────

export interface PreviewPointStyle {
  index: number
  kept: boolean
  isAnchor: boolean
}

export interface PreviewCursor {
  index: number
  lat: number
  lon: number
  /** « conservé » ou « bord de trace » (curseur AR aux extrémités). */
  title: string
}

// ─── Routage OpenRouteService (échanges et aperçu) ────────────────────

/** Un tracé obtenu d'OpenRouteService. */
export interface OrsRoute {
  coords: LatLon[]
  /** Longueur annoncée par ORS (m). */
  distance: number
  /** Durée annoncée par ORS (s). */
  duration: number
}

/** Aperçu de routage en attente de choix (IHM §7.3, §7.5). */
export interface RoutePreview {
  car: OrsRoute | null
  bike: OrsRoute | null
  /** Les deux tracés sont identiques (radios masqués). */
  identical: boolean
  /**
   * Profil retenu à l'application : l'aperçu de ce tracé porte le liseré blanc.
   * Forcé à la voiture quand les deux tracés sont identiques.
   */
  profile: 'driving-car' | 'cycling-road'
  /** Ancres conservées : la zone remplacée est `[start+1 .. end-1]`. */
  start: number
  end: number
}

export interface DeletePreview {
  /** Bornes effectives après clampage — réécrites dans les curseurs. */
  start: number
  end: number
  points: PreviewPointStyle[]
  /** Tronçons bleus des points conservés, chacun sa polyligne. */
  join: LatLon[][]
  /** Tracé gris de la partie de trace qui sera supprimée. */
  removed: LatLon[]
  /** Vecteur jaune du substituant : du premier au dernier point supprimé. */
  vector: LatLon[]
  cursors: PreviewCursor[]
  labels: LabelItem[]
  countStart: string
  countEnd: string
}

// ─── Store ────────────────────────────────────────────────────────────

/** Mode d'ouverture d'une session d'audit, décidé par la vue. */
export interface AuditRestoreMode {
  /** La trace est `clean` : l'audit a déjà été appliqué. */
  clean: boolean
  /**
   * L'audit est verrouillé en consultation : l'édition 3D dépasse le seuil
   * paramétré. Faux pour un audit appliqué sous le seuil, qui reste modifiable.
   */
  locked: boolean
}

// ─── Trace alternative ────────────────────────────────────────────────

/** Vue IPC de l'état éditable de la trace alternative. */
export interface AlternativeStateView {
  traceId: string
  points: AuditPoint[]
  edits: TraceEdit[]
  distanceM: number
  dplusM: number
  publishedAt: string | null
  needsPublish: boolean
}

/** Résultat de la publication du GPX alternatif. */
export interface AlternativeWriteResult {
  publishedAt: string
  distanceM: number
  dplusM: number | null
  needsPublish: boolean
}

/**
 * Instantané de l'état principal, mis de côté le temps du mode alternative.
 * Les tableaux sont conservés par référence : les commandes d'édition les
 * remplacent, elles ne les mutent pas en place.
 */
interface MainAuditSnapshot {
  working: AuditPoint[]
  findings: Finding[]
  edits: TraceEdit[]
  selectedEditSegment: SelectedEditSegment | null
  editorMode: EditorMode | null
  editorNodes: EditNode[]
  editorProfiles: EditProfile[]
  editorCoords: LatLon[][]
  editorStatus: EditSegmentStatus[]
  editorErrors: (string | null)[]
  editorNextProfile: EditProfile
  editorMessage: string | null
  params: AuditParams | null
  selectedFindingId: string | null
  nextPointId: number
  analysisDurationMs: number
  totalDistanceM: number
  overlays: MapOverlay[]
  deletePreview: DeletePreview | null
  routePreview: RoutePreview | null
  routeRange: [number, number] | null
  deleteRange: [number, number] | null
  isConsultation: boolean
  dirty: boolean
  archivedAt: string | null
  sessionHadArchive: boolean
  startedValidated: boolean
  archivePersisted: boolean
  gpWritten: boolean
  baselineSignature: string | null
  alertOpen: boolean
  alertTitle: string
  alertMessage: string
}

export const useAuditStore = defineStore('audit', () => {
  // ─── State ─────────────────────────────────────────────────────
  const currentTraceId = ref<string | null>(null)
  const working = ref<AuditPoint[]>([])
  const findings = ref<Finding[]>([])
  /** Éditions manuelles appliquées à la trace de travail, dans l'ordre. */
  const edits = ref<TraceEdit[]>([])
  /** Segment édité sélectionné sur la carte (menu de ré-routage), ou `null`. */
  const selectedEditSegment = ref<SelectedEditSegment | null>(null)

  // ─── Éditeur de trace (session en cours) ────────────────────────
  /** Mode actif de l'éditeur, ou `null` hors édition. */
  const editorMode = ref<EditorMode | null>(null)
  /**
   * Nœuds du chemin, dans l'ordre **de la trace** (ou, en mode départ, du
   * dehors vers le point de reprise). Le premier nœud est toujours l'ancre.
   */
  const editorNodes = ref<EditNode[]>([])
  /** Profil du segment entre `nodes[i]` et `nodes[i+1]` (longueur = nœuds − 1). */
  const editorProfiles = ref<EditProfile[]>([])
  /** Points internes calculés par ORS, par segment (vide en manuel). */
  const editorCoords = ref<LatLon[][]>([])
  const editorStatus = ref<EditSegmentStatus[]>([])
  const editorErrors = ref<(string | null)[]>([])
  /** Profil appliqué au segment créé par le prochain clic. */
  const editorNextProfile = ref<EditProfile>('car')
  /** Message d'aide ou d'erreur de l'éditeur (affiché dans son panneau). */
  const editorMessage = ref<string | null>(null)
  /** Fenêtre modale d'alerte de la vue Audit (refus bloquants). */
  const alertOpen = ref(false)
  /** Titre de l'alerte — contexte de l'action refusée. */
  const alertTitle = ref('')
  /** Message détaillé du refus. */
  const alertMessage = ref('')
  const params = ref<AuditParams | null>(null)
  const selectedFindingId = ref<string | null>(null)
  const nextPointId = ref<number>(0)
  const analysisDurationMs = ref<number>(0)
  const totalDistanceM = ref<number>(0)
  /** Éléments de rendu des anomalies (ancres RP + étiquettes), par identifiant. */
  const overlays = ref<MapOverlay[]>([])
  /**
   * Aperçu de la correction de suppression en cours de réglage, ou `null`.
   * État UI éphémère : la trace de travail n'est jamais modifiée.
   */
  const deletePreview = ref<DeletePreview | null>(null)
  /**
   * Aperçu de routage en attente de choix, ou `null` (IHM §7.5).
   * Éphémère : la trace n'est modifiée qu'à l'application.
   */
  const routePreview = ref<RoutePreview | null>(null)
  /**
   * Bornes des curseurs de la vue de routage, ou `null` hors de cette vue.
   * La carte y pose ses marqueurs jaune/orange (IHM §6).
   */
  const routeRange = ref<[number, number] | null>(null)
  /**
   * Bornes de la plage de suppression, ou `null` hors de cette vue.
   *
   * Partagée par le panneau (curseurs) et la carte (poignées) : c'est la seule
   * source, comme `routeRange`. La plage peut dépasser l'emprise de l'anomalie ;
   * son domaine est calculé par `utils/auditRanges`.
   */
  const deleteRange = ref<[number, number] | null>(null)
  /**
   * `true` quand la vue affiche un audit **validé** (trace `clean`) : les
   * anomalies et leurs traitements sont visibles, mais plus modifiables.
   */
  const isConsultation = ref(false)
  /**
   * `true` tant que des modifications ne sont pas réappliquées.
   *
   * Faux à l'ouverture d'un audit **validé** restitué tel quel ; vrai après
   * toute mutation, et vrai d'emblée pour une session `needs_review` (le GPX
   * n'a jamais été créé). Il conditionne « Appliquer » et la confirmation de
   * sortie : un audit déverrouillé mais intact n'a rien à réécrire.
   */
  const dirty = ref(false)
  /** Horodatage ISO de la dernière écriture de l'archive, ou `null`. */
  const archivedAt = ref<string | null>(null)

  // ─── Suivi de session pour la sortie cohérente ─────────────────
  /** La session a démarré sur une archive existante (reprise ou consultation). */
  const sessionHadArchive = ref(false)
  /** L'archive de départ était validée : le GPX reflète son état. */
  const startedValidated = ref(false)
  /** L'archive a été écrite au moins une fois dans cette session. */
  const archivePersisted = ref(false)
  /** Le GPX a été réécrit au moins une fois dans cette session. */
  const gpWritten = ref(false)
  /**
   * Empreinte de l'état que le GPX sur disque reflète, ou `null` quand il ne
   * correspond pas à la trace de travail (détection, archive de reprise).
   */
  const baselineSignature = ref<string | null>(null)

  // ─── Mode trace alternative ────────────────────────────────────
  /** `true` quand la vue édite l'alternative au lieu de la source principale. */
  const alternativeMode = ref(false)
  /** Distance de la trace de travail alternative (m), mise à jour à chaque geste. */
  const alternativeDistanceM = ref(0)
  /** D+ brut estimé de la trace de travail alternative (m). */
  const alternativeDplusM = ref(0)
  /** Date de publication du GPX alternatif, `null` tant qu'il n'est pas publié. */
  const alternativePublishedAt = ref<string | null>(null)
  /** `true` quand l'état diffère du GPX alternatif publié. */
  const alternativeNeedsPublish = ref(false)
  /** Une publication est en cours : édition et second clic sont bloqués. */
  const alternativeBusy = ref(false)
  /** État principal mis de côté à l'entrée du mode alternative. */
  const mainSnapshot = shallowRef<MainAuditSnapshot | null>(null)

  // ─── Getters ───────────────────────────────────────────────────
  /**
   * Trace de travail **principale** mise de côté pendant l'édition de
   * l'alternative, pour l'afficher en fond sur la carte (la trace alternative
   * ne dessine que ses modifications).
   */
  const mainWorking = computed(() => mainSnapshot.value?.working ?? [])
  const pendingCount = computed(
    () => findings.value.filter((f) => f.status === 'pending').length,
  )
  const correctedCount = computed(
    () => findings.value.filter((f) => f.status === 'corrected').length,
  )
  const fpCount = computed(
    () => findings.value.filter((f) => f.status === 'fp').length,
  )
  const allProcessed = computed(() => pendingCount.value === 0)
  const hasWorkInProgress = computed(() =>
    findings.value.some((f) => f.status !== 'pending'),
  )
  const selectedFinding = computed(
    () => findings.value.find((f) => f.id === selectedFindingId.value) ?? null,
  )
  /**
   * `true` quand l'audit courant peut être appliqué (écriture du GPX) : au moins
   * un traitement effectué, plus aucune anomalie à traiter, **session
   * modifiable** et modifications en attente — un audit consulté ne se
   * réapplique pas, et un audit déverrouillé mais intact n'a rien à écrire.
   */
  const canApply = computed(
    () =>
      !alternativeMode.value &&
      !isConsultation.value &&
      dirty.value &&
      allProcessed.value &&
      // Une édition manuelle est un travail à écrire : elle ouvre « Appliquer »
      // même quand aucune anomalie n'a été traitée.
      (hasWorkInProgress.value || edits.value.length > 0),
  )
  /**
   * `true` quand le travail courant n'a pas encore été écrit dans le GPX :
   * condition de la confirmation de sortie. Un audit consulté ou déverrouillé
   * sans modification s'en va sans message.
   */
  const hasUnappliedWork = computed(
    () =>
      !alternativeMode.value &&
      dirty.value &&
      (pendingCount.value > 0 ||
        hasWorkInProgress.value ||
        edits.value.length > 0),
  )
  const totalFindings = computed(() => findings.value.length)
  /** `true` quand au moins une édition manuelle est appliquée. */
  const hasEdits = computed(() => edits.value.length > 0)
  /** Éléments de rendu de l'anomalie sélectionnée, ou `null`. */
  const selectedOverlay = computed(
    () => overlays.value.find((o) => o.id === selectedFindingId.value) ?? null,
  )
  /** Éléments de rendu d'une anomalie donnée (`null` si non calculés). */
  function overlayOf(findingId: string): MapOverlay | null {
    return overlays.value.find((o) => o.id === findingId) ?? null
  }

  // ─── Actions ───────────────────────────────────────────────────

  /**
   * Refuse toute modification d'un audit **consulté**.
   *
   * En consultation (trace déjà `clean`), on visualise les anomalies et les
   * corrections apportées : ni traitement, ni annulation, ni nouvelle
   * validation. Défense en profondeur — l'interface masque déjà ces actions.
   */
  function assertEditable(): void {
    if (alternativeMode.value) {
      if (alternativeBusy.value) {
        throw new Error(
          "Publication de la trace alternative en cours : attendez la fin.",
        )
      }
      return
    }
    if (isConsultation.value) {
      throw new Error(
        "Audit verrouillé : utilisez « Déverrouiller » pour le modifier.",
      )
    }
  }

  /** Refuse les actions sur les anomalies en mode trace alternative. */
  function assertFindingsAvailable(): void {
    if (alternativeMode.value) {
      throw new Error(
        "Les anomalies de la source ne sont pas disponibles en mode trace alternative.",
      )
    }
  }

  // ─── Mode trace alternative : instantané et persistance ─────────

  /** Capture l'état principal avant de basculer sur l'alternative. */
  function snapshotMainState(): MainAuditSnapshot {
    return {
      working: working.value,
      findings: findings.value,
      edits: edits.value,
      selectedEditSegment: selectedEditSegment.value,
      editorMode: editorMode.value,
      editorNodes: editorNodes.value,
      editorProfiles: editorProfiles.value,
      editorCoords: editorCoords.value,
      editorStatus: editorStatus.value,
      editorErrors: editorErrors.value,
      editorNextProfile: editorNextProfile.value,
      editorMessage: editorMessage.value,
      params: params.value,
      selectedFindingId: selectedFindingId.value,
      nextPointId: nextPointId.value,
      analysisDurationMs: analysisDurationMs.value,
      totalDistanceM: totalDistanceM.value,
      overlays: overlays.value,
      deletePreview: deletePreview.value,
      routePreview: routePreview.value,
      routeRange: routeRange.value,
      deleteRange: deleteRange.value,
      isConsultation: isConsultation.value,
      dirty: dirty.value,
      archivedAt: archivedAt.value,
      sessionHadArchive: sessionHadArchive.value,
      startedValidated: startedValidated.value,
      archivePersisted: archivePersisted.value,
      gpWritten: gpWritten.value,
      baselineSignature: baselineSignature.value,
      alertOpen: alertOpen.value,
      alertTitle: alertTitle.value,
      alertMessage: alertMessage.value,
    }
  }

  /** Restaure l'état principal mis de côté à l'entrée du mode alternative. */
  function restoreMainSnapshot(): void {
    const snapshot = mainSnapshot.value
    if (!snapshot) return
    working.value = snapshot.working
    findings.value = snapshot.findings
    edits.value = snapshot.edits
    selectedEditSegment.value = snapshot.selectedEditSegment
    editorMode.value = snapshot.editorMode
    editorNodes.value = snapshot.editorNodes
    editorProfiles.value = snapshot.editorProfiles
    editorCoords.value = snapshot.editorCoords
    editorStatus.value = snapshot.editorStatus
    editorErrors.value = snapshot.editorErrors
    editorNextProfile.value = snapshot.editorNextProfile
    editorMessage.value = snapshot.editorMessage
    params.value = snapshot.params
    selectedFindingId.value = snapshot.selectedFindingId
    nextPointId.value = snapshot.nextPointId
    analysisDurationMs.value = snapshot.analysisDurationMs
    totalDistanceM.value = snapshot.totalDistanceM
    overlays.value = snapshot.overlays
    deletePreview.value = snapshot.deletePreview
    routePreview.value = snapshot.routePreview
    routeRange.value = snapshot.routeRange
    deleteRange.value = snapshot.deleteRange
    isConsultation.value = snapshot.isConsultation
    dirty.value = snapshot.dirty
    archivedAt.value = snapshot.archivedAt
    sessionHadArchive.value = snapshot.sessionHadArchive
    startedValidated.value = snapshot.startedValidated
    archivePersisted.value = snapshot.archivePersisted
    gpWritten.value = snapshot.gpWritten
    baselineSignature.value = snapshot.baselineSignature
    alertOpen.value = snapshot.alertOpen
    alertTitle.value = snapshot.alertTitle
    alertMessage.value = snapshot.alertMessage
    mainSnapshot.value = null
  }

  /** Efface tout état de mode alternative, sans restaurer l'instantané. */
  function resetAlternativeState(): void {
    alternativeMode.value = false
    mainSnapshot.value = null
    alternativeDistanceM.value = 0
    alternativeDplusM.value = 0
    alternativePublishedAt.value = null
    alternativeNeedsPublish.value = false
    alternativeBusy.value = false
  }

  /** Publie la vue IPC de l'état alternatif dans les refs du store. */
  function applyAlternativeView(view: AlternativeStateView): void {
    working.value = view.points
    edits.value = view.edits
    alternativeDistanceM.value = view.distanceM
    alternativeDplusM.value = view.dplusM
    alternativePublishedAt.value = view.publishedAt
    alternativeNeedsPublish.value = view.needsPublish
    totalDistanceM.value = view.distanceM
    dirty.value = view.needsPublish
    nextPointId.value = 0
    syncNextPointId()
  }

  /**
   * Persiste l'état alternatif. Sans modification, rien n'est écrit (l'état
   * vide n'a pas de sens, et une alternative publiée sans modification est
   * gérée par le flux de suppression du front).
   */
  async function persistAlternative(): Promise<void> {
    if (!currentTraceId.value || edits.value.length === 0) return
    const view = await invoke<AlternativeStateView>('alternative_save_state', {
      traceId: currentTraceId.value,
      points: working.value,
      edits: edits.value,
    })
    applyAlternativeView(view)
  }

  /**
   * Lance la détection (AR + RP) sur la trace donnée.
   * Remplace intégralement l'état courant, puis **archive** le résultat.
   */
  async function runAudit(traceId: string, p: AuditParams): Promise<void> {
    resetAlternativeState()
    const result = await invoke<AuditDetectionResult>('audit_run_detection', {
      traceId,
      params: p,
    })
    currentTraceId.value = traceId
    working.value = result.points
    findings.value = result.findings
    // Détection neuve : aucune édition manuelle ne la précède.
    edits.value = []
    selectedEditSegment.value = null
    resetEditor()
    params.value = result.params
    analysisDurationMs.value = result.durationMs
    totalDistanceM.value = result.totalDistanceM
    selectedFindingId.value = null
    isConsultation.value = false
    dirty.value = true
    // Session de détection : le GPX sur disque est encore la trace d'origine,
    // il ne reflète pas la trace de travail consolidée.
    sessionHadArchive.value = false
    startedValidated.value = false
    archivePersisted.value = false
    gpWritten.value = false
    baselineSignature.value = null
    // nextPointId initialisé au max + 1 pour les futures insertions.
    nextPointId.value =
      working.value.length > 0
        ? Math.max(...working.value.map((pt) => pt.id)) + 1
        : 0
    await loadMapOverlays()
    await persistOrWarn()
  }

  /**
   * Supprime une plage de points et met à jour le finding associé.
   * Rust valide la garde d'imbrication et la longueur restante.
   */
  async function applyDelete(
    findingId: string,
    ds: number,
    de: number,
  ): Promise<void> {
    assertEditable()
    assertFindingsAvailable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditState>('audit_apply_delete', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      findingId,
      ds,
      de,
      nextPointId: nextPointId.value,
    })
    working.value = state.points
    findings.value = state.findings
    dirty.value = true
    deletePreview.value = null
    pruneEdits()
    syncNextPointId()
    await loadMapOverlays()
    await persistOrWarn()
  }

  /**
   * Insère un tracé ORS et met à jour le finding associé.
   * `coords` contient le tracé complet renvoyé par ORS (les ancres sont
   * exclues côté Rust pour éviter les doublons).
   */
  async function applyRoute(
    findingId: string,
    start: number,
    end: number,
    coords: LatLon[],
    profile: 'driving-car' | 'cycling-road',
  ): Promise<void> {
    assertEditable()
    assertFindingsAvailable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditState>('audit_apply_route', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      findingId,
      start,
      end,
      coords,
      profile,
      nextPointId: nextPointId.value,
    })
    working.value = state.points
    findings.value = state.findings
    dirty.value = true
    pruneEdits()
    syncNextPointId()
    await loadMapOverlays()
    await persistOrWarn()
  }

  /** Marque un finding comme faux positif (trace inchangée). */
  async function markFp(findingId: string): Promise<void> {
    assertEditable()
    assertFindingsAvailable()
    findings.value = await invoke<Finding[]>('audit_mark_fp', {
      findings: findings.value,
      findingId,
    })
    dirty.value = true
    await loadMapOverlays()
    await persistOrWarn()
  }

  /** Retire le marqueur faux positif (retour à `pending`). */
  async function unmarkFp(findingId: string): Promise<void> {
    assertEditable()
    assertFindingsAvailable()
    findings.value = await invoke<Finding[]>('audit_unmark_fp', {
      findings: findings.value,
      findingId,
    })
    dirty.value = true
    await loadMapOverlays()
    await persistOrWarn()
  }

  /**
   * Annule la correction d'un finding (undo par instantané).
   * Rust refuse si la zone a été réutilisée par une correction ultérieure ou si
   * les ancres ont disparu.
   */
  async function undoCorrection(findingId: string): Promise<void> {
    assertEditable()
    assertFindingsAvailable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditState>('audit_undo_correction', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      findingId,
    })
    working.value = state.points
    findings.value = state.findings
    dirty.value = true
    syncNextPointId()
    await loadMapOverlays()
    await persistOrWarn()
  }

  /**
   * Calcule l'aperçu d'une suppression entre les deux curseurs `[start..=end]`.
   *
   * Les curseurs **restent** dans la trace : la plage supprimée est l'intérieur,
   * `[start+1 .. end−1]`. Sans effet sur la trace de travail : l'aperçu ne fait
   * que **montrer** ce que la validation produira. Recalculé à chaque mouvement
   * de curseur, à l'image de `delUpdate` / `rpDelUpdate` du HTML de référence.
   */
  async function previewDelete(start: number, end: number): Promise<void> {
    const finding = selectedFinding.value
    if (!finding || working.value.length === 0) {
      deletePreview.value = null
      return
    }
    deletePreview.value = await invoke<DeletePreview>('audit_delete_preview', {
      points: working.value,
      finding,
      start,
      end,
      closeM: params.value?.closeM ?? 15,
    })
  }

  /** Abandonne l'aperçu en cours (sortie de la vue de suppression). */
  function clearDeletePreview(): void {
    deletePreview.value = null
  }

  /** Mémorise l'aperçu de routage à afficher (IHM §7.5). */
  function setRoutePreview(preview: RoutePreview | null): void {
    routePreview.value = preview
  }

  /** Abandonne l'aperçu de routage (annulation, changement de vue). */
  function clearRoutePreview(): void {
    routePreview.value = null
  }

  /** Position des curseurs de la vue de routage sur la carte. */
  function setRouteRange(range: [number, number] | null): void {
    routeRange.value = range
  }

  /** Position des bornes de la plage de suppression (panneau et carte). */
  function setDeleteRange(range: [number, number] | null): void {
    deleteRange.value = range
  }

  // ─── Éditions manuelles de la trace (mini éditeur) ──────────────

  /**
   * Élague les segments d'édition dont les points ont disparu (correction
   * d'anomalie ou autre édition). L'édition et son instantané d'annulation
   * restent : seule la ré-édition du segment disparaît, la géométrie étant
   * déjà intégrée à la trace.
   */
  function pruneEdits(): void {
    if (edits.value.length === 0) return
    const ids = new Set(working.value.map((point) => point.id))
    let changed = false
    const next = edits.value.map((edit) => {
      const segments = edit.segments.filter(
        (segment) =>
          ids.has(segment.startId) &&
          ids.has(segment.endId) &&
          segment.pointIds.every((id) => ids.has(id)),
      )
      if (segments.length === edit.segments.length) return edit
      changed = true
      return { ...edit, segments }
    })
    edits.value = next
    // Les index des segments peuvent avoir glissé : la sélection est abandonnée.
    if (changed) selectedEditSegment.value = null
  }

  /**
   * Publie l'état d'une commande d'édition : trace, findings réalignés et
   * registre des modifications. L'archive est réécrite comme après toute
   * mutation de la trace de travail.
   */
  async function adoptEditState(
    state: AuditEditState,
    keepSelection = false,
  ): Promise<void> {
    working.value = state.points
    findings.value = state.findings
    edits.value = state.edits
    dirty.value = true
    if (!keepSelection) selectedEditSegment.value = null
    pruneEdits()
    syncNextPointId()
    if (alternativeMode.value) {
      overlays.value = []
    } else {
      await loadMapOverlays()
    }
    await persistOrWarn()
  }

  /**
   * Applique une édition de trace (déport du départ/arrivée ou portion) :
   * les points sont remplacés immédiatement, les segments sont enregistrés.
   */
  async function applyEdit(payload: ApplyEditPayload): Promise<void> {
    assertEditable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditEditState>('audit_apply_edit', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      edits: edits.value,
      payload,
    })
    await adoptEditState(state)
  }

  /**
   * Ré-routage d'un segment d'édition : voiture/vélo relancent le calcul sur
   * le segment, manuel le remplace par une ligne droite.
   */
  async function rerouteSegment(
    editId: string,
    segmentIndex: number,
    profile: EditProfile,
    coords: LatLon[],
  ): Promise<void> {
    assertEditable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditEditState>('audit_reroute_segment', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      edits: edits.value,
      editId,
      segmentIndex,
      profile,
      coords,
    })
    // La sélection survit au ré-routage : on continue d'éditer le même segment.
    await adoptEditState(state, true)
  }

  /**
   * Supprime une édition appliquée, même si elle n'est pas la dernière :
   * la trace est restaurée autour de ses ancres conservées.
   */
  async function removeEdit(editId: string): Promise<void> {
    assertEditable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditEditState>('audit_remove_edit', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      edits: edits.value,
      editId,
    })
    await adoptEditState(state)
  }

  /** Annule la dernière édition de trace (LIFO). */
  async function undoEdit(): Promise<void> {
    assertEditable()
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const state = await invoke<AuditEditState>('audit_undo_edit', {
      traceId: currentTraceId.value,
      points: working.value,
      findings: findings.value,
      edits: edits.value,
    })
    await adoptEditState(state)
  }

  /** Sélectionne (ou désélectionne) un segment édité pour la carte. */
  function selectEditSegment(selection: SelectedEditSegment | null): void {
    selectedEditSegment.value = selection
  }

  /**
   * Lève le verrou de consultation pour la session : l'audit redevient
   * entièrement modifiable (corrections, éditeur de trace, réapplication).
   *
   * Aucune donnée n'est supprimée ici — les keyframes ne le seront qu'à la
   * réécriture du GPX. `dirty` conserve son état : un audit intact reste sans
   * modification en attente, donc sans « Appliquer » actif.
   */
  function unlockEdition(): void {
    isConsultation.value = false
  }

  // ─── Éditeur de trace (session en cours) ────────────────────────

  /** Remise à zéro complète de l'éditeur. */
  function resetEditor(): void {
    editorMode.value = null
    editorNodes.value = []
    editorProfiles.value = []
    editorCoords.value = []
    editorStatus.value = []
    editorErrors.value = []
    editorNextProfile.value = 'car'
    editorMessage.value = null
  }

  /** Ouvre l'éditeur dans le mode demandé et affiche la première consigne. */
  function beginEdit(mode: EditorMode): void {
    assertEditable()
    resetEditor()
    editorMode.value = mode
    editorMessage.value =
      mode === 'start'
        ? 'Cliquez près de la trace pour poser le point de reprise.'
        : mode === 'end'
          ? 'Cliquez près de la trace pour poser le point de sortie.'
          : 'Cliquez près de la trace pour poser le début de la portion.'
  }

  /** Ferme l'éditeur sans rien appliquer. */
  function cancelEdit(): void {
    resetEditor()
  }

  /** Profil du prochain segment (voiture, vélo ou manuel). */
  function setEditorProfile(profile: EditProfile): void {
    editorNextProfile.value = profile
  }

  /** Message libre de l'éditeur (erreur de clic, consigne). */
  function setEditorMessage(message: string | null): void {
    editorMessage.value = message
  }

  /** Ouvre la fenêtre modale d'alerte (refus bloquant de la vue Audit). */
  function showAlert(title: string, message: string): void {
    alertTitle.value = title
    alertMessage.value = message
    alertOpen.value = true
  }

  /** Titre de l'éditeur, repris en en-tête de ses alertes. */
  function editorTitle(mode: EditorMode): string {
    if (mode === 'start') return 'Déporter le Départ'
    if (mode === 'end') return "Déporter l'Arrivée"
    return 'Modifier la portion'
  }

  /** Consigne affichée une fois l'ancre posée. */
  function anchorHint(mode: EditorMode): string {
    if (mode === 'start') {
      return 'Cliquez les points de passage en vous éloignant : le dernier sera le nouveau départ.'
    }
    if (mode === 'end') {
      return 'Cliquez les points de passage en vous éloignant : le dernier sera la nouvelle arrivée.'
    }
    return 'Cliquez le point de fin de la portion sur la trace.'
  }

  /**
   * Pose une ancre de trace : point de reprise (départ), de sortie (arrivée)
   * ou borne de portion. Refuse une plage qui recouvrirait une anomalie encore
   * à traiter — même règle que le backend.
   */
  function editorAddAnchor(index: number): void {
    const mode = editorMode.value
    const point = working.value[index]
    if (!mode || !point) return

    /** Refuse la plage si une anomalie encore à traiter s'y trouve. */
    const refuseOnAnomaly = (span: [number, number]): boolean => {
      const blocked = findings.value.find((finding) => {
        if (finding.status !== 'pending') return false
        const part = finding.parts[0]
        return part !== undefined && part.e >= span[0] && part.s <= span[1]
      })
      if (!blocked) return false
      // L'identifiant et le libellé du finding ne sont pas parlants : l'alerte
      // situe l'anomalie par son kilomètre de début, celui des cartes de liste.
      const part = blocked.parts[0]
      const meters =
        part === undefined
          ? undefined
          : cumulativeDistances(working.value)[part.s]
      const message =
        meters === undefined
          ? "Traitez d'abord une anomalie encore à traiter."
          : `Traitez d'abord l'anomalie située au km ${(meters / 1000)
              .toFixed(2)
              .replace('.', ',')} (encore à traiter).`
      showAlert(editorTitle(mode), message)
      return true
    }

    if (mode === 'portion') {
      if (editorNodes.value.length === 0) {
        editorNodes.value = [
          {
            lat: point.lat,
            lon: point.lon,
            ele: point.ele ?? null,
            anchorId: point.id,
          },
        ]
        editorMessage.value =
          'Ajoutez des points intermédiaires, puis cliquez le point de fin sur la trace.'
        return
      }
      const nodes = editorNodes.value
      const last = nodes[nodes.length - 1]
      // Portion déjà refermée (dernier nœud = borne de fin).
      if (nodes.length > 1 && last?.anchorId !== null) return
      const first = nodes[0]
      if (first.anchorId === null) return
      const firstIndex = working.value.findIndex(
        (candidate) => candidate.id === first.anchorId,
      )
      if (firstIndex < 0) return
      if (index <= firstIndex) {
        showAlert(
          editorTitle(mode),
          'Le point de fin doit suivre le point de début sur la trace.',
        )
        return
      }
      if (index - firstIndex > 1) {
        if (refuseOnAnomaly([firstIndex + 1, index - 1])) return
      }
      const node: EditNode = {
        lat: point.lat,
        lon: point.lon,
        ele: point.ele ?? null,
        anchorId: point.id,
      }
      editorNodes.value = [...nodes, node]
      editorProfiles.value = [...editorProfiles.value, editorNextProfile.value]
      editorCoords.value = [...editorCoords.value, []]
      editorStatus.value = [...editorStatus.value, 'idle']
      editorErrors.value = [...editorErrors.value, null]
      editorMessage.value =
        'Portion refermée. Ajustez les points de passage ou Terminez.'
      return
    }

    // Déport d'une extrémité : une seule ancre.
    if (editorNodes.value.length >= 1) return
    const last = working.value.length - 1
    const span: [number, number] | null =
      mode === 'start'
        ? index > 0
          ? [0, index - 1]
          : null
        : index < last
          ? [index + 1, last]
          : null
    if (span && refuseOnAnomaly(span)) return

    editorNodes.value = [
      {
        lat: point.lat,
        lon: point.lon,
        ele: point.ele ?? null,
        anchorId: point.id,
      },
    ]
    editorProfiles.value = []
    editorCoords.value = []
    editorStatus.value = []
    editorErrors.value = []
    editorMessage.value = anchorHint(mode)
  }

  /**
   * Ajoute un point de passage libre. En mode départ, les clics s'éloignent de
   * la trace : le nouveau point devient la nouvelle extrémité du chemin.
   */
  function editorAddFree(lat: number, lon: number): void {
    const mode = editorMode.value
    if (!mode || editorNodes.value.length === 0) {
      // Le premier clic doit être une ancre sur la trace.
      return
    }
    const node: EditNode = { lat, lon, ele: null, anchorId: null }
    const profile = editorNextProfile.value

    if (mode === 'start') {
      editorNodes.value = [node, ...editorNodes.value]
      editorProfiles.value = [profile, ...editorProfiles.value]
      editorCoords.value = [[], ...editorCoords.value]
      editorStatus.value = ['idle', ...editorStatus.value]
      editorErrors.value = [null, ...editorErrors.value]
      editorMessage.value =
        'Le point le plus éloigné sera le nouveau départ. Ajoutez des points ou Terminez.'
      return
    }

    if (mode === 'end') {
      editorNodes.value = [...editorNodes.value, node]
      editorProfiles.value = [...editorProfiles.value, profile]
      editorCoords.value = [...editorCoords.value, []]
      editorStatus.value = [...editorStatus.value, 'idle']
      editorErrors.value = [...editorErrors.value, null]
      editorMessage.value =
        'Le point le plus éloigné sera la nouvelle arrivée. Ajoutez des points ou Terminez.'
      return
    }

    // Portion encore ouverte (seul le début est posé, ou le dernier nœud est
    // un point intermédiaire) : le nouveau point s'ajoute en fin de chemin.
    const nodes = editorNodes.value
    const last = nodes[nodes.length - 1]
    const closed = nodes.length > 1 && last?.anchorId !== null
    if (!closed) {
      editorNodes.value = [...nodes, node]
      editorProfiles.value = [...editorProfiles.value, profile]
      editorCoords.value = [...editorCoords.value, []]
      editorStatus.value = [...editorStatus.value, 'idle']
      editorErrors.value = [...editorErrors.value, null]
      editorMessage.value =
        'Ajoutez des points intermédiaires, puis cliquez le point de fin sur la trace.'
      return
    }

    // Portion refermée : insertion avant la borne de fin ; le segment coupé
    // repart en calcul, la moitié amont garde son profil, la nouvelle reçoit
    // le profil courant.
    const at = editorNodes.value.length - 1
    const closedNodes = [...editorNodes.value]
    closedNodes.splice(at, 0, node)
    editorNodes.value = closedNodes

    const profiles = [...editorProfiles.value]
    profiles.splice(at, 0, profile)
    editorProfiles.value = profiles

    const coords = [...editorCoords.value]
    coords.splice(at - 1, 1, [], [])
    editorCoords.value = coords

    const status = [...editorStatus.value]
    status.splice(at - 1, 1, 'idle', 'idle')
    editorStatus.value = status

    const errors = [...editorErrors.value]
    errors.splice(at - 1, 1, null, null)
    editorErrors.value = errors
    editorMessage.value =
      'Ajoutez des points de passage entre les bornes, puis Terminez.'
  }

  /** Retire le dernier point libre du chemin (l'ancre reste). */
  function editorRemoveLast(): void {
    const mode = editorMode.value
    if (!mode) return
    if (mode === 'start') {
      if (editorNodes.value.length <= 1) return
      editorNodes.value = editorNodes.value.slice(1)
      editorProfiles.value = editorProfiles.value.slice(1)
      editorCoords.value = editorCoords.value.slice(1)
      editorStatus.value = editorStatus.value.slice(1)
      editorErrors.value = editorErrors.value.slice(1)
      return
    }
    if (mode === 'portion') {
      const nodes = editorNodes.value
      const last = nodes[nodes.length - 1]
      const closed = nodes.length > 1 && last?.anchorId !== null
      if (!closed) {
        // Portion ouverte : on retire le dernier point intermédiaire.
        if (nodes.length <= 1) return
        editorNodes.value = nodes.slice(0, -1)
        editorProfiles.value = editorProfiles.value.slice(0, -1)
        editorCoords.value = editorCoords.value.slice(0, -1)
        editorStatus.value = editorStatus.value.slice(0, -1)
        editorErrors.value = editorErrors.value.slice(0, -1)
        return
      }
      // Les deux ancres restent : on retire le dernier point de passage et on
      // fusionne les deux segments qu'il séparait (le segment amont repart en
      // calcul jusqu'à la borne de fin).
      if (nodes.length <= 2) return
      const knot = nodes.length - 2
      const trimmed = [...editorNodes.value]
      trimmed.splice(knot, 1)
      editorNodes.value = trimmed
      const profiles = [...editorProfiles.value]
      profiles.splice(knot, 1)
      editorProfiles.value = profiles
      const coords = [...editorCoords.value]
      coords.splice(knot - 1, 2, [])
      editorCoords.value = coords
      const status = [...editorStatus.value]
      status.splice(knot - 1, 2, 'idle')
      editorStatus.value = status
      const errors = [...editorErrors.value]
      errors.splice(knot - 1, 2, null)
      editorErrors.value = errors
      return
    }
    if (editorNodes.value.length <= 1) return
    editorNodes.value = editorNodes.value.slice(0, -1)
    editorProfiles.value = editorProfiles.value.slice(0, -1)
    editorCoords.value = editorCoords.value.slice(0, -1)
    editorStatus.value = editorStatus.value.slice(0, -1)
    editorErrors.value = editorErrors.value.slice(0, -1)
  }

  /**
   * Aimante un point de passage libre sur la voirie : ORS renvoie les
   * coordonnées réellement accrochées au réseau, à la place du clic. Les
   * ancres de trace ne bougent jamais.
   */
  function snapEditorNode(index: number, coord: LatLon): void {
    const node = editorNodes.value[index]
    if (!node || node.anchorId !== null) return
    if (node.lat === coord.lat && node.lon === coord.lon) return
    const nodes = [...editorNodes.value]
    nodes[index] = {
      ...node,
      lat: coord.lat,
      lon: coord.lon,
      ele: coord.ele ?? node.ele ?? null,
    }
    editorNodes.value = nodes
  }

  /** Publie l'état d'un segment calculé (ou en échec). */
  function setEditorSegment(
    index: number,
    status: EditSegmentStatus,
    coords: LatLon[],
    error: string | null,
  ): void {
    if (index < 0) return
    const statuses = [...editorStatus.value]
    if (index < statuses.length) statuses[index] = status
    editorStatus.value = statuses
    const geometries = [...editorCoords.value]
    if (index < geometries.length) geometries[index] = coords
    editorCoords.value = geometries
    const errors = [...editorErrors.value]
    if (index < errors.length) errors[index] = error
    editorErrors.value = errors
  }

  /** Force un segment en tracé manuel (droit), par exemple après un échec ORS. */
  function editorForceManual(index: number): void {
    if (index < 0) return
    const profiles = [...editorProfiles.value]
    if (index < profiles.length) profiles[index] = 'manual'
    editorProfiles.value = profiles
    setEditorSegment(index, 'ready', [], null)
  }

  /**
   * Valide l'audit : réécrit le GPX, pose `audit_status = "clean"`.
   * Point de non-retour. La vue doit fermer après succès.
   *
   * L'archive est réécrite juste après, marquée `validated` : elle devient la
   * pièce de consultation (et non plus une session de travail). Le GPX réécrit
   * change la géométrie : les keyframes des deux ratios et les pauses caméra
   * sont supprimés, l'édition caméra est à refaire (perte annoncée par le
   * dialogue de déverrouillage).
   */
  async function validateAndRewrite(): Promise<unknown> {
    assertEditable()
    if (alternativeMode.value) {
      throw new Error(
        "La trace alternative n'a pas d'audit à appliquer : publiez ou modifiez son GPX.",
      )
    }
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    const traceId = currentTraceId.value
    const result = await invoke('audit_validate', {
      traceId,
      points: working.value,
      findings: findings.value,
    })
    // Invalidation de l'édition caméra. Best-effort : une suppression
    // impossible ne remet pas en cause l'audit déjà appliqué.
    const keyframesStore = useKeyframesStore()
    for (const aspect of EDITION_ASPECTS) {
      try {
        await keyframesStore.clearKeyframes(traceId, aspect)
      } catch (error) {
        console.warn(`[audit] Keyframes non supprimés (${aspect}) :`, error)
      }
    }
    // Les pauses caméra et les étiquettes sont indexées par distance : la
    // géométrie a changé, elles ne décrivent plus la trace. Même invalidation
    // que les keyframes.
    try {
      await usePausesStore().clearPauses(traceId)
    } catch (error) {
      console.warn('[audit] Pauses non supprimées :', error)
    }
    try {
      await useLabelsStore().clearLabels(traceId)
    } catch (error) {
      console.warn('[audit] Étiquettes non supprimées :', error)
    }
    await persistOrWarn(true)
    dirty.value = false
    // Le GPX reflète désormais l'état de travail : l'empreinte de référence est
    // celle qui vient d'être écrite, quelles que soient les mutations à venir.
    gpWritten.value = true
    baselineSignature.value = auditSignature(working.value, findings.value)
    // Le GPX vient d'être réécrit : sa géométrie a changé, la détection des
    // communes et des tunnels doit être rejouée sur la trace nettoyée. Les
    // traces passent en tête de file — une tâche de fond en cours termine son
    // analyse d'abord.
    useCommunesStore().request(traceId)
    useTunnelsStore().request(traceId)
    return result
  }

  /**
   * Charge l'état de travail depuis l'archive de la trace et **positionne le
   * mode** de la session.
   *
   * Le mode est posé même sans archive : une trace `clean` au-dessus du seuil
   * d'édition 3D reste verrouillée quel que soit l'état de son archive.
   *
   * @param mode `clean` pour un audit déjà appliqué, `locked` pour l'afficher
   * en consultation verrouillée (édition 3D au-dessus du seuil). Une trace
   * `needs_review` reste entièrement modifiable.
   * @returns `false` si aucune archive exploitable n'existe — l'appelant
   * décide alors de relancer la détection (ou de n'afficher que la trace).
   */
  async function restore(traceId: string, mode: AuditRestoreMode): Promise<boolean> {
    resetAlternativeState()
    isConsultation.value = mode.locked
    const archive = await invoke<AuditArchive | null>('audit_load_archive', {
      traceId,
    })
    if (!archive) {
      // Sans archive, une trace `clean` est intacte ; une session à reprendre
      // a du travail non appliqué par définition.
      sessionHadArchive.value = false
      startedValidated.value = false
      archivePersisted.value = false
      gpWritten.value = false
      baselineSignature.value = null
      dirty.value = !mode.clean
      return false
    }

    currentTraceId.value = traceId
    working.value = archive.points
    findings.value = archive.findings
    edits.value = archive.edits ?? []
    selectedEditSegment.value = null
    resetEditor()
    params.value = archive.params
    totalDistanceM.value = archive.totalDistanceM
    // La durée d'analyse n'est pas archivée : elle ne vaut que pour la
    // détection qui vient d'être jouée.
    analysisDurationMs.value = 0
    selectedFindingId.value = null
    deletePreview.value = null
    routePreview.value = null
    routeRange.value = null
    deleteRange.value = null
    archivedAt.value = archive.updatedAt
    // Suivi de session : une archive validée décrit le GPX appliqué, une archive
    // de reprise ne le décrit pas (le GPX est encore l'original).
    sessionHadArchive.value = true
    startedValidated.value = archive.validated
    archivePersisted.value = false
    gpWritten.value = false
    baselineSignature.value = archive.validated
      ? auditSignature(archive.points, archive.findings)
      : null
    // Une archive validée a été appliquée : rien à réécrire. Une archive de
    // reprise (ou déverrouillée puis modifiée) porte du travail en attente.
    dirty.value = !archive.validated
    syncNextPointId()
    await loadMapOverlays()
    return true
  }

  /**
   * Charge la **source** d'un circuit propre qui n'a pas d'archive d'audit : la
   * vue `/audit` sert alors à modifier la trace (déport des extrémités, portion
   * remplacée), sans anomalie à restituer.
   *
   * Les points sont ceux du GPX, tels que la commande `get_trace_points` les
   * renvoie (la détection, elle, consolide les doublons). Aucune écriture n'est
   * faite ici : la première édition posera l'archive via le mécanisme habituel.
   */
  async function loadTrace(
    traceId: string,
    p: AuditParams,
    locked: boolean,
  ): Promise<void> {
    resetAlternativeState()
    const tracePoints = await useTracesStore().getTracePoints(traceId)
    const points: AuditPoint[] = tracePoints.map((point, index) => ({
      id: index,
      lat: point.lat,
      lon: point.lon,
      ele: point.alt ?? null,
    }))
    currentTraceId.value = traceId
    working.value = points
    findings.value = []
    edits.value = []
    selectedEditSegment.value = null
    resetEditor()
    params.value = p
    totalDistanceM.value =
      tracePoints.length > 0
        ? tracePoints[tracePoints.length - 1].distance_m
        : 0
    analysisDurationMs.value = 0
    selectedFindingId.value = null
    isConsultation.value = locked
    dirty.value = false
    archivedAt.value = null
    // Les points viennent du GPX : l'état affiché est, par construction, celui
    // que le fichier contient.
    sessionHadArchive.value = false
    startedValidated.value = false
    archivePersisted.value = false
    gpWritten.value = false
    baselineSignature.value = auditSignature(points, [])
    nextPointId.value = points.length
    await loadMapOverlays()
  }

  // ─── Trace alternative ─────────────────────────────────────────

  /**
   * Entre dans le mode d'édition de la trace alternative.
   *
   * Refusé quand la principale n'est pas `clean`, ou quand la session
   * principale porte des modifications non appliquées : la base de
   * l'alternative est le GPX **sur disque**, pas une trace de travail non
   * écrite. L'état principal est mis de côté, puis restauré à la sortie.
   */
  async function openAlternative(): Promise<void> {
    if (alternativeMode.value) return
    const traceId = currentTraceId.value
    if (!traceId) throw new Error("Aucune trace en cours d'audit.")

    const trace = useTracesStore().traces.find((item) => item.id === traceId)
    if (!trace || trace.audit_status !== 'clean') {
      throw new Error(
        "La trace principale doit être auditée (clean) pour créer ou modifier une alternative.",
      )
    }
    if (dirty.value || hasUnappliedWork.value) {
      throw new Error(
        "Appliquez ou annulez les modifications de la source avant de créer l'alternative.",
      )
    }

    const view = await invoke<AlternativeStateView>('alternative_open', {
      traceId,
    })

    mainSnapshot.value = snapshotMainState()
    alternativeMode.value = true
    findings.value = []
    selectedFindingId.value = null
    selectedEditSegment.value = null
    resetEditor()
    deletePreview.value = null
    routePreview.value = null
    routeRange.value = null
    deleteRange.value = null
    overlays.value = []
    isConsultation.value = false
    archivedAt.value = null
    analysisDurationMs.value = 0
    applyAlternativeView(view)
  }

  /**
   * Quitte le mode alternative : persiste l'état s'il porte des modifications,
   * puis restaure l'état principal mis de côté.
   *
   * Une écriture impossible lève l'erreur sans restaurer l'état : le mode reste
   * ouvert pour ne pas perdre silencieusement les modifications.
   */
  async function closeAlternative(persistState = true): Promise<void> {
    if (!alternativeMode.value) return
    if (persistState && edits.value.length > 0) {
      await persistAlternative()
    }
    restoreMainSnapshot()
    alternativeMode.value = false
    alternativeDistanceM.value = 0
    alternativeDplusM.value = 0
    alternativePublishedAt.value = null
    alternativeNeedsPublish.value = false
    alternativeBusy.value = false
  }

  /**
   * Publie le GPX alternatif depuis l'état courant, puis recharge le registre.
   * L'altimétrie et le multiride alternatifs sont générés par le backend ;
   * les communes et tunnels sont demandés par la vue (files existantes).
   */
  async function createAlternativeGpx(): Promise<AlternativeWriteResult> {
    if (!alternativeMode.value) {
      throw new Error("Le mode trace alternative n'est pas actif.")
    }
    const traceId = currentTraceId.value
    if (!traceId) throw new Error("Aucune trace en cours d'audit.")
    if (edits.value.length === 0) {
      throw new Error("Aucune modification à publier.")
    }
    if (alternativeBusy.value) {
      throw new Error("Publication de la trace alternative déjà en cours.")
    }

    alternativeBusy.value = true
    try {
      await persistAlternative()
      const result = await invoke<AlternativeWriteResult>(
        'alternative_write_gpx',
        { traceId },
      )
      alternativePublishedAt.value = result.publishedAt
      alternativeDistanceM.value = result.distanceM
      alternativeDplusM.value = result.dplusM ?? 0
      alternativeNeedsPublish.value = result.needsPublish
      totalDistanceM.value = result.distanceM
      dirty.value = result.needsPublish
      useTracesStore().invalidateGeometry(traceId, 'alternative')
      await useTracesStore().loadTraces()
      return result
    } finally {
      alternativeBusy.value = false
    }
  }

  /**
   * Supprime l'alternative entière (état, GPX, analyses, keyframes). Si le mode
   * alternative est actif, l'état principal est restauré et le mode quitté.
   */
  async function deleteAlternative(): Promise<void> {
    const traceId = currentTraceId.value
    if (!traceId) throw new Error("Aucune trace en cours d'audit.")
    await invoke('alternative_delete', { traceId })

    if (alternativeMode.value) {
      restoreMainSnapshot()
      alternativeMode.value = false
    }
    alternativeDistanceM.value = 0
    alternativeDplusM.value = 0
    alternativePublishedAt.value = null
    alternativeNeedsPublish.value = false
    alternativeBusy.value = false
    useTracesStore().invalidateGeometry(traceId, 'alternative')
    await useTracesStore().loadTraces()
  }

  /**
   * Écrit l'archive de l'état de travail courant (trace, findings, traitements).
   *
   * Sans état courant (aucune trace, aucun paramètre), l'écriture est sans
   * objet : c'est un no-op silencieux.
   */
  async function persist(validated = false): Promise<void> {
    if (alternativeMode.value) {
      await persistAlternative()
      return
    }
    if (!currentTraceId.value || !params.value) return
    archivedAt.value = await invoke<string>('audit_save_state', {
      traceId: currentTraceId.value,
      params: params.value,
      totalDistanceM: totalDistanceM.value,
      points: working.value,
      findings: findings.value,
      edits: edits.value,
      validated,
    })
    archivePersisted.value = true
  }

  /**
   * Archive sans jamais faire échouer le traitement : l'état en mémoire reste la
   * référence, mais un échec d'écriture est **signalé** — sans archive, le
   * travail n'est pas restituable après la fermeture.
   */
  async function persistOrWarn(validated = false): Promise<void> {
    try {
      await persist(validated)
    } catch (error) {
      const msg = typeof error === 'string' ? error : 'écriture impossible'
      if (alternativeMode.value) {
        useUiStore().showWarning(
          `État de la trace alternative non écrit (${msg}) — les modifications ne seront pas restituées.`,
        )
      } else {
        useUiStore().showWarning(
          `Archive de l'audit non écrite (${msg}) — le travail ne sera pas restituable.`,
        )
      }
    }
  }

  // ─── Sortie cohérente de la vue ────────────────────────────────

  /**
   * Choisit l'action à mener à la sortie de la vue.
   *
   * L'empreinte courante est calculée une seule fois : elle compare les points
   * et les findings à l'état que le GPX reflète. Une modification ajoutée puis
   * supprimée ne déclenche donc pas de réécriture, tandis qu'une modification
   * appliquée puis retirée diffère de l'état écrit et la déclenche.
   *
   * @param traceIsClean statut courant du registre (`clean` = déjà validée)
   */
  function exitAction(traceIsClean: boolean): AuditExitAction {
    // En mode alternative, l'état est déjà persisté : la sortie de la vue
    // ferme d'abord ce mode, puis applique la logique principale.
    if (alternativeMode.value) return 'none'
    const current = auditSignature(working.value, findings.value)
    const gpNeedsRewrite =
      dirty.value &&
      (edits.value.length > 0 ||
        baselineSignature.value === null ||
        current !== baselineSignature.value)
    return planAuditExit({
      isConsultation: isConsultation.value,
      pendingCount: pendingCount.value,
      editsCount: edits.value.length,
      hasWorkInProgress: hasWorkInProgress.value,
      traceIsClean,
      gpNeedsRewrite,
      gpWritten: gpWritten.value,
      sessionHadArchive: sessionHadArchive.value,
      startedValidated: startedValidated.value,
      archivePersisted: archivePersisted.value,
    })
  }

  /**
   * Supprime l'archive de travail d'une session qui n'a rien laissé (une
   * modification ajoutée puis supprimée, par exemple). Le backend refuse de
   * toucher à l'archive d'un audit appliqué.
   */
  async function discardSessionArchive(): Promise<void> {
    if (!currentTraceId.value) return
    await invoke('audit_discard', { traceId: currentTraceId.value })
    archivePersisted.value = false
  }

  /**
   * Repasse la trace à auditer et invalide les analyses calculées sur le GPX de
   * l'audit appliqué (communes, altimétrie, tunnels). Les keyframes, l'archive
   * et les passages multiples sont conservés.
   */
  async function revertToReview(): Promise<TraceMetadata> {
    if (!currentTraceId.value) {
      throw new Error("Aucune trace en cours d'audit.")
    }
    return invoke<TraceMetadata>('audit_revert', {
      traceId: currentTraceId.value,
    })
  }

  /**
   * Réécrit l'archive comme pièce de consultation.
   *
   * Une mutation annulée sur un audit appliqué a reposé `validated = false` ;
   * l'état étant revenu à celui du départ, le drapeau doit l'être aussi.
   */
  async function markArchiveValidated(): Promise<void> {
    await persist(true)
  }

  /**
   * Réinitialise intégralement le store.
   * Appelé à la sortie de la vue /audit (décision C.2).
   */
  function reset(): void {
    currentTraceId.value = null
    working.value = []
    findings.value = []
    edits.value = []
    selectedEditSegment.value = null
    resetEditor()
    params.value = null
    selectedFindingId.value = null
    nextPointId.value = 0
    analysisDurationMs.value = 0
    totalDistanceM.value = 0
    overlays.value = []
    deletePreview.value = null
    routePreview.value = null
    routeRange.value = null
    deleteRange.value = null
    isConsultation.value = false
    dirty.value = false
    archivedAt.value = null
    alertOpen.value = false
    sessionHadArchive.value = false
    startedValidated.value = false
    archivePersisted.value = false
    gpWritten.value = false
    baselineSignature.value = null
    resetAlternativeState()
  }

  /** Sélectionne ou désélectionne un finding. */
  function selectFinding(findingId: string | null): void {
    selectedFindingId.value = findingId
  }

  /**
   * Recalcule les éléments de rendu carte de toutes les anomalies.
   *
   * Le calcul est **lazy** (refait après chaque mutation de la trace de travail
   * ou des statuts), comme `rpAnchors` dans le HTML de référence : les indices
   * portés par les findings sont alors toujours à jour.
   */
  async function loadMapOverlays(): Promise<void> {
    if (!currentTraceId.value || working.value.length === 0) {
      overlays.value = []
      return
    }
    overlays.value = await invoke<MapOverlay[]>('audit_map_overlay', {
      points: working.value,
      findings: findings.value,
      closeM: params.value?.closeM ?? 15,
    })
  }

  /**
   * Recalcule `nextPointId` d'après le max des identifiants de la trace de
   * travail : Rust ne renvoie pas le compteur, et les identifiants ne sont
   * jamais recyclés (invariant C5).
   */
  function syncNextPointId(): void {
    nextPointId.value =
      working.value.length > 0
        ? Math.max(...working.value.map((pt) => pt.id)) + 1
        : nextPointId.value
  }

  return {
    // State
    currentTraceId,
    working,
    findings,
    edits,
    selectedEditSegment,
    editorMode,
    editorNodes,
    editorProfiles,
    editorCoords,
    editorStatus,
    editorErrors,
    editorNextProfile,
    editorMessage,
    alertOpen,
    alertTitle,
    alertMessage,
    params,
    selectedFindingId,
    nextPointId,
    analysisDurationMs,
    totalDistanceM,
    overlays,
    deletePreview,
    routePreview,
    routeRange,
    deleteRange,
    isConsultation,
    dirty,
    archivedAt,
    sessionHadArchive,
    startedValidated,
    archivePersisted,
    gpWritten,
    baselineSignature,
    alternativeMode,
    alternativeDistanceM,
    alternativeDplusM,
    alternativePublishedAt,
    alternativeNeedsPublish,
    alternativeBusy,
    // Getters
    mainWorking,
    pendingCount,
    correctedCount,
    fpCount,
    allProcessed,
    hasWorkInProgress,
    selectedFinding,
    selectedOverlay,
    canApply,
    hasUnappliedWork,
    totalFindings,
    hasEdits,
    // Actions
    runAudit,
    restore,
    loadTrace,
    applyEdit,
    rerouteSegment,
    removeEdit,
    undoEdit,
    selectEditSegment,
    unlockEdition,
    beginEdit,
    cancelEdit,
    setEditorProfile,
    setEditorMessage,
    showAlert,
    editorAddAnchor,
    editorAddFree,
    editorRemoveLast,
    snapEditorNode,
    setEditorSegment,
    editorForceManual,
    applyDelete,
    applyRoute,
    markFp,
    unmarkFp,
    undoCorrection,
    validateAndRewrite,
    openAlternative,
    closeAlternative,
    createAlternativeGpx,
    deleteAlternative,
    exitAction,
    discardSessionArchive,
    revertToReview,
    markArchiveValidated,
    reset,
    selectFinding,
    overlayOf,
    loadMapOverlays,
    previewDelete,
    clearDeletePreview,
    setRoutePreview,
    clearRoutePreview,
    setRouteRange,
    setDeleteRange,
  }
})
