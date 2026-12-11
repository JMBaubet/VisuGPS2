/**
 * Store Pinia des **pauses caméra** (vue d'édition).
 *
 * Pattern Setup Store (cf. app.ts, keyframes.ts).
 *
 * Wrappe les 3 commandes Tauri de persistance :
 *   - `loadPauses` : charge `pauses.json` d'une source (ou null) ;
 *   - `savePauses` : sauvegarde un `PauseSet` ;
 *   - `clearPauses` : supprime le fichier d'une source.
 *
 * Un seul fichier par source — `traces/{trace_id}/pauses.json` ou
 * `traces/{trace_id}/alternative/pauses.json` — **indépendant du ratio**
 * 16:9 / 4:3.
 *
 * Les **réglages** d'une pause existante (caméra, durée) sont staged en
 * mémoire par `updatePauseCam`/`setPauseDuration` puis écrits par `saveNow`
 * (bouton « Modifier la pause » de l'éditeur) ; un changement d'état non
 * enregistré est annulé côté éditeur. L'**ajout** et la **suppression** d'une
 * pause sont persistés automatiquement (debounce 300 ms), la variante étant
 * figée à la programmation pour ne jamais écrire dans l'autre source.
 */

import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  DEFAULT_PAUSE_DURATION_S,
  PAUSE_EPSILON_M,
  clampPauseDuration,
  findPauseAt,
  type PauseSet,
  type TracePause,
} from '../algorithms/pauses'
import type { CamState } from '../algorithms/keyframeGenerator'
import type { TraceVariant } from './traces'

/** Délai de regroupement des sauvegardes automatiques (ms). */
const SAVE_DEBOUNCE_MS = 300

/** Argument `variant` des commandes : absent pour la trace principale. */
function variantArgs(variant: TraceVariant): { variant?: TraceVariant } {
  return variant === 'alternative' ? { variant: 'alternative' } : {}
}

/** Trie les pauses par distance croissante (tri en place du jeu chargé). */
function sortPauses(set: PauseSet): PauseSet {
  set.pauses.sort((a, b) => a.distance_from_start_m - b.distance_from_start_m)
  return set
}

