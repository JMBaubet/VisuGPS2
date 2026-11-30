/**
 * Construction des charges utiles de l'éditeur de trace.
 *
 * Fonctions pures, sans dépendance UI : elles traduisent le chemin saisi
 * (nœuds, profils, géométries calculées) en la forme attendue par
 * `audit_apply_edit`. Le bloc inséré contient **tous** les points du chemin —
 * points de passage et géométries ORS — et les segments désignent leurs bornes
 * par index dans ce bloc ou par identifiant d'ancre conservée.
 *
 * **Conventions de saisie** :
 * - déport du départ : l'ancre est le premier nœud, puis les clics s'éloignent
 *   de la trace ; le chemin est inséré en tête dans le sens inverse ;
 * - déport de l'arrivée : l'ancre ouvre le chemin, les clics s'ajoutent à sa
 *   suite ; le chemin est ajouté tel quel ;
 * - portion : les deux bornes encadrent des points de passage.
 */

import type {
  ApplyEditPayload,
  AuditPoint,
  EditInputPoint,
  EditNode,
  EditProfile,
  EditSegmentInput,
  LatLon,
} from '../stores/audit'

/** Profil et géométrie interne d'un segment saisi (vide en manuel). */
export interface EditPath {
  profile: EditProfile
  interior: LatLon[]
}

function inputPoint(node: EditNode): EditInputPoint {
  return { lat: node.lat, lon: node.lon, ele: null }
}

function inputCoord(coord: LatLon): EditInputPoint {
  return { lat: coord.lat, lon: coord.lon, ele: null }
}

function segmentInput(
  profile: EditProfile,
  start: EditSegmentInput['start'],
  end: EditSegmentInput['end'],
): EditSegmentInput {
  return { profile, start, end }
}

/**
 * Charge utile d'un déport du départ, ou `null` si la saisie est incomplète.
 *
 * Les clics sont saisis de l'ancre vers l'extérieur ; le bloc est renversé pour
 * que la trace commence par le nouveau départ (le point le plus éloigné).
 */
export function buildStartEditPayload(
  nodes: EditNode[],
  profiles: EditProfile[],
  coords: LatLon[][],
  working: AuditPoint[],
): ApplyEditPayload | null {
  const anchor = nodes[0]
  if (!anchor || anchor.anchorId === null) return null
  const anchorIndex = working.findIndex((point) => point.id === anchor.anchorId)
  if (anchorIndex < 0) return null
  const free = nodes.slice(1)
  if (free.length === 0) return null
  if (profiles.length !== free.length || coords.length !== free.length) return null

  const points: EditInputPoint[] = []
  const knotIndex: number[] = new Array(free.length)
  for (let i = free.length - 1; i >= 0; i--) {
    knotIndex[i] = points.length
    points.push(inputPoint(free[i]))
    // Géométrie interne entre ce point et le précédent du chemin (ancre pour
    // le dernier, point de passage pour les autres), parcourue à l'envers.
    for (const coord of [...coords[i]].reverse()) points.push(inputCoord(coord))
  }

  const segments: EditSegmentInput[] = []
  for (let i = free.length - 1; i >= 1; i--) {
    segments.push(
      segmentInput(
        profiles[i],
        { pointIndex: knotIndex[i] },
        { pointIndex: knotIndex[i - 1] },
      ),
    )
  }
  segments.push(
    segmentInput(
      profiles[0],
      { pointIndex: knotIndex[0] },
      { anchorId: anchor.anchorId },
    ),
  )

  return {
    kind: 'start',
    removed: anchorIndex > 0 ? { start: 0, end: anchorIndex - 1 } : null,
    points,
    segments,
  }
}

/**
 * Charge utile d'un déport de l'arrivée, ou `null` si la saisie est incomplète.
 *
 * Le chemin suit l'ordre des clics : ancre, géométries et points de passage
 * jusqu'à la nouvelle arrivée.
 */
export function buildEndEditPayload(
  nodes: EditNode[],
  profiles: EditProfile[],
  coords: LatLon[][],
  working: AuditPoint[],
): ApplyEditPayload | null {
  const anchor = nodes[0]
  if (!anchor || anchor.anchorId === null) return null
  const anchorIndex = working.findIndex((point) => point.id === anchor.anchorId)
  if (anchorIndex < 0) return null
  const free = nodes.slice(1)
  if (free.length === 0) return null
  if (profiles.length !== free.length || coords.length !== free.length) return null

  const points: EditInputPoint[] = []
  const knotIndex: number[] = new Array(free.length)
  for (let i = 0; i < free.length; i++) {
    // La géométrie interne précède le point qu'elle rejoint (géométrie de
    // l'ancre pour le premier, du point précédent ensuite).
    for (const coord of coords[i]) points.push(inputCoord(coord))
    knotIndex[i] = points.length
    points.push(inputPoint(free[i]))
  }

  const segments: EditSegmentInput[] = [
    segmentInput(
      profiles[0],
      { anchorId: anchor.anchorId },
      { pointIndex: knotIndex[0] },
    ),
  ]
  for (let i = 1; i < free.length; i++) {
    segments.push(
      segmentInput(
        profiles[i],
        { pointIndex: knotIndex[i - 1] },
        { pointIndex: knotIndex[i] },
      ),
    )
  }

  return {
    kind: 'end',
    removed:
      anchorIndex < working.length - 1
        ? { start: anchorIndex + 1, end: working.length - 1 }
        : null,
    points,
    segments,
  }
}
