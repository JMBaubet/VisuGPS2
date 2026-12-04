// Construction des features GeoJSON d'une anomalie (IHM §5.1).
//
// Module **sans dépendance UI** : il ne manipule que des données (points,
// finding, éléments de rendu) et retourne des features neutres. Le composant se
// charge de les publier dans les registres de couches.
//
// Les géométries sont hétérogènes dans un layer unique : chaque feature porte
// ses propriétés visuelles (`color`, `width`, `opacity`, `radius`, `fill`,
// `stroke`, `strokeWidth`) et son `popupHtml`, conformément au rendu
// data-driven de la référence.

import type {
  AuditPoint,
  EditNode,
  EditProfile,
  Finding,
  LatLon,
  MapOverlay,
  SelectedEditSegment,
  TraceEdit,
} from '../../stores/audit'
import { MAP_COLORS, selectionWidth } from '../../utils/mapTheme'
import { PIN_COLORS } from '../../utils/mapPins'
import { AUDIT_COLORS } from './auditMapLayers'

/** Propriétés visuelles et popup portées par une feature. */
type FeatureProps = Record<string, unknown>

/** Nombre de points agrégés par la feature (indices de trace, base 0). */
const CTX_TEXT_UP = 'amont'
const CTX_TEXT_DN = 'aval'

/** Numéro de point affiché (base 1) — `ptNo` du JS. */
function ptNo(i: number): number {
  return i + 1
}

/** Coordonnée `[lon, lat]` du point d'indice `i`. */
function lngLat(points: AuditPoint[], i: number): [number, number] {
  const p = points[i]
  return [p?.lon ?? Number.NaN, p?.lat ?? Number.NaN]
}

/** Popup minimal : titre en gras puis lignes de détail. */
function popupHtml(title: string, rows: string[]): string {
  const head = `<div><strong>${title}</strong></div>`
  const body = rows.map((r) => `<div>${r}</div>`).join('')
  return head + body
}

/** Coordonnées affichées à 5 décimales (`lat, lon`). */
function coordText(lat: number, lon: number): string {
  return `${lat.toFixed(5)}, ${lon.toFixed(5)}`
}

/** Feature `Point` avec ses propriétés visuelles. */
function pointFeature(
  coords: [number, number],
  props: FeatureProps,
  idx?: number,
): GeoJSON.Feature {
  const f: GeoJSON.Feature = {
    type: 'Feature',
    properties: props,
    geometry: { type: 'Point', coordinates: coords },
  }
  if (idx !== undefined) f.properties = { ...props, _idx: idx }
  return f
}

/** Feature `LineString` avec ses propriétés visuelles. */
function lineFeature(
  coords: [number, number][],
  props: FeatureProps,
): GeoJSON.Feature {
  return {
    type: 'Feature',
    properties: props,
    geometry: { type: 'LineString', coordinates: coords },
  }
}

/** Résultat de rendu d'une anomalie. */
export interface FindingRender {
  /** Traits à publier dans `lyr-anomaly-lines`. */
  lines: GeoJSON.Feature[]
  /**
   * Traits des faux positifs : halo gris **plus large que la trace**, publié
   * dans une couche placée sous elle (la trace reste visible).
   */
  fpLines: GeoJSON.Feature[]
  /** Points à publier dans `lyr-anomaly-points`. */
  points: GeoJSON.Feature[]
  /** Tracé de routage appliqué (anomalie corrigée), sinon collection vide. */
  applied: GeoJSON.FeatureCollection
  /**
   * Ancienne route d'une correction par routage (points d'origine), gris épais
   * sous la trace. Collection vide sinon.
   */
  origRoute: GeoJSON.FeatureCollection
  /**
   * Coordonnées couvertes par le rendu : le composant en déduit les bornes de
   * centrage (`fitBounds`) sans reconstruire la géométrie.
   */
  bounds: [number, number][]
}

