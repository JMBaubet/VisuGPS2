/**
 * Store Pinia des **étiquettes SVG** (vue d'édition).
 *
 * Pattern Setup Store (cf. app.ts, pauses.ts).
 *
 * Deux responsabilités :
 *   - **catalogue** : charge la liste fusionnée des SVG disponibles
 *     (`get_etiquettes_catalog`) et met en cache le contenu d'une variante
 *     (`get_etiquette_svg`) pour l'aperçu et le rendu carte ;
 *   - **jeu d'étiquettes de la source courante** : charge/écrit `labels.json`
 *     (`get_labels` / `save_labels` / `delete_labels`), un seul fichier par
 *     source, indépendant du ratio.
 *
 * Comme pour les pauses, l'**existence** (ajout/suppression) est persistée
 * automatiquement (debounce 300 ms, variante figée à la programmation) ; les
 * réglages (orientation, pré/post, zoom) sont staged en mémoire par
 * `updateLabel` puis écrits par `saveNow` (bouton « Valider » du widget).
 */

import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  clampPrePost,
  clampZoomPct,
  createLabelId,
  type LabelAutoKind,
  type LabelCatalog,
  type LabelCatalogEntry,
  type LabelOrientation,
  type LabelSet,
  type TraceLabel,
} from '../algorithms/labels'
import type { AutoLabelSpec } from '../algorithms/autoLabels'
import type { TraceVariant } from './traces'

/** Délai de regroupement des sauvegardes automatiques (ms). */
const SAVE_DEBOUNCE_MS = 300

/** Argument `variant` des commandes : absent pour la trace principale. */
function variantArgs(variant: TraceVariant): { variant?: TraceVariant } {
  return variant === 'alternative' ? { variant: 'alternative' } : {}
}

/** Trie les étiquettes par distance croissante (tri stable, en place). */
function sortLabels(set: LabelSet): LabelSet {
  set.labels.sort((a, b) => a.distance_from_start_m - b.distance_from_start_m)
  return set
}

/** Clé de cache d'une variante SVG. */
function svgKey(folder: string, base: string, orientation: LabelOrientation): string {
  return `${folder}|${base}|${orientation}`
}

/** Valeurs par défaut d'une étiquette créée. */
export interface NewLabelDefaults {
  orientation: LabelOrientation
  preM: number
  postM: number
  zoomPct: number
}

