/**
 * Primitives d'édition de la caméra d'une **pause**, utilisées par l'éditeur
 * desktop (`CameraEditor`) en mode pauses.
 *
 * Chaque fonction agit sur la pause sous le curseur (`currentPause`) et refuse
 * silencieusement quand aucune pause n'est sélectionnée ou que le mode pauses
 * n'est pas actif. La carte Mapbox est mise à jour en direct ; la persistance
 * est automatique (debounce du store `pauses`).
 */

import { useEditionStore } from '../stores/edition'
import { usePausesStore } from '../stores/pauses'
import { useEditionMap } from './useEditionMap'

const FALLBACK_PITCH_MIN = 0
const FALLBACK_PITCH_MAX = 85
const FALLBACK_ZOOM_MIN = 0
const FALLBACK_ZOOM_MAX = 22

/** Pause courante, ou `null` si le mode pauses est inactif, le mode étiquettes
 * actif, ou aucune pause sous le curseur. */
function editablePause() {
  const store = useEditionStore()
  if (!store.pauseMode || store.labelMode) return null
  return store.currentPause
}

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value))

/** Applique un pitch absolu (borné 0–85°) à la pause courante. */
export function applyPausePitch(value: number): number | null {
  const pause = editablePause()
  if (!pause) return null
  const clamped = clamp(value, FALLBACK_PITCH_MIN, FALLBACK_PITCH_MAX)
  useEditionMap().map.value?.setPitch(clamped)
  usePausesStore().updatePauseCam(pause.distance_from_start_m, {
    pitch: clamped,
  })
  return clamped
}

/** Applique un zoom absolu (borné 0–22) à la pause courante. */
export function applyPauseZoom(value: number): number | null {
  const pause = editablePause()
  if (!pause) return null
  const clamped = clamp(value, FALLBACK_ZOOM_MIN, FALLBACK_ZOOM_MAX)
  useEditionMap().map.value?.setZoom(clamped)
  usePausesStore().updatePauseCam(pause.distance_from_start_m, {
    zoom: clamped,
  })
  return clamped
}

/** Applique un cap absolu (normalisé [0, 360)) à la pause courante. */
export function applyPauseBearing(value: number): number | null {
  const pause = editablePause()
  if (!pause) return null
  const normalized = ((value % 360) + 360) % 360
  useEditionMap().map.value?.setBearing(normalized)
  usePausesStore().updatePauseCam(pause.distance_from_start_m, {
    bearing: normalized,
  })
  return normalized
}

/** Remet le pitch de la pause au défaut `Edition.Camera.pitchDefaut`. */
export function resetPausePitch(): number | null {
  return applyPausePitch(useEditionStore().defaultPitch)
}

/** Remet le zoom de la pause au défaut `Edition.Camera.zoomDefaut`. */
export function resetPauseZoom(): number | null {
  return applyPauseZoom(useEditionStore().defaultZoom)
}