/**
 * Propriétés d'un trait de portion d'anomalie.
 *
 * Une portion non sélectionnée est en teal ; la sélection reprend la couleur
 * d'état de l'anomalie (`color`) et s'épaissit de 4 px. Aucun liseré.
 */
function segmentLineProps(
  color: string,
  width: number,
  selected: boolean,
  opacity: number,
  popup: string,
): FeatureProps {
  return {
    color: selected ? color : MAP_COLORS.segment,
    width: selected ? selectionWidth(width) : width,
    opacity,
    popupHtml: popup,
  }
}

/**
 * Construit le rendu d'une anomalie selon son type et son statut.
 *
 * `overlay` fournit les ancres de routage RP (couleur et rayon des points
 * d'ancre) ; il peut être `null` tant que la commande de rendu n'a pas répondu.
 * `selectedId` désigne l'anomalie sélectionnée : sa ligne prend la couleur
 * d'état et l'épaisseur de sélection, les autres restent en teal. Les points,
 * eux, gardent toujours leur couleur d'état.
 */
export function buildFindingRender(
  finding: Finding,
  points: AuditPoint[],
  overlay: MapOverlay | null,
  selectedId: string | null = null,
  showSummary = false,
): FindingRender {
  const lines: GeoJSON.Feature[] = []
  const out: GeoJSON.Feature[] = []
  const bounds: [number, number][] = []
  // Le résumé est une information de diagnostic : il n'est publié dans les
  // popups qu'en mode debug.
  const summaryRows = showSummary && finding.summary ? [finding.summary] : []
  /** Ancienne route d'un routage appliqué, gris épais sous la trace. */
  let origRoute: GeoJSON.FeatureCollection = {
    type: 'FeatureCollection',
    features: [],
  }

  // ─── Anomalie corrigée : points d'origine en gris ──────────────────
  if (finding.status === 'corrected') {
    const undo = finding.undo
    // Seule une correction par routage porte un tracé et ses extrémités.
    const routeUndo = undo && undo.type === 'route' ? undo : null
    const orig = undo ? undo.origPts : []
    let applied: GeoJSON.FeatureCollection = {
      type: 'FeatureCollection',
      features: [],
    }

    // Tracé de routage appliqué (sous la trace).
    if (finding.correction?.startsWith('route') && routeUndo?.routePts?.length) {
      const coords: [number, number][] = routeUndo.routePts.map((p) => [
        p.lon,
        p.lat,
      ])
      const kind =
        finding.correction === 'route-car' ? 'voiture' : 'vélo de route'
      applied = {
        type: 'FeatureCollection',
        features: [
          lineFeature(coords, {
            popupHtml: popupHtml(finding.label, [
              ...summaryRows,
              `Tracé de routage appliqué (${kind})`,
              `points insérés : <strong>${coords.length}</strong>`,
            ]),
          }),
        ],
      }
      // Le tracé routé peut sortir des points d'origine : il participe au
      // cadrage de l'anomalie sélectionnée.
      bounds.push(...coords)
    }

    // Tracé d'origine (route remplacée, ou points supprimés) : gris épais sous
    // la trace. Il porte le résumé de l'anomalie, comme le trait non corrigé —
    // sans lui, une anomalie corrigée n'aurait plus de trait à cliquer.
    if (undo && orig.length >= 2) {
      origRoute = {
        type: 'FeatureCollection',
        features: [
          lineFeature(
            orig.map((p) => [p.lon, p.lat] as [number, number]),
            {
              popupHtml: popupHtml(finding.label, [
                ...summaryRows,
                "Tracé d'origine (avant correction)",
              ]),
            },
          ),
        ],
      }
    }

    orig.forEach((p, rank) => {
      const coords: [number, number] = [p.lon, p.lat]
      out.push(
        pointFeature(coords, {
          radius: 3.5,
          fill: AUDIT_COLORS.orig,
          stroke: '#ffffff',
          strokeWidth: 1.2,
          popupHtml: popupHtml(finding.label, [
            ...summaryRows,
            `Point d'origine · ex-pt <strong>${(undo?.firstNo ?? 1) + rank}</strong>`,
          ]),
        }),
      )
      bounds.push(coords)
    })

    // Bornes de la correction : extrémités conservées du routage appliqué.
    if (finding.correction?.startsWith('route')) {
      const bounds2: Array<{ pt: { lat: number; lon: number } | undefined; color: string; text: string }> = [
        {
          pt: routeUndo?.startPt,
          color: PIN_COLORS.start,
          text: 'Point Début de la correction (conservé)',
        },
        {
          pt: routeUndo?.endPt,
          color: PIN_COLORS.end,
          text: 'Point Fin de la correction (conservé)',
        },
      ]
      for (const b of bounds2) {
        if (!b.pt) continue
        const coords: [number, number] = [b.pt.lon, b.pt.lat]
        out.push(
          pointFeature(coords, {
            radius: 3.5,
            fill: b.color,
            stroke: '#ffffff',
            strokeWidth: 1.2,
            popupHtml: popupHtml(finding.label, [
              ...summaryRows,
              `${b.text} · lat/lon : <strong>${coordText(b.pt.lat, b.pt.lon)}</strong>`,
            ]),
          }),
        )
        bounds.push(coords)
      }
    }

    return { lines, fpLines: [], points: out, applied, origRoute, bounds }
  }

  const isFp = finding.status === 'fp'
  // Faux positif : halo gris plus large **sous** la trace ; ses points restent
  // gris. Les autres anomalies restent au-dessus, en teal / couleur d'état.
  const col = isFp ? AUDIT_COLORS.fpGrey : AUDIT_COLORS.warn
  const selected = finding.id === selectedId
  const fpLines: GeoJSON.Feature[] = []

  /** Portion poussée dans `fpLines` (halo) ou `lines` (au-dessus). */
  function pushSegment(
    coords: [number, number][],
    normalWidth: number,
    fpWidth: number,
    opacity: number,
    popup: string,
  ): void {
    if (isFp) {
      fpLines.push(
        lineFeature(coords, {
          width: selected ? selectionWidth(fpWidth) : fpWidth,
          popupHtml: popup,
        }),
      )
      return
    }
    lines.push(
      lineFeature(
        coords,
        segmentLineProps(col, normalWidth, selected, opacity, popup),
      ),
    )
  }

  const part0 = finding.parts[0]
  if (!part0) {
    return {
      lines,
      fpLines: [],
      points: out,
      applied: { type: 'FeatureCollection', features: [] },
      origRoute,
      bounds,
    }
  }
  const s = part0.s
  const e = part0.e

  // ─── Boucle giratoire : zone, cœur, points et ancres ───────────────
  if (finding.kind === 'rp') {
    const part1 = finding.parts[1]
    const cs = part1?.s ?? s
    const ce = part1?.e ?? e

    const zone: [number, number][] = []
    for (let i = s; i <= e; i++) zone.push(lngLat(points, i))
    if (zone.length >= 2) {
      pushSegment(
        zone,
        6,
        8,
        0.8,
        popupHtml(finding.label, [
          ...summaryRows,
          `Emprise : <strong>${ptNo(s)} → ${ptNo(e)}</strong>`,
        ]),
      )
    }

    const core: [number, number][] = []
    for (let i = cs; i <= ce; i++) core.push(lngLat(points, i))
    if (core.length >= 2) {
      pushSegment(
        core,
        8,
        10,
        0.95,
        popupHtml(finding.label, [
          part1?.text ?? '',
          `Cœur : <strong>${ptNo(cs)} → ${ptNo(ce)}</strong>`,
        ]),
      )
    }
    bounds.push(...zone)

    const up = overlay?.anchors?.up ?? null
    const dn = overlay?.anchors?.dn ?? null
    for (let i = s; i <= e; i++) {
      const isAnchor = i === up || i === dn
      const coords = lngLat(points, i)
      const lat = points[i]?.lat ?? Number.NaN
      const lon = points[i]?.lon ?? Number.NaN
      const fill = isAnchor
        ? i === up
          ? AUDIT_COLORS.anchorA
          : AUDIT_COLORS.anchorB
        : col

      let html: string
      if (isAnchor) {
        const role =
          i === up
            ? 'ancre de routage amont — début de la zone remplacée par défaut'
            : 'ancre de routage aval — fin de la zone remplacée par défaut'
        html = popupHtml(finding.label, [
          ...summaryRows,
          `${role} · pt <strong>${ptNo(i)}</strong>`,
          `lat/lon : <strong>${coordText(lat, lon)}</strong>`,
        ])
      } else {
        html = popupHtml(finding.label, [
          ...summaryRows,
          `pt <strong>${ptNo(i)}</strong>`,
          `lat/lon : <strong>${coordText(lat, lon)}</strong>`,
        ])
      }

      out.push(
        pointFeature(
          coords,
          {
            radius: isAnchor ? 7 : 2.5,
            fill,
            stroke: '#ffffff',
            strokeWidth: isAnchor ? 2 : 1,
            popupHtml: html,
          },
          i,
        ),
      )
    }
  } else {
    // ─── Aller-retour : emprise et points ────────────────────────────
    const coords: [number, number][] = []
    for (let i = s; i <= e; i++) coords.push(lngLat(points, i))
    if (coords.length >= 2) {
      pushSegment(
        coords,
        8,
        10,
        0.95,
        popupHtml(finding.label, [
          ...summaryRows,
          `Points : <strong>${ptNo(s)} → ${ptNo(e)}</strong>`,
        ]),
      )
    }
    bounds.push(...coords)

    for (let i = s; i <= e; i++) {
      const lat = points[i]?.lat ?? Number.NaN
      const lon = points[i]?.lon ?? Number.NaN
      out.push(
        pointFeature(
          lngLat(points, i),
          {
            radius: 4,
            fill: col,
            stroke: '#ffffff',
            strokeWidth: 1.5,
            popupHtml: popupHtml(finding.label, [
              ...summaryRows,
              `pt <strong>${ptNo(i)}</strong>`,
              `lat/lon : <strong>${coordText(lat, lon)}</strong>`,
            ]),
          },
          i,
        ),
      )
    }
  }

  // ─── Points de contexte sains (jamais sur un faux positif) ─────────
  if (!isFp) {
    for (const side of ['up', 'dn'] as const) {
      const ci = finding.ctx[side]
      if (ci === null || ci === undefined) continue
      const coords = lngLat(points, ci)
      out.push(
        pointFeature(coords, {
          radius: 5,
          fill: AUDIT_COLORS.ctx,
          stroke: '#ffffff',
          strokeWidth: 1.5,
          popupHtml: popupHtml(finding.label, [
            `pt <strong>${ptNo(ci)}</strong> · ${
              side === 'up' ? CTX_TEXT_UP : CTX_TEXT_DN
            } (sain)`,
          ]),
        }),
      )
      bounds.push(coords)
    }
  }

  return { lines, fpLines, points: out, applied: { type: 'FeatureCollection', features: [] }, origRoute, bounds }
}

