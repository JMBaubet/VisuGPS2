/**
 * Primitives d'édition de la caméra d'un keyframe, partagées par l'éditeur
 * desktop (`CameraEditor`) et la télécommande (`stores/remote`).
 *
 * Chaque fonction agit sur le keyframe **courant** du curseur (celui que
 * `currentKeyframe` résout) et refuse silencieusement l'édition quand aucun
 * keyframe n'est sélectionné ou que sa caméra est figée (segment validé ou
 * keyframe hérité). La carte Mapbox est mise à jour en direct ; la persistance
 * reste celle de l'éditeur (sauvegarde explicite / debounce).
 */

import { useEditionStore } from '../stores/edition'
import { useEditionMap } from './useEditionMap'

const FALLBACK_PITCH_MIN = 0
const FALLBACK_PITCH_MAX = 85
const FALLBACK_ZOOM_MIN = 0
const FALLBACK_ZOOM_MAX = 22

/** Keyframe courant, ou `null` s'il est absent, verrouillé, ou si le mode
 * pauses/étiquettes est actif (l'éditeur desktop cible alors les pauses ou
 * les étiquettes, pas les keyframes : une commande distante ne doit pas
 * modifier un keyframe invisible). */
function editableKeyframe() {
  const store = useEditionStore()
  if (store.pauseMode || store.labelMode) return null
  const keyframe = store.currentKeyframe
  if (!keyframe) return null
  if (store.isKeyframeCamLocked(keyframe.distance_from_start_m)) return null
  return keyframe
}

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value))

/** Applique un pitch absolu (borné 0–85°) et rend la valeur retenue. */
export function applyPitch(value: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  const clamped = clamp(value, FALLBACK_PITCH_MIN, FALLBACK_PITCH_MAX)
  useEditionMap().map.value?.setPitch(clamped)
  useEditionStore().updateKeyframe(keyframe.distance_from_start_m, {
    pitch: clamped,
  })
  return clamped
}

/** Applique un zoom absolu (borné 0–22) et rend la valeur retenue. */
export function applyZoom(value: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  const clamped = clamp(value, FALLBACK_ZOOM_MIN, FALLBACK_ZOOM_MAX)
  useEditionMap().map.value?.setZoom(clamped)
  useEditionStore().updateKeyframe(keyframe.distance_from_start_m, {
    zoom: clamped,
  })
  return clamped
}

/** Applique un cap absolu (normalisé [0, 360)) et rend la valeur retenue. */
export function applyBearing(value: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  const normalized = ((value % 360) + 360) % 360
  useEditionMap().map.value?.setBearing(normalized)
  useEditionStore().updateKeyframe(keyframe.distance_from_start_m, {
    bearing: normalized,
  })
  return normalized
}

/** Pitch ± delta (borné), à partir de la valeur courante du keyframe. */
export function adjustPitch(delta: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  return applyPitch(keyframe.cam.pitch + delta)
}

/** Zoom ± delta (borné). */
export function adjustZoom(delta: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  return applyZoom(keyframe.cam.zoom + delta)
}

/** Cap ± delta (normalisé). */
export function adjustBearing(delta: number): number | null {
  const keyframe = editableKeyframe()
  if (!keyframe) return null
  return applyBearing(keyframe.cam.bearing + delta)
}

/** Remet le pitch au défaut du paramètre `Edition.Camera.pitchDefaut`. */
export function resetPitch(): number | null {
  return applyPitch(useEditionStore().defaultPitch)
}

/** Remet le zoom au défaut du paramètre `Edition.Camera.zoomDefaut`. */
export function resetZoom(): number | null {
  return applyZoom(useEditionStore().defaultZoom)
}

/**
 * Déplace la cible observée de la caméra (centre de la vue) du delta écran
 * `(dx, dy)` : le centre est projeté, décalé en pixels, puis reprojeté. Le
 * pitch et le cap du keyframe sont conservés.
 */
export function moveTarget(dx: number, dy: number): void {
  const map = useEditionMap().map.value
  const keyframe = editableKeyframe()
  if (!map || !keyframe) return
  const center = map.getCenter()
  const point = map.project(center)
  const next = map.unproject([point.x + dx, point.y + dy])
  map.jumpTo({ center: [next.lng, next.lat] })
  useEditionStore().updateKeyframe(keyframe.distance_from_start_m, {
    lng: next.lng,
    lat: next.lat,
  })
}

/**
 * Entrée dans le mode « cible » depuis le touchpad : vue du dessus (pitch 0°)
 * pendant le déplacement, comme le switch Cible de l'éditeur. Le pitch du
 * keyframe n'est pas modifié.
 */
export function beginTargetMove(): void {
  if (!editableKeyframe()) return
  useEditionStore().setRemoteTargeting(true)
  useEditionMap().map.value?.jumpTo({ pitch: 0 })
}

/** Sortie du mode « cible » : restaure le pitch du keyframe courant. */
export function endTargetMove(): void {
  useEditionStore().setRemoteTargeting(false)
  const map = useEditionMap().map.value
  const keyframe = useEditionStore().currentKeyframe
  if (!map || !keyframe) return
  map.easeTo({ pitch: keyframe.cam.pitch, duration: 200 })
}

/**
 * Recentre la cible sur le point courant de la trace (double-tap sur Cible) :
 * le centre caméra du keyframe est ramené sur le traceur.
 */
export function recenterTarget(): void {
  const store = useEditionStore()
  const map = useEditionMap().map.value
  const keyframe = editableKeyframe()
  const traceur = store.interpolatedTraceur
  if (!map || !keyframe || !traceur) return
  map.jumpTo({ center: [traceur.lng, traceur.lat] })
  store.updateKeyframe(keyframe.distance_from_start_m, {
    lng: traceur.lng,
    lat: traceur.lat,
  })
}