export const usePausesStore = defineStore('pauses', () => {
  /** Jeu de pauses de la source courante, ou null tant qu'aucune n'est chargée. */
  const pauseSet = ref<PauseSet | null>(null)

  /** Variante associée au jeu courant : cible des sauvegardes automatiques. */
  const variant = ref<TraceVariant>('main')

  /** Pauses du jeu courant, triées par distance (liste vide si aucun jeu). */
  const pauses = computed<TracePause[]>(() => pauseSet.value?.pauses ?? [])

  /** Timer du debounce de sauvegarde. */
  let saveTimer: ReturnType<typeof setTimeout> | null = null
  /** Sauvegarde en attente, avec sa variante figée à la programmation. */
  let pendingSave: { set: PauseSet; variant: TraceVariant } | null = null

  /** Annule une sauvegarde en attente sans l'écrire. */
  function cancelPendingSave(): void {
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    pendingSave = null
  }

  /**
   * Installe le jeu de pauses d'une source (trié) et mémorise sa variante.
   *
   * À appeler après `loadPauses` (qui écrit la sauvegarde en attente de la
   * source précédente avant de changer de source).
   */
  function setPauseSet(
    set: PauseSet | null,
    loadedVariant: TraceVariant = 'main',
  ): void {
    cancelPendingSave()
    variant.value = loadedVariant
    pauseSet.value = set ? sortPauses(set) : null
  }

  /** Vide le jeu local (changement de trace, démontage de la vue). */
  function clearPauseSet(): void {
    cancelPendingSave()
    pauseSet.value = null
    variant.value = 'main'
  }

  /** Programme une sauvegarde automatique du jeu courant (debounce). */
  function scheduleSave(): void {
    const set = pauseSet.value
    if (!set) return
    pendingSave = { set, variant: variant.value }
    if (saveTimer) clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      void flushPendingSave()
    }, SAVE_DEBOUNCE_MS)
  }

  /**
   * Écrit immédiatement la sauvegarde automatique en attente, si elle existe.
   *
   * Appelé avant un changement de source (la variante est déjà figée dans la
   * sauvegarde) et au démontage de la vue.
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
      await savePauses(pending.set, pending.variant)
    } catch (error) {
      console.warn('[pauses] Sauvegarde automatique échouée :', error)
      // Conserver la modification pour permettre une nouvelle tentative
      // lors d'un prochain flush (bascule de source, démontage).
      if (!pendingSave) pendingSave = pending
    }
  }

  /** Sauvegarde un jeu de pauses sur disque. */
  async function savePauses(
    set: PauseSet,
    forVariant: TraceVariant,
  ): Promise<void> {
    await invoke('save_pauses', {
      traceId: set.trace_id,
      pausesJson: set, // sérialisé automatiquement par Tauri
      ...variantArgs(forVariant),
    })
  }

  /**
   * Écrit immédiatement le jeu courant (bouton « Modifier la pause »).
   *
   * Les réglages de caméra/durée ne sont pas sauvegardés automatiquement :
   * cette action est le point d'enregistrement explicite. Une sauvegarde
   * d'ajout/suppression en attente est absorbée par l'écriture complète.
   */
  async function saveNow(): Promise<void> {
    const set = pauseSet.value
    if (!set) return
    cancelPendingSave()
    await savePauses(set, variant.value)
  }

  /**
   * Charge les pauses persistées d'une source de trace.
   *
   * Valide la forme minimale (`trace_id` + `pauses` tableau). En cas de forme
   * invalide, log et renvoie null (le frontend repart d'un jeu vide). La
   * sauvegarde en attente de la source précédente est écrite avant la lecture.
   */
  async function loadPauses(
    traceId: string,
    loadedVariant: TraceVariant = 'main',
  ): Promise<PauseSet | null> {
    await flushPendingSave()
    try {
      const result = await invoke<PauseSet | null>('get_pauses', {
        traceId,
        ...variantArgs(loadedVariant),
      })

      if (result === null || result === undefined) return null

      if (typeof result.trace_id !== 'string' || !Array.isArray(result.pauses)) {
        console.warn(
          `[pauses] JSON invalide pour la trace ${traceId} (trace_id ou pauses manquants).`,
        )
        return null
      }

      return result
    } catch (error) {
      console.error(`[pauses] Erreur de chargement pour la trace ${traceId} :`, error)
      return null
    }
  }

  /**
   * Supprime le fichier de pauses d'une source (audit appliqué). Tolérant si
   * absent ; le jeu local est vidé s'il correspond à la source supprimée.
   */
  async function clearPauses(
    traceId: string,
    forVariant: TraceVariant = 'main',
  ): Promise<void> {
    // Ne jeter que la sauvegarde qui vise la source supprimée : une édition
    // en attente sur une autre trace / variante doit survivre.
    if (
      pendingSave &&
      pendingSave.set.trace_id === traceId &&
      pendingSave.variant === forVariant
    ) {
      cancelPendingSave()
    }
    await invoke('delete_pauses', {
      traceId,
      ...variantArgs(forVariant),
    })
    if (pauseSet.value?.trace_id === traceId && variant.value === forVariant) {
      pauseSet.value = { trace_id: traceId, pauses: [] }
    }
  }

  /**
   * Ajoute une pause à la distance donnée.
   *
   * Refuse un doublon à moins de `PAUSE_EPSILON_M` et toute absence de jeu
   * (les pauses sont chargées avant l'affichage de la vue). La caméra est
   * copiée : la pause ne partage pas l'objet interpolé de la carte.
   */
  function addPause(
    distanceM: number,
    cam: CamState,
    durationS: number = DEFAULT_PAUSE_DURATION_S,
  ): TracePause | null {
    const set = pauseSet.value
    if (!set) return null
    if (findPauseAt(set.pauses, distanceM, PAUSE_EPSILON_M)) return null

    const pause: TracePause = {
      distance_from_start_m: distanceM,
      duration_s: clampPauseDuration(durationS),
      cam: { ...cam },
    }
    const index = set.pauses.findIndex(
      p => p.distance_from_start_m > distanceM,
    )
    if (index === -1) set.pauses.push(pause)
    else set.pauses.splice(index, 0, pause)

    scheduleSave()
    return pause
  }

  /** Met à jour le point de vue d'une pause (champs fournis uniquement). */
  function updatePauseCam(
    distanceM: number,
    updates: Partial<CamState>,
  ): void {
    const pause = pauseSet.value
      ? findPauseAt(pauseSet.value.pauses, distanceM)
      : null
    if (!pause) return
    Object.assign(pause.cam, updates)
  }

  /** Fixe la durée d'une pause (bornée 0..60 s, 0 = infinie). */
  function setPauseDuration(distanceM: number, durationS: number): void {
    const pause = pauseSet.value
      ? findPauseAt(pauseSet.value.pauses, distanceM)
      : null
    if (!pause) return
    pause.duration_s = clampPauseDuration(durationS)
  }

  /** Supprime la pause située à la distance donnée (tolérance 1 m). */
  function removePause(distanceM: number): void {
    const set = pauseSet.value
    if (!set) return
    const index = set.pauses.findIndex(
      p => Math.abs(p.distance_from_start_m - distanceM) <= PAUSE_EPSILON_M,
    )
    if (index === -1) return
    set.pauses.splice(index, 1)
    scheduleSave()
  }

  return {
    // État
    pauseSet,
    variant,
    // Getters
    pauses,
    // Actions
    loadPauses,
    setPauseSet,
    clearPauseSet,
    flushPendingSave,
    saveNow,
    clearPauses,
    addPause,
    updatePauseCam,
    setPauseDuration,
    removePause,
  }
})
