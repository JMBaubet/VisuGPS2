/**
 * Store Pinia du module Tunnels.
 *
 * Deux responsabilités, comme le store Communes :
 * 1. **état de vue** de l'onglet Tunnels (`file`, brouillon de bornes,
 *    sélection, sauvegarde, validation) ;
 * 2. **file d'attente globale** de détection via le **serveur hermes** : une
 *    trace à la fois, contrôle des artefacts (`ensureReady`), puis
 *    `tunnels_detect_hermes`.
 *
 * La file est déclenchée après un import propre, après une validation d'audit,
 * au lancement sur les traces déjà propres, au retour du service hermes et par
 * le bouton « Relancer » de l'onglet. Elle ne montre aucune confirmation : le
 * bilan est regroupé en une notification par catégorie (succès, hors couverture,
 * échecs) et l'état final vit dans le registre (`tunnels_status`).
 *
 * Le moteur local (PBF de la clé USB) reste exposé — `support`,
 * `requirements`, `progress`, `refreshSupport`, `refreshRequirements`,
 * `bindProgress` — mais n'est plus appelé par le flux nominal.
 */

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

import { parseHermesError } from '../utils/hermes'
import {
  applyTunnelBounds,
  constrainTunnelBound,
  groupTunnels,
  MIN_TUNNEL_LENGTH_KM,
  tunnelRangeOverlaps,
} from '../utils/altimetrieTunnels'
import { useAltimetrieStore } from './altimetrie'
import { useHermesStore } from './hermes'
import { useTracesStore } from './traces'
import type { TraceVariant } from './traces'
import { useUiStore } from './ui'

// ─── Types (miroir des structs Rust, camelCase) ───────────────────────

export interface TunnelParams {
  distanceToleranceM: number
  angleToleranceDeg: number
  bboxMarginM: number
  bearingWindowM: number
  minRunLength: number
  /** Longueur minimale d'un tunnel détecté (m). */
  minLengthM: number
}

export interface PbfFileRef {
  name: string
  modifiedAt?: string | null
}

export interface Tunnel {
  id: string
  wayId?: string | null
  /** Ways OSM couvertes par le tunnel logique (détection hermes). */
  wayIds?: string[] | null
  name?: string | null
  highway?: string | null
  tunnelType?: string | null
  startKm: number
  endKm: number
  lengthM: number
  detectionMethod: 'osm' | 'manual' | string
  maxDistanceM?: number | null
  maxAngleDiffDeg?: number | null
  groupId?: string | null
  /** L'élément a été examiné et accepté (marqueur d'avancement, et gel des bornes). */
  valide: boolean
  /** Clé d'origine : identifie le tunnel équivalent dans l'autre trace. */
  originKey?: string | null
}

export interface TunnelFile {
  version: number
  traceId: string
  detectedAt?: string | null
  updatedAt: string
  pbfFiles: PbfFileRef[]
  params: TunnelParams
  tunnels: Tunnel[]
  /** Altitudes d'origine des points lissés sous les tunnels validés. */
  elevationBackups?: TunnelElevationBackup[]
  /** Clés d'origine des tunnels supprimés (tombstones). */
  deletedOriginKeys?: string[]
}

/**
 * Relevé des altitudes d'origine d'un groupe lissé.
 *
 * Persisté à la racine de `tunnels.json` : il survit à la suppression du tunnel,
 * dont les altitudes restent à rétablir quand l'opérateur retire son marqueur.
 */
export interface TunnelElevationBackup {
  tunnelId: string
  firstIndex: number
  /** Altitudes d'origine ; `null` = point sans `<ele>`. */
  eles: (number | null)[]
  pointCount: number
  firstLat: number
  firstLon: number
  lastLat: number
  lastLon: number
}

export interface TunnelGroup {
  /** Identifiant de sélection : celui du premier tronçon. */
  id: string
  /** Groupe de fusion commun, ou `null` pour un tunnel isolé. */
  groupId: string | null
  tunnels: Tunnel[]
  startKm: number
  endKm: number
  /** Somme des longueurs des tronçons, jamais l'étendue avec l'écart. */
  lengthM: number
  merged: boolean
}

export interface TunnelBoundsDraft {
  tunnelId: string
  startKm: number
  endKm: number
}

export interface TunnelRequirementRegion {
  id: string
  name: string
  pbfFilename: string
  sizeMb?: number | null
  present: boolean
  /** PBF manquant au-dessus du plafond configuré. */
  tooLarge: boolean
}