/**
 * Rendu des segments des éditions manuelles : un trait par segment, coloré
 * selon son profil (voiture, vélo) ou gris pointillé pour un tracé manuel.
 *
 * La géométrie est lue dans la trace de travail entre les deux bornes du
 * segment (indexes retrouvés par identifiants stables) : un segment dont une
 * borne a disparu — correction d'anomalie postérieure — n'est pas dessiné.
 */
export function buildEditRender(
  points: AuditPoint[],
  edits: TraceEdit[],
  selected: SelectedEditSegment | null,
  /**
   * Couleurs imposées par nature d'édition. Utilisées en mode trace
   * alternative : la carte montre la principale en fond et ne peint que les
   * modifications de l'alternative — portions en bleu ciel, déport du départ en
   * vert clair, déport de l'arrivée en rouge clair.
   */
  colorOverride: Partial<Record<TraceEdit['kind'], string>> | null = null,
): GeoJSON.Feature[] {
  const indexById = new Map<number, number>()
  points.forEach((point, index) => indexById.set(point.id, index))

  const lines: GeoJSON.Feature[] = []
  for (const edit of edits) {
    edit.segments.forEach((segment, segmentIndex) => {
      const start = indexById.get(segment.startId)
      const end = indexById.get(segment.endId)
      if (start === undefined || end === undefined || end <= start) return

      const coords: [number, number][] = []
      for (let i = start; i <= end; i++) coords.push(lngLat(points, i))

      const manual = segment.profile === 'manual'
      // La nature de la modification donne la couleur ; le profil ne décide
      // plus que du style (trait pointillé pour un tracé manuel). Les largeurs
      // décroissantes rendent lisibles des tracés superposés : départ (le plus
      // large, dessous), portion, arrivée (le plus fin, dessus).
      const color = colorOverride?.[edit.kind] ?? editKindColor(edit)
      const width = edit.kind === 'start' ? 10 : edit.kind === 'end' ? 6 : 8
      const isSelected =
        selected?.editId === edit.id && selected.segmentIndex === segmentIndex

      lines.push(
        lineFeature(coords, {
          color,
          width,
          casingWidth: width + 4,
          kind: edit.kind,
          dashed: manual,
          selected: isSelected,
          editId: edit.id,
          segmentIndex,
        }),
      )
    })
  }
  return lines
}

