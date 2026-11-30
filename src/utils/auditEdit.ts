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
  return { lat: node.lat, lon: node.lon, ele: node.ele ?? null }
}

function inputCoord(coord: LatLon): EditInputPoint {
  return { lat: coord.lat, lon: coord.lon, ele: coord.ele ?? null }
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
  // L'ancre est le **dernier** nœud : chaque clic s'éloigne de la trace et
  // préfixe la liste. Les nœuds restants sont déjà dans l'ordre de la trace.
  const anchor = nodes[nodes.length - 1]
  if (!anchor || anchor.anchorId === null) return null
  const anchorIndex = working.findIndex((point) => point.id === anchor.anchorId)
  if (anchorIndex < 0) return null
  const free = nodes.slice(0, -1)
  if (free.length === 0) return null
  if (profiles.length !== free.length || coords.length !== free.length) return null

  // Bloc : chaque point de passage suivi des points internes du segment qui
  // mène au suivant (ou à l'ancre pour le dernier).
  const points: EditInputPoint[] = []
  const knotIndex: number[] = new Array(free.length)
  for (let i = 0; i < free.length; i++) {
    knotIndex[i] = points.length
    points.push(inputPoint(free[i]))
    for (const coord of coords[i]) points.push(inputCoord(coord))
  }

  const segments: EditSegmentInput[] = []
  for (let i = 0; i < free.length - 1; i++) {
    segments.push(
      segmentInput(
        profiles[i],
        { pointIndex: knotIndex[i] },
        { pointIndex: knotIndex[i + 1] },
      ),
    )
  }
  segments.push(
    segmentInput(
      profiles[free.length - 1],
      { pointIndex: knotIndex[free.length - 1] },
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
 * Charge utile d'une portion remplacée, ou `null` si la saisie est incomplète.
 *
 * Les deux bornes sont conservées ; les points de passage et les géométries
 * calculées composent le chemin entre elles.
 */
export function buildPortionEditPayload(
  nodes: EditNode[],
  profiles: EditProfile[],
  coords: LatLon[][],
  working: AuditPoint[],
): ApplyEditPayload | null {
  const first = nodes[0]
  const last = nodes[nodes.length - 1]
  if (!first || first.anchorId === null) return null
  if (!last || last.anchorId === null) return null
  if (nodes.length < 2) return null
  if (profiles.length !== nodes.length - 1 || coords.length !== nodes.length - 1) {
    return null
  }

  const startIndex = working.findIndex((point) => point.id === first.anchorId)
  const endIndex = working.findIndex((point) => point.id === last.anchorId)
  if (startIndex < 0 || endIndex <= startIndex) return null

  // Bloc : géométries et points de passage, bornes exclues.
  const points: EditInputPoint[] = []
  const knotIndex = new Map<number, number>()
  for (let i = 0; i < nodes.length - 1; i++) {
    for (const coord of coords[i]) points.push(inputCoord(coord))
    const end = nodes[i + 1]
    if (end.anchorId === null) {
      knotIndex.set(i, points.length)
      points.push(inputPoint(end))
    }
  }

  const segments: EditSegmentInput[] = []
  for (let i = 0; i < nodes.length - 1; i++) {
    const start: EditSegmentInput['start'] =
      i === 0
        ? { anchorId: first.anchorId }
        : { pointIndex: knotIndex.get(i - 1)! }
    const end = nodes[i + 1]
    const endBoundary: EditSegmentInput['end'] =
      end.anchorId === null
        ? { pointIndex: knotIndex.get(i)! }
        : { anchorId: end.anchorId }
    segments.push(segmentInput(profiles[i], start, endBoundary))
  }

  return {
    kind: 'portion',
    removed:
      endIndex - startIndex > 1
        ? { start: startIndex + 1, end: endIndex - 1 }
        : null,
    points,
    segments,
  }
}

/**
 * Charge utile de la suppression d'une portion : les deux bornes restent, tous
 * les points entre elles disparaissent, sans chemin de remplacement.
 */
export function buildPortionDeletePayload(
  nodes: EditNode[],
  working: AuditPoint[],
): ApplyEditPayload | null {
  const first = nodes[0]
  const last = nodes[nodes.length - 1]
  if (!first || first.anchorId === null) return null
  if (!last || last.anchorId === null) return null
  const startIndex = working.findIndex((point) => point.id === first.anchorId)
  const endIndex = working.findIndex((point) => point.id === last.anchorId)
  if (startIndex < 0 || endIndex <= startIndex + 1) return null

  return {
    kind: 'portion',
    removed: { start: startIndex + 1, end: endIndex - 1 },
    points: [],
    segments: [
      {
        profile: 'manual',
        start: { anchorId: first.anchorId },
        end: { anchorId: last.anchorId },
      },
    ],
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