export interface TunnelRequirements {
  readiness: string
  folder: string | null
  regions: TunnelRequirementRegion[]
  missingCount: number
  message?: string | null
}

export interface TunnelSupportStatus {
  active: boolean
  configured: boolean
  folder: string | null
  readable: boolean
  regionsPresent: boolean
  regionsVersion: string | null
  pbfCount: number
}

export interface TunnelProgress {
  traceId: string
  stage: 'regions' | 'pbf' | 'detect' | string
  region?: string | null
  filename?: string | null
  bytesDone: number
  bytesTotal: number
  percent: number
}

export interface TunnelPrepareResult {
  file: TunnelFile
  status: string
}

/**
 * Retour de `tunnels_detect_hermes` : le fichier écrit, le statut posé au
 * registre, le dataset servi et le verdict de couverture.
 */
export interface TunnelDetection {
  file: TunnelFile
  /** `waiting_validate`, `success` ou `outside_coverage`. */
  status: string
  datasetId: string
  outsideCoverage: boolean
}

/** Origine d'un lot : un clic parle, le rattrapage du lancement se tait. */
type RunReason = 'request' | 'catch-up'

/** Un élément de la file : une source de trace à détecter. */
interface QueueItem {
  traceId: string
  variant: TraceVariant
}

/** Clé d'une source dans les files et états de session. */
function jobKey(traceId: string, variant: TraceVariant): string {
  return variant === 'alternative' ? `${traceId}:alternative` : traceId
}

// ─── Constantes ───────────────────────────────────────────────────────

const DEFAULT_TUNNEL_PARAMS: TunnelParams = {
  distanceToleranceM: 20,
  angleToleranceDeg: 25,
  bboxMarginM: 500,
  bearingWindowM: 30,
  minRunLength: 2,
  minLengthM: 25,
}

const DEFAULT_SUPPORT: TunnelSupportStatus = {
  active: true,
  configured: false,
  folder: null,
  readable: false,
  regionsPresent: false,
  regionsVersion: null,
  pbfCount: 0,
}

let tunnelIdCounter = 0
let groupIdCounter = 0

function nextTunnelId(): string {
  tunnelIdCounter += 1
  return `m-${Date.now().toString(36)}-${tunnelIdCounter}`
}

function nextGroupId(): string {
  groupIdCounter += 1
  return `g-${Date.now().toString(36)}-${groupIdCounter}`
}