/** Couleur d'un segment selon son profil (aperçu d'édition). */
function editProfileColor(profile: EditProfile): string {
  if (profile === 'manual') return AUDIT_COLORS.editManual
  return profile === 'car' ? AUDIT_COLORS.routeCar : AUDIT_COLORS.routeBike
}

/**
 * Couleur d'une édition appliquée, par nature : départ en vert, arrivée en
 * rouge, portion en vert clair, portion supprimée en bleu-gris foncé.
 */
export function editKindColor(edit: TraceEdit): string {
  if (edit.kind === 'start') return '#4CAF50'
  if (edit.kind === 'end') return '#F44336'
  if (edit.insertedIds.length === 0 && edit.undo.origPts.length > 0) {
    return '#455A64'
  }
  return '#8BC34A'
}

/**
 * Rendu du chemin en cours d'édition : un trait par segment, profil et
 * géométrie calculée, plus le tracé gris de la portion qui sera remplacée.
 *
 * Le chemin est décrit dans l'ordre des nœuds ; les géométries internes sont
 * facultatives (absentes tant que le calcul n'a pas abouti, vides en manuel).
 */
export function buildEditorRender(
  nodes: EditNode[],
  profiles: EditProfile[],
  coords: LatLon[][],
  replaced: LatLon[],
): GeoJSON.Feature[] {
  const lines: GeoJSON.Feature[] = []

  for (let i = 0; i < profiles.length; i++) {
    const from = nodes[i]
    const to = nodes[i + 1]
    if (!from || !to) continue
    const geometry: [number, number][] = [[from.lon, from.lat]]
    for (const coord of coords[i] ?? []) geometry.push([coord.lon, coord.lat])
    geometry.push([to.lon, to.lat])
    lines.push(
      lineFeature(geometry, {
        color: editProfileColor(profiles[i]),
        width: 6,
        dashed: profiles[i] === 'manual',
        selected: false,
      }),
    )
  }

  if (replaced.length >= 2) {
    lines.push(
      lineFeature(
        replaced.map((coord) => [coord.lon, coord.lat] as [number, number]),
        { color: AUDIT_COLORS.editManual, width: 8, dashed: true, selected: false },
      ),
    )
  }

  return lines
}