export const useLabelsStore = defineStore('labels', () => {
  // --- Catalogue ---

  /** Catalogue fusionné des étiquettes disponibles, ou null tant que non chargé. */
  const catalog = ref<LabelCatalog | null>(null)

  /** `true` une fois le catalogue chargé (même vide). */
  const catalogLoaded = ref(false)

  /** Contenu des variantes résolues, par clé `folder|base|orientation`. */
  const svgCache = ref<Record<string, string>>({})

  // --- Jeu de la source courante ---

  /** Jeu d'étiquettes de la source courante, ou null. */
  const labelSet = ref<LabelSet | null>(null)

  /** Variante associée au jeu courant : cible des sauvegardes automatiques. */
  const variant = ref<TraceVariant>('main')

  /** Étiquettes du jeu courant, triées par distance (liste vide si aucun jeu). */
  const labels = computed<TraceLabel[]>(() => labelSet.value?.labels ?? [])

  /** Timer du debounce de sauvegarde. */
  let saveTimer: ReturnType<typeof setTimeout> | null = null
  /** Sauvegarde en attente, avec sa variante figée à la programmation. */
  let pendingSave: { set: LabelSet; variant: TraceVariant } | null = null

  /** Annule une sauvegarde en attente sans l'écrire. */
  function cancelPendingSave(): void {
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    pendingSave = null
  }

  /**
   * Charge le catalogue fusionné des étiquettes (idempotent sauf `force`).
   *
   * Un échec est loggé et laisse le catalogue précédent intact ; le widget
   * affiche alors la liste vide plutôt que de bloquer la vue.
   */
  async function loadCatalog(force = false): Promise<void> {
    if (catalogLoaded.value && !force) return
    try {
      const result = await invoke<LabelCatalog>('get_etiquettes_catalog')
      if (!result || !Array.isArray(result.folders) || !Array.isArray(result.labels)) {
        console.warn('[labels] Catalogue invalide (folders/labels manquants).')
        return
      }
      catalog.value = result
      catalogLoaded.value = true
    } catch (error) {
      console.error('[labels] Erreur de chargement du catalogue :', error)
    }
  }

  /** Contenu déjà en cache d'une variante, ou null. */
  function cachedSvg(
    folder: string,
    base: string,
    orientation: LabelOrientation,
  ): string | null {
    return svgCache.value[svgKey(folder, base, orientation)] ?? null
  }

  /**
   * Résout le SVG d'une variante (cache mémoire), avec repli `center` côté
   * backend. Retourne null en cas d'échec (l'étiquette reste alors invisible).
   */
  async function loadEtiquetteSvg(
    folder: string,
    base: string,
    orientation: LabelOrientation,
  ): Promise<string | null> {
    const key = svgKey(folder, base, orientation)
    const cached = svgCache.value[key]
    if (cached !== undefined) return cached
    try {
      const svg = await invoke<string>('get_etiquette_svg', {
        folder,
        base,
        orientation,
      })
      svgCache.value = { ...svgCache.value, [key]: svg }
      return svg
    } catch (error) {
      console.warn(
        `[labels] SVG introuvable pour ${folder}/${base}__${orientation} :`,
        error,
      )
      return null
    }
  }

  /**
   * Entrées du catalogue d'un sous-dossier (racine : `''`).
   *
   * Le sélecteur manuel **exclut les bases `km-*`** : ce sont les distances
   * parcourues, proposées uniquement au paramétrage des étiquettes
   * automatiques.
   */
  function entriesInFolder(folder: string): LabelCatalogEntry[] {
    return (catalog.value?.labels ?? []).filter(
      entry => entry.folder === folder && !entry.base.startsWith('km'),
    )
  }

  // --- Jeu de la source courante ---

  /** Installe le jeu d'une source (trié) et mémorise sa variante. */
  function setLabelSet(set: LabelSet | null, loadedVariant: TraceVariant = 'main'): void {
    cancelPendingSave()
    variant.value = loadedVariant
    labelSet.value = set ? sortLabels(set) : null
  }

  /** Vide le jeu local (changement de trace, démontage de la vue). */
  function clearLabelSet(): void {
    cancelPendingSave()
    labelSet.value = null
    variant.value = 'main'
  }

  /** Programme une sauvegarde automatique du jeu courant (debounce). */
  function scheduleSave(): void {
    const set = labelSet.value
    if (!set) return
    pendingSave = { set, variant: variant.value }
    if (saveTimer) clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      void flushPendingSave()
    }, SAVE_DEBOUNCE_MS)
  }

  /** Écrit immédiatement la sauvegarde automatique en attente, si elle existe. */
  async function flushPendingSave(): Promise<void> {
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    const pending = pendingSave
    pendingSave = null
    if (!pending) return
    try {
      await saveLabels(pending.set, pending.variant)
    } catch (error) {
      console.warn('[labels] Sauvegarde automatique échouée :', error)
      if (!pendingSave) pendingSave = pending
    }
  }

  /** Sauvegarde un jeu d'étiquettes sur disque. */
  async function saveLabels(set: LabelSet, forVariant: TraceVariant): Promise<void> {
    await invoke('save_labels', {
      traceId: set.trace_id,
      labelsJson: set, // sérialisé automatiquement par Tauri
      ...variantArgs(forVariant),
    })
  }

  /**
   * Écrit immédiatement le jeu courant (bouton « Valider » du widget).
   * Absorbe une sauvegarde d'ajout/suppression en attente.
   */
  async function saveNow(): Promise<void> {
    const set = labelSet.value
    if (!set) return
    cancelPendingSave()
    await saveLabels(set, variant.value)
  }

  /**
   * Charge les étiquettes persistées d'une source de trace.
   *
   * Valide la forme minimale (`trace_id` + `labels` tableau). En cas de forme
   * invalide, log et renvoie null. La sauvegarde en attente de la source
   * précédente est écrite avant la lecture.
   */
  async function loadLabels(
    traceId: string,
    loadedVariant: TraceVariant = 'main',
  ): Promise<LabelSet | null> {
    await flushPendingSave()
    try {
      const result = await invoke<LabelSet | null>('get_labels', {
        traceId,
        ...variantArgs(loadedVariant),
      })

      if (result === null || result === undefined) return null

      if (typeof result.trace_id !== 'string' || !Array.isArray(result.labels)) {
        console.warn(
          `[labels] JSON invalide pour la trace ${traceId} (trace_id ou labels manquants).`,
        )
        return null
      }

      return result
    } catch (error) {
      console.error(`[labels] Erreur de chargement pour la trace ${traceId} :`, error)
      return null
    }
  }

  /**
   * Supprime le fichier d'étiquettes d'une source (audit appliqué). Tolérant
   * si absent ; le jeu local est vidé s'il correspond à la source supprimée.
   */
  async function clearLabels(
    traceId: string,
    forVariant: TraceVariant = 'main',
  ): Promise<void> {
    if (
      pendingSave &&
      pendingSave.set.trace_id === traceId &&
      pendingSave.variant === forVariant
    ) {
      cancelPendingSave()
    }
    await invoke('delete_labels', {
      traceId,
      ...variantArgs(forVariant),
    })
    if (labelSet.value?.trace_id === traceId && variant.value === forVariant) {
      labelSet.value = { trace_id: traceId, labels: [] }
    }
  }

  /**
   * Ajoute une étiquette à la distance donnée.
   *
   * Aucun refus de doublon : plusieurs étiquettes peuvent partager une ancre.
   * Les réglages sont bornés et copiés depuis les valeurs par défaut. `anchor`
   * fixe la coordonnée de la pointe (position sur la trace à la création).
   */
  function addLabel(
    distanceM: number,
    source: { folder: string; base: string },
    defaults: NewLabelDefaults,
    anchor?: { lng: number; lat: number },
  ): TraceLabel | null {
    const set = labelSet.value
    if (!set) return null

    const label: TraceLabel = {
      id: createLabelId(),
      distance_from_start_m: distanceM,
      folder: source.folder,
      base: source.base,
      orientation: defaults.orientation,
      pre_m: clampPrePost(defaults.preM),
      post_m: clampPrePost(defaults.postM),
      zoom_pct: clampZoomPct(defaults.zoomPct),
    }
    if (anchor) {
      label.lng = anchor.lng
      label.lat = anchor.lat
    }
    const index = set.labels.findIndex(
      l => l.distance_from_start_m > distanceM,
    )
    if (index === -1) set.labels.push(label)
    else set.labels.splice(index, 0, label)

    scheduleSave()
    return label
  }

  /** Met à jour les champs fournis d'une étiquette (staged, sans écriture). */
  function updateLabel(id: string, patch: Partial<TraceLabel>): void {
    const label = labelSet.value?.labels.find(l => l.id === id)
    if (!label) return
    if (patch.folder !== undefined) label.folder = patch.folder
    if (patch.base !== undefined) label.base = patch.base
    if (patch.orientation !== undefined) label.orientation = patch.orientation
    if (patch.pre_m !== undefined) label.pre_m = clampPrePost(patch.pre_m)
    if (patch.post_m !== undefined) label.post_m = clampPrePost(patch.post_m)
    if (patch.zoom_pct !== undefined) label.zoom_pct = clampZoomPct(patch.zoom_pct)
  }

  /**
   * Déplace l'ancre d'une étiquette le long de la timeline : la pointe revient
   * **sur la trace** à la nouvelle distance (coordonnées géographiques
   * effacées). Structuré comme l'ajout/suppression : auto-persisté en debounce.
   */
  function moveLabel(id: string, distanceM: number): void {
    const set = labelSet.value
    if (!set) return
    const label = set.labels.find(l => l.id === id)
    if (!label) return
    label.distance_from_start_m = distanceM
    delete label.lng
    delete label.lat
    sortLabels(set)
    scheduleSave()
  }

  /**
   * Positionne la pointe à une coordonnée géographique arbitraire (glisser
   * carte, possiblement **hors de la trace**) **sans modifier la distance** :
   * le rectangle de la timeline et la fenêtre pré/post restent à leur place.
   */
  function setLabelCoordinates(id: string, lng: number, lat: number): void {
    const set = labelSet.value
    if (!set) return
    const label = set.labels.find(l => l.id === id)
    if (!label) return
    label.lng = lng
    label.lat = lat
    scheduleSave()
  }

  /** Supprime une étiquette par identifiant (auto-persisté en debounce). */
  function removeLabel(id: string): void {
    const set = labelSet.value
    if (!set) return
    const index = set.labels.findIndex(l => l.id === id)
    if (index === -1) return
    set.labels.splice(index, 1)
    scheduleSave()
  }

  // --- Étiquettes automatiques (Départ / Distance / Arrivée) ---

  /** Étiquettes automatiques d'un type donné. */
  function autoLabels(kind: LabelAutoKind): TraceLabel[] {
    return labels.value.filter(label => label.auto === kind)
  }

  /** `true` si au moins une étiquette automatique de ce type existe. */
  function hasAuto(kind: LabelAutoKind): boolean {
    return labels.value.some(label => label.auto === kind)
  }

  /**
   * Remplace les étiquettes automatiques d'un type par les spécifications
   * fournies, enregistrées immédiatement (debounce).
   *
   * `positionAt` fournit la coordonnée de la trace à la distance de la
   * spécification (pointe posée sur le parcours).
   */
  function generateAutoLabels(
    kind: LabelAutoKind,
    specs: AutoLabelSpec[],
    positionAt: (distanceM: number) => { lng: number; lat: number } | null,
  ): TraceLabel[] {
    const set = labelSet.value
    if (!set) return []
    set.labels = set.labels.filter(label => label.auto !== kind)
    const created: TraceLabel[] = []
    for (const spec of specs) {
      const label: TraceLabel = {
        id: createLabelId(),
        distance_from_start_m: spec.distance_from_start_m,
        folder: spec.folder,
        base: spec.base,
        orientation: spec.orientation,
        pre_m: spec.pre_m,
        post_m: spec.post_m,
        zoom_pct: spec.zoom_pct,
        auto: kind,
      }
      const position = positionAt(spec.distance_from_start_m)
      if (position) {
        label.lng = position.lng
        label.lat = position.lat
      }
      set.labels.push(label)
      created.push(label)
    }
    sortLabels(set)
    scheduleSave()
    return created
  }

  /** Supprime toutes les étiquettes automatiques d'un type. */
  function removeAutoLabels(kind: LabelAutoKind): void {
    const set = labelSet.value
    if (!set) return
    const before = set.labels.length
    set.labels = set.labels.filter(label => label.auto !== kind)
    if (set.labels.length !== before) scheduleSave()
  }

  return {
    // État : catalogue
    catalog,
    catalogLoaded,
    svgCache,
    // État : source courante
    labelSet,
    variant,
    // Getters
    labels,
    // Actions : catalogue
    loadCatalog,
    cachedSvg,
    loadEtiquetteSvg,
    entriesInFolder,
    // Actions : source courante
    loadLabels,
    setLabelSet,
    clearLabelSet,
    flushPendingSave,
    saveNow,
    clearLabels,
    addLabel,
    updateLabel,
    moveLabel,
    setLabelCoordinates,
    removeLabel,
    autoLabels,
    hasAuto,
    generateAutoLabels,
    removeAutoLabels,
  }
})