function round6(value: number): number {
  return Math.round(value * 1e6) / 1e6
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function emptyFile(traceId: string): TunnelFile {
  return {
    version: 1,
    traceId,
    detectedAt: null,
    updatedAt: '',
    pbfFiles: [],
    params: { ...DEFAULT_TUNNEL_PARAMS },
    tunnels: [],
  }
}

/** Statuts qui closent la détection automatique (relance manuelle sinon). */
function isTerminalStatus(status: string | null | undefined): boolean {
  return (
    status === 'waiting_validate' ||
    status === 'success' ||
    status === 'outside_coverage'
  )
}

export const useTunnelsStore = defineStore('tunnels', () => {
  const ui = useUiStore()
  const hermes = useHermesStore()

  // ─── État de vue ───────────────────────────────────────────────────
  const file = ref<TunnelFile | null>(null)
  const fileExists = ref(false)
  const loading = ref(false)
  const saving = ref(false)
  const validated = ref(false)
  const dirty = ref(false)
  const selectedTunnelId = ref<string | null>(null)
  const boundsDraft = ref<TunnelBoundsDraft | null>(null)
  const viewTraceId = ref<string | null>(null)
  /** Source de la vue : fichiers et GPX principaux ou alternatifs. */
  const viewVariant = ref<TraceVariant>('main')
  const requirements = ref<TunnelRequirements | null>(null)
  const loadError = ref<string | null>(null)

  // ─── File d'attente et support ─────────────────────────────────────
  const queue = ref<QueueItem[]>([])
  const currentTraceId = ref<string | null>(null)
  /** Source en cours de détection (principale ou alternative). */
  const currentVariant = ref<TraceVariant>('main')
  const isRunning = ref(false)
  const progress = ref<TunnelProgress | null>(null)
  const support = ref<TunnelSupportStatus>({ ...DEFAULT_SUPPORT })
  const supportLoaded = ref(false)
  const lastError = ref<string | null>(null)
  const lastErrorTraceId = ref<string | null>(null)
  /**
   * Traces dont la dernière détection est sortie de la couverture du dataset
   * servi, avec le dataset en question. État de **session** : le fichier ne
   * conserve que le statut `outside_coverage`, pas le nom du dataset.
   */
  const outsideCoverage = ref<Record<string, string>>({})

  /** Traces dont la détection a échoué dans cette session. */
  const failed = new Set<string>()
  /** Demandes explicites : elles ne sont pas écartées par l'état du registre. */
  const forced = new Set<string>()
  /** Chaîne des écritures : un commit part après le précédent. */
  let commitChain: Promise<unknown> = Promise.resolve()
  let progressBound = false

  // ─── Getters ───────────────────────────────────────────────────────

  const displayFile = computed<TunnelFile | null>(() => {
    const current = file.value
    const draft = boundsDraft.value
    if (!current || !draft) return current
    return {
      ...current,
      tunnels: current.tunnels.map(tunnel =>
        tunnel.id === draft.tunnelId
          ? applyTunnelBounds(tunnel, draft.startKm, draft.endKm)
          : tunnel,
      ),
    }
  })

  const tunnels = computed<Tunnel[]>(() =>
    [...(displayFile.value?.tunnels ?? [])].sort((a, b) => a.startKm - b.startKm),
  )

  const groups = computed<TunnelGroup[]>(() => groupTunnels(tunnels.value))

  const tunnelCount = computed(() => groups.value.length)

  const selectedGroup = computed<TunnelGroup | null>(
    () =>
      groups.value.find(group =>
        group.tunnels.some(tunnel => tunnel.id === selectedTunnelId.value),
      ) ?? null,
  )

  const selectedTunnelIds = computed<string[]>(
    () => selectedGroup.value?.tunnels.map(tunnel => tunnel.id) ?? [],
  )

  /** Groupes examinés — tous leurs tronçons validés, pour le compteur de la barre. */
  const validatedGroupCount = computed(
    () =>
      groups.value.filter(group =>
        group.tunnels.every(tunnel => tunnel.valide),
      ).length,
  )

  /**
   * Le tunnel — ou son groupe — est validé : ses bornes sont **gelées** jusqu'à
   * invalidation. Un groupe l'est quand **tous** ses tronçons le sont, état que
   * la bascule écrit d'un seul geste.
   */
  function isBoundLocked(tunnel: Tunnel): boolean {
    const current = file.value
    if (!tunnel.groupId) return tunnel.valide
    return (
      current?.tunnels
        .filter(entry => entry.groupId === tunnel.groupId)
        .every(entry => entry.valide) ?? false
    )
  }

  function isPending(traceId: string, variant: TraceVariant = 'main'): boolean {
    const key = jobKey(traceId, variant)
    return (
      (currentTraceId.value === traceId && currentVariant.value === variant) ||
      queue.value.some(item => jobKey(item.traceId, item.variant) === key)
    )
  }

  function isPreparing(traceId: string, variant: TraceVariant = 'main'): boolean {
    return (
      currentTraceId.value === traceId && currentVariant.value === variant
    )
  }

  function progressFor(traceId: string): TunnelProgress | null {
    return progress.value?.traceId === traceId ? progress.value : null
  }

  /** Dataset dont la source est sortie à la dernière détection, ou `null`. */
  function outsideCoverageDataset(
    traceId: string,
    variant: TraceVariant = 'main',
  ): string | null {
    return outsideCoverage.value[jobKey(traceId, variant)] ?? null
  }

  // ─── Chargement et support ─────────────────────────────────────────

  async function loadOrCreate(
    traceId: string,
    persistedValidated = false,
    outsideCoverageFile = false,
    source: TraceVariant = 'main',
  ): Promise<void> {
    viewTraceId.value = traceId
    viewVariant.value = source
    loading.value = true
    loadError.value = null
    try {
      const loaded = await invoke<TunnelFile | null>('tunnels_load', {
        traceId,
        ...(source === 'alternative' ? { variant: 'alternative' } : {}),
      })
      if (viewTraceId.value !== traceId) return
      if (loaded) {
        file.value = loaded
        fileExists.value = true
        // Un fichier vide hors couverture n'est pas une analyse validée : le
        // statut du registre porte l'information, la vue ne doit pas afficher
        // « validé ».
        validated.value =
          persistedValidated ||
          (!outsideCoverageFile && loaded.tunnels.length === 0)
      } else {
        file.value = emptyFile(traceId)
        fileExists.value = false
        validated.value = false
      }
      dirty.value = false
      selectedTunnelId.value = null
      boundsDraft.value = null
    } catch (error) {
      if (viewTraceId.value !== traceId) return
      file.value = emptyFile(traceId)
      fileExists.value = false
      validated.value = false
      dirty.value = false
      selectedTunnelId.value = null
      boundsDraft.value = null
      loadError.value = errorMessage(error)
      console.error(`[tunnels] Chargement impossible pour ${traceId} :`, error)
    } finally {
      loading.value = false
    }
  }

  async function refreshSupport(): Promise<void> {
    try {
      support.value = await invoke<TunnelSupportStatus>('tunnels_support_status')
    } catch (error) {
      console.error('[tunnels] État du support OSM illisible :', error)
      support.value = { ...DEFAULT_SUPPORT }
    } finally {
      supportLoaded.value = true
    }
  }

  async function refreshRequirements(traceId: string): Promise<void> {
    try {
      const result = await invoke<TunnelRequirements>('tunnels_requirements', {
        traceId,
      })
      if (viewTraceId.value === traceId) requirements.value = result
    } catch (error) {
      console.error(`[tunnels] Ressources OSM illisibles pour ${traceId} :`, error)
      if (viewTraceId.value === traceId) requirements.value = null
    }
  }

  // ─── Édition locale ────────────────────────────────────────────────

  function selectTunnel(tunnelId: string | null): void {
    if (tunnelId === null) {
      selectedTunnelId.value = null
      return
    }
    const exists = file.value?.tunnels.some(tunnel => tunnel.id === tunnelId)
    selectedTunnelId.value = exists ? tunnelId : null
  }

  function createTunnel(startKm: number, endKm: number): Tunnel {
    if (!file.value) {
      throw new Error("Aucun fichier de tunnels n'est chargé.")
    }
    const start = round6(startKm)
    const end = round6(endKm)
    if (end - start < MIN_TUNNEL_LENGTH_KM) {
      throw new Error('Le tunnel doit mesurer au moins 10 m.')
    }
    if (tunnelRangeOverlaps(file.value.tunnels, start, end)) {
      throw new Error('Le tunnel chevauche un tunnel existant.')
    }

    const tunnel: Tunnel = {
      id: nextTunnelId(),
      startKm: start,
      endKm: end,
      lengthM: Math.round((end - start) * 1000 * 10) / 10,
      detectionMethod: 'manual',
      groupId: null,
      valide: false,
      originKey: null,
    }
    file.value = {
      ...file.value,
      tunnels: [...file.value.tunnels, tunnel],
    }
    dirty.value = true
    selectedTunnelId.value = tunnel.id
    return tunnel
  }

  function draftTunnelBound(
    tunnelId: string,
    handle: 'entrance' | 'exit',
    km: number,
    totalKm: number,
  ): void {
    const current = file.value
    if (!current) return
    const tunnel = current.tunnels.find(candidate => candidate.id === tunnelId)
    if (!tunnel || isBoundLocked(tunnel)) return
    const bounds = constrainTunnelBound(
      tunnel,
      handle,
      km,
      current.tunnels,
      totalKm,
    )
    boundsDraft.value = { tunnelId, ...bounds }
  }

  function clearTunnelDraft(): void {
    boundsDraft.value = null
  }

  function updateTunnelBound(
    tunnelId: string,
    handle: 'entrance' | 'exit',
    km: number,
    totalKm: number,
  ): void {
    const current = file.value
    if (!current) return
    const tunnel = current.tunnels.find(candidate => candidate.id === tunnelId)
    if (!tunnel || isBoundLocked(tunnel)) return

    const bounds = constrainTunnelBound(
      tunnel,
      handle,
      km,
      current.tunnels,
      totalKm,
    )
    if (
      Math.abs(bounds.startKm - tunnel.startKm) < 1e-4 &&
      Math.abs(bounds.endKm - tunnel.endKm) < 1e-4
    ) {
      boundsDraft.value = null
      return
    }

    file.value = {
      ...current,
      tunnels: current.tunnels.map(candidate =>
        candidate.id === tunnelId
          ? applyTunnelBounds(candidate, bounds.startKm, bounds.endKm)
          : candidate,
      ),
    }
    boundsDraft.value = null
    dirty.value = true
  }

  function deleteGroup(groupId: string): Promise<void> {
    const current = file.value
    const group = groups.value.find(candidate => candidate.id === groupId)
    if (!current || !group) return Promise.resolve()
    const ids = new Set(group.tunnels.map(tunnel => tunnel.id))
    const snapshot = current
    file.value = {
      ...current,
      tunnels: current.tunnels.filter(tunnel => !ids.has(tunnel.id)),
    }
    if (selectedTunnelId.value && ids.has(selectedTunnelId.value)) {
      selectedTunnelId.value = null
    }
    dirty.value = true
    return persistOrRevert(snapshot)
  }

  async function mergeWithPrevious(groupId: string, maxGapM: number): Promise<boolean> {
    const current = file.value
    if (!current) return false
    const ordered = groups.value
    const index = ordered.findIndex(group => group.id === groupId)
    if (index <= 0) return false

    const target = ordered[index]
    const previous = ordered[index - 1]
    const gapM = (target.startKm - previous.endKm) * 1000
    if (gapM < -1e-6 || gapM > maxGapM) return false

    const targetGroupId = previous.groupId ?? nextGroupId()
    const ids = new Set(
      [...previous.tunnels, ...target.tunnels].map(tunnel => tunnel.id),
    )
    const snapshot = current
    file.value = {
      ...current,
      tunnels: current.tunnels.map(tunnel =>
        ids.has(tunnel.id) ? { ...tunnel, groupId: targetGroupId, valide: false } : tunnel,
      ),
    }
    selectedTunnelId.value = previous.tunnels[0].id
    dirty.value = true
    await persistOrRevert(snapshot)
    return true
  }

  async function splitGroup(groupId: string): Promise<boolean> {
    const current = file.value
    const group = groups.value.find(candidate => candidate.id === groupId)
    if (!current || !group || !group.merged) return false

    const ids = new Set(group.tunnels.map(tunnel => tunnel.id))
    const snapshot = current
    file.value = {
      ...current,
      tunnels: current.tunnels.map(tunnel =>
        ids.has(tunnel.id) ? { ...tunnel, groupId: null, valide: false } : tunnel,
      ),
    }
    selectedTunnelId.value = group.tunnels[0].id
    dirty.value = true
    await persistOrRevert(snapshot)
    return true
  }

  /**
   * Bascule le marqueur d'examen d'un groupe — ou d'un tunnel isolé.
   *
   * Le geste porte sur **tous** les tronçons du groupe. Il écrit immédiatement :
   * le backend applique ou rétablit le lissage d'altitude du groupe dans le GPX,
   * puis régénère l'analyse altimétrique.
   */
  async function toggleGroupValidated(tunnelId: string): Promise<void> {
    const current = file.value
    if (!current) return
    const target = current.tunnels.find(tunnel => tunnel.id === tunnelId)
    if (!target) return

    const members = current.tunnels.filter(tunnel =>
      target.groupId
        ? tunnel.groupId === target.groupId
        : tunnel.id === target.id,
    )
    const next = !members.every(tunnel => tunnel.valide)
    const ids = new Set(members.map(tunnel => tunnel.id))

    const snapshot = current
    file.value = {
      ...current,
      tunnels: current.tunnels.map(tunnel =>
        ids.has(tunnel.id) ? { ...tunnel, valide: next } : tunnel,
      ),
    }
    dirty.value = true
    await persistOrRevert(snapshot)
  }

  /**
   * Persiste l'état courant et applique le lissage d'altitude.
   *
   * Le backend rétablit les relevés précédents, puis lisse les groupes validés
   * (une rampe sur l'enveloppe du groupe). Quand le GPX change, l'analyse
   * altimétrique est régénérée : le profil est rechargé pour suivre la
   * correction. Ne pose pas `validated` — c'est le rôle du bouton de la barre.
   */
  async function commit(
    traceId: string,
    source: TraceVariant = viewVariant.value,
  ): Promise<TunnelFile> {
    const current = file.value
    if (!current) {
      throw new Error("Aucun fichier de tunnels n'est chargé.")
    }
    // L'état est figé **à l'appel** : si un autre geste modifie le fichier
    // pendant l'écriture, son propre commit suivra avec son propre état.
    const payload = current.tunnels

    // Deux gestes rapprochés ne doivent pas se chevaucher : chaque écriture part
    // après la précédente, même si la précédente a échoué.
    const run = commitChain.then(
      () => commitNow(traceId, payload, source),
      () => commitNow(traceId, payload, source),
    )
    commitChain = run.then(
      () => undefined,
      () => undefined,
    )
    return run
  }

  async function commitNow(
    traceId: string,
    tunnels: Tunnel[],
    variant: TraceVariant,
  ): Promise<TunnelFile> {
    // État local au moment du départ : s'il a changé depuis, un geste plus
    // récent a pris la main et son commit écrira le bon état — ne pas l'écraser.
    const started = file.value
    const tracesStore = useTracesStore()
    const traceOf = () => tracesStore.traces.find(trace => trace.id === traceId)
    // L'empreinte suivie est celle du GPX source : celui de la principale, ou
    // celui du GPX alternatif publié.
    const hashOf = () => {
      const trace = traceOf()
      return variant === 'alternative'
        ? trace?.alternative?.gpx_hash
        : trace?.hash
    }
    const previousHash = hashOf()
    saving.value = true
    try {
      const saved = await invoke<TunnelFile>('tunnels_save', {
        traceId,
        tunnels,
        ...(variant === 'alternative' ? { variant: 'alternative' } : {}),
      })
      fileExists.value = true
      if (file.value === started) {
        file.value = saved
        dirty.value = false
        boundsDraft.value = null
      }
      await tracesStore.loadTraces()

      // L'empreinte a changé : le backend a réécrit le GPX (lissage appliqué ou
      // rétabli) et régénéré l'analyse altimétrique. La comparaison d'empreinte
      // est exacte, là où l'horodatage de `altimetrie.json` est à la seconde.
      if (previousHash !== hashOf()) {
        const validated =
          variant === 'alternative'
            ? traceOf()?.alternative?.altimetrie_validated ?? false
            : traceOf()?.altimetrie_validated ?? false
        try {
          await useAltimetrieStore().reload(traceId, validated, variant)
        } catch (error) {
          console.warn(
            "[tunnels] Rechargement de l'altimétrie impossible :",
            error,
          )
        }
      }
      return saved
    } finally {
      saving.value = false
    }
  }

  async function save(
    traceId: string,
    source: TraceVariant = viewVariant.value,
  ): Promise<TunnelFile> {
    const saved = await commit(traceId, source)
    validated.value = true
    return saved
  }

  /**
   * Persiste un geste immédiat et rétablit l'état précédent s'il échoue.
   *
   * Le marqueur d'examen, la suppression, la fusion et la séparation changent
   * les altitudes : leur effet doit être visible tout de suite, il ne peut pas
   * attendre le bouton « Sauvegarder ».
   */
  async function persistOrRevert(snapshot: TunnelFile): Promise<void> {
    const traceId = viewTraceId.value
    if (!traceId) {
      throw new Error(
        "Trace de la vue non initialisée : impossible d'enregistrer le tunnel.",
      )
    }
    try {
      await commit(traceId)
    } catch (error) {
      file.value = snapshot
      dirty.value = true
      throw error
    }
  }

  function reset(): void {
    file.value = null
    fileExists.value = false
    loading.value = false
    saving.value = false
    validated.value = false
    dirty.value = false
    selectedTunnelId.value = null
    boundsDraft.value = null
    viewTraceId.value = null
    viewVariant.value = 'main'
    requirements.value = null
    loadError.value = null
    lastError.value = null
    lastErrorTraceId.value = null
  }

  // ─── File d'attente ────────────────────────────────────────────────

  /** Détecte les tunnels d'une source via hermes et retient la couverture. */
  async function detect(
    traceId: string,
    variant: TraceVariant = 'main',
  ): Promise<TunnelDetection> {
    const detection = await invoke<TunnelDetection>(
      'tunnels_detect_hermes',
      variant === 'alternative' ? { traceId, variant } : { traceId },
    )
    const key = jobKey(traceId, variant)
    if (detection.outsideCoverage) {
      outsideCoverage.value[key] = detection.datasetId
    } else {
      delete outsideCoverage.value[key]
    }
    return detection
  }

  /**
   * La fonctionnalité est-elle activée ? `Tunnels.Support.actif` reste le
   * commutateur du module, même si le moteur est désormais hermes.
   */
  async function featureEnabled(reason: RunReason): Promise<boolean> {
    if (!supportLoaded.value) await refreshSupport()
    if (support.value.active) return true
    if (reason === 'request') {
      ui.showWarning('La détection des tunnels est désactivée dans les paramètres.')
    }
    return false
  }

  /**
   * Le service est-il prêt pour le lot ? Une seule vérification par lot : le
   * dataset servi et les artefacts `tunnels-logiques.json` + `mm/` doivent être
   * `ready`. Le backend reste seul juge (il relit `/serving`).
   */
  async function readyToDetect(reason: RunReason): Promise<boolean> {
    const readiness = await hermes.ensureReady('tunnels')
    if (readiness.ok) return true

    // Au lancement, le serveur est en veille : l'échec est attendu, et le chip
    // Hermes en porte déjà l'explication. Seules les causes **durables**
    // (dataset absent, artefacts non préparés) méritent une notification.
    const durable =
      readiness.code !== 'HERMES_OFFLINE' && readiness.code !== 'HERMES_TIMEOUT'
    if (reason === 'request' || durable) {
      ui.showWarning(
        readiness.message ?? 'Détection des tunnels indisponible pour le moment.',
      )
    }
    return false
  }

  /**
   * Tâche de fond : vide la file, une trace à la fois.
   *
   * La préparation du serveur est vérifiée **une fois par lot** ; l'éligibilité,
   * elle, est revérifiée **avant chaque trace**, registre relu à la source.
   */
  async function runQueue(reason: RunReason): Promise<void> {
    if (isRunning.value) return
    isRunning.value = true
    const tracesStore = useTracesStore()

    const failures: string[] = []
    const uncovered: string[] = []
    let done = 0

    try {
      if (!(await featureEnabled(reason))) {
        queue.value = []
        return
      }

      let ready = false
      try {
        ready = await readyToDetect(reason)
      } catch (error) {
        console.error('[tunnels] Préparation hermes impossible :', error)
      }
      if (!ready) {
        queue.value = []
        return
      }

      while (queue.value.length > 0) {
        const item = queue.value.shift()
        if (!item) continue
        const traceId = item.traceId
        const key = jobKey(traceId, item.variant)
        if (failed.has(key)) {
          forced.delete(key)
          continue
        }

        currentTraceId.value = traceId
        currentVariant.value = item.variant
        progress.value = null
        lastError.value = null
        lastErrorTraceId.value = null

        await tracesStore.loadTraces()
        const trace = tracesStore.traces.find(candidate => candidate.id === traceId)
        const isForced = forced.has(key)
        forced.delete(key)

        if (!trace || trace.audit_status !== 'clean') continue
        if (item.variant === 'alternative' && !trace.alternative) continue
        const status =
          item.variant === 'alternative'
            ? trace.alternative?.tunnels_status
            : trace.tunnels_status
        if (!isForced && isTerminalStatus(status)) continue
        const label =
          item.variant === 'alternative' ? `${trace.name} (alternative)` : trace.name

        try {
          const result = await detect(traceId, item.variant)
          failed.delete(key)
          done += 1
          if (result.outsideCoverage) uncovered.push(label)
          // La vue suit la source qu'elle affiche : principale ou alternative.
          const isViewSource =
            viewTraceId.value === traceId && viewVariant.value === item.variant
          const hadSmoothing =
            isViewSource && (file.value?.elevationBackups?.length ?? 0) > 0
          if (isViewSource) {
            file.value = result.file
            fileExists.value = true
            validated.value = result.status === 'success'
            dirty.value = false
            selectedTunnelId.value = null
            boundsDraft.value = null
          }
          await tracesStore.loadTraces()
          if (hadSmoothing) {
            // La détection a rétabli les altitudes d'origine et régénéré
            // l'analyse : le profil doit suivre, comme après un commit.
            try {
              await useAltimetrieStore().reload(traceId, false, item.variant)
            } catch (error) {
              console.warn(
                "[tunnels] Rechargement de l'altimétrie impossible :",
                error,
              )
            }
          }
        } catch (error) {
          // Les commandes hermes préfixent leurs erreurs par un code machine :
          // le message utilisateur est nettoyé, le code reste dans la console.
          const parsed = parseHermesError(error)
          failed.add(key)
          lastError.value = parsed.message
          if (item.variant === 'main') lastErrorTraceId.value = traceId
          failures.push(`${label} (${parsed.message})`)
          console.warn(
            `[tunnels] Détection impossible pour « ${label} » [${parsed.code}] : ${parsed.message}`,
          )
          await tracesStore.loadTraces()
        } finally {
          progress.value = null
        }
      }
    } finally {
      isRunning.value = false
      currentTraceId.value = null
      currentVariant.value = 'main'
      progress.value = null
      report(done, failures, uncovered)
    }
  }

  /**
   * Bilan de fin de tâche : **une seule** notification par catégorie, jamais une
   * par circuit — un rattrapage au lancement peut en enchaîner des dizaines.
   */
  function report(done: number, failures: string[], uncovered: string[]): void {
    const detected = done - uncovered.length
    if (detected > 0) {
      ui.showSuccess(
        detected === 1
          ? 'Tunnels détectés pour 1 circuit.'
          : `Tunnels détectés pour ${detected} circuits.`,
      )
    }
    if (uncovered.length > 0) {
      const first =
        uncovered.length > 1
          ? `${uncovered[0]} +${uncovered.length - 1}`
          : uncovered[0]
      ui.showWarning(
        `Aucun tunnel détecté pour ${first} : la trace sort de la couverture du dataset servi.`,
      )
    }
    if (failures.length === 0) return
    const first =
      failures.length > 1 ? `${failures[0]} +${failures.length - 1}` : failures[0]
    ui.showWarning(
      `Détection des tunnels incomplète : ${detected} réussite(s), échec sur ${first}.`,
    )
  }

  /**
   * Demande explicite : relance même si le registre indique déjà une analyse.
   * La trace passe en tête de file.
   */
  function request(traceId: string, variant: TraceVariant = 'main'): void {
    if (currentTraceId.value === traceId && currentVariant.value === variant) return
    const key = jobKey(traceId, variant)
    failed.delete(key)
    forced.add(key)
    if (queue.value.some(item => jobKey(item.traceId, item.variant) === key)) return
    queue.value.unshift({ traceId, variant })
    void runQueue('request')
  }

  /**
   * Rattrapage au lancement : traces propres sans analyse terminale. Rien à
   * faire → aucune tâche ne démarre. Le module désactivé ne démarre rien.
   * Appelée aussi au retour du service hermes.
   */
  async function startCatchUp(): Promise<void> {
    await refreshSupport()
    if (!support.value.active) return

    const tracesStore = useTracesStore()
    await tracesStore.loadTraces()
    const pending = tracesStore.traces
      .filter(
        trace =>
          trace.audit_status === 'clean' &&
          !isTerminalStatus(trace.tunnels_status) &&
          !failed.has(trace.id),
      )
      .map(trace => trace.id)

    if (pending.length === 0) return
    for (const traceId of pending) {
      if (!isPending(traceId, 'main')) {
        queue.value.push({ traceId, variant: 'main' })
      }
    }
    void runQueue('catch-up')
  }

  async function bindProgress(): Promise<void> {
    if (progressBound) return
    progressBound = true
    try {
      await listen<TunnelProgress>('tunnels-progress', event => {
        const payload = event.payload
        if (
          payload.traceId === currentTraceId.value ||
          payload.traceId === viewTraceId.value
        ) {
          progress.value = payload
        }
      })
    } catch (error) {
      progressBound = false
      console.error('[tunnels] Écoute de la progression impossible :', error)
    }
  }

  return {
    // État de vue
    file,
    fileExists,
    loading,
    saving,
    validated,
    dirty,
    selectedTunnelId,
    boundsDraft,
    requirements,
    loadError,
    // État de file et support
    queue,
    currentTraceId,
    currentVariant,
    isRunning,
    progress,
    support,
    supportLoaded,
    lastError,
    lastErrorTraceId,
    // Getters
    displayFile,
    tunnels,
    groups,
    tunnelCount,
    validatedGroupCount,
    selectedGroup,
    selectedTunnelIds,
    isPending,
    isPreparing,
    progressFor,
    outsideCoverageDataset,
    // Chargement / support
    loadOrCreate,
    refreshSupport,
    refreshRequirements,
    // Édition
    selectTunnel,
    createTunnel,
    draftTunnelBound,
    clearTunnelDraft,
    updateTunnelBound,
    toggleGroupValidated,
    deleteGroup,
    mergeWithPrevious,
    splitGroup,
    commit,
    save,
    reset,
    // File
    detect,
    request,
    startCatchUp,
    bindProgress,
  }
})
