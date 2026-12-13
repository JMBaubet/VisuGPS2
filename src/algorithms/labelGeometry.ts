/**
 * Géométrie d'ancrage des **étiquettes SVG** sur la carte.
 *
 * Conformément au PRD d'intégration Mapbox, la **pointe** de la bulle doit
 * coïncider exactement avec la coordonnée GPS, quel que soit le zoom de rendu.
 * On obtient cela en :
 *   1. lisant la géométrie du SVG (`viewBox`, largeur) et la position
 *      horizontale de la pointe (centre de l'ellipse d'ombre de contact,
 *      toujours centrée sous la pointe dans le PRD) ;
 *   2. calculant un offset `[offsetX, offsetY]` pour un marker ancré
 *      `bottom` ;
 *   3. redimensionnant le SVG par ses attributs `width`/`height` (jamais un
 *      `transform: scale`, qui pixelliserait le rendu).
 *
 * Ce module est pur : il ne manipule que des chaînes (parsing via `DOMParser`)
 * et des nombres, sans dépendance Vue/Vuetify/Mapbox.
 */

/** Orientation de la queue de la bulle. */
export type LabelOrientation = 'center' | 'left' | 'right'

/** Position verticale de la pointe dans le `viewBox` (PRD). */
export const LABEL_TIP_Y = 58

/** Géométrie extraite du SVG d'une étiquette. */
export interface LabelGeometry {
  /** Origine horizontale du `viewBox`. */
  vbX: number
  /** Largeur du `viewBox`. */
  vbW: number
  /** Hauteur du `viewBox` (70 px pour les étiquettes PRD). */
  height: number
  /** Largeur naturelle du SVG (`width` de la racine, ou `vbW`). */
  width: number
  /** Position horizontale de la pointe, dans le repère du `viewBox`. */
  tipInVbX: number
}

/** Parse une longueur SVG simple (`109`, `109px`), `null` sinon. */
function parseLength(value: string | null): number | null {
  if (!value) return null
  const match = value.trim().match(/^(-?\d+(?:\.\d+)?)(?:px)?$/)
  if (!match) return null
  const parsed = Number(match[1])
  return Number.isFinite(parsed) ? parsed : null
}

/** Parse un `viewBox` `minX minY width height`, `null` si invalide. */
function parseViewBox(value: string | null): [number, number, number, number] | null {
  if (!value) return null
  const parts = value
    .trim()
    .split(/[\s,]+/)
    .map(Number)
  if (parts.length !== 4 || parts.some(part => !Number.isFinite(part))) return null
  const [minX, minY, width, height] = parts
  if (width <= 0 || height <= 0) return null
  return [minX, minY, width, height]
}

/**
 * Position de la pointe quand l'ellipse d'ombre est absente : formule du PRD
 * par orientation (approximation de la largeur du panneau).
 */
function fallbackTipInVbX(
  orientation: LabelOrientation,
  vbW: number,
): number {
  if (orientation === 'center') return vbW / 2
  // Variantes obliques : total = max(150, W + 30). Pour un SVG sans ellipse,
  // on approxime W depuis la largeur du viewBox (cas historique W = 120).
  const total = vbW
  const panelWidth = total > 150 ? total - 30 : 120
  return orientation === 'left'
    ? (total - panelWidth) / 2 - 10
    : (total - panelWidth) / 2 + panelWidth + 10
}

/**
 * Extrait la géométrie d'ancrage d'un SVG d'étiquette.
 *
 * La pointe est lue sur l'ellipse d'ombre de contact (`cx`), centrée sous la
 * pointe par le PRD. En son absence, la formule par orientation est appliquée.
 *
 * @returns La géométrie, ou `null` si le SVG est illisible ou sans `viewBox`.
 */
export function parseLabelGeometry(
  svg: string,
  orientation: LabelOrientation,
): LabelGeometry | null {
  if (typeof DOMParser === 'undefined') return null
  const doc = new DOMParser().parseFromString(svg, 'image/svg+xml')
  const root = doc.documentElement
  if (!root || root.nodeName.toLowerCase() !== 'svg') return null

  const viewBox = parseViewBox(root.getAttribute('viewBox'))
  if (!viewBox) return null
  const [vbX, , vbW, height] = viewBox

  const width = parseLength(root.getAttribute('width')) ?? vbW

  const ellipse = root.querySelector('ellipse')
  const ellipseCx = ellipse ? parseLength(ellipse.getAttribute('cx')) : null
  const tipInVbX =
    ellipseCx !== null ? ellipseCx - vbX : fallbackTipInVbX(orientation, vbW)

  return { vbX, vbW, height, width, tipInVbX }
}

/** Facteur d'échelle d'un zoom exprimé en pourcentage. */
export function labelScale(zoomPct: number): number {
  return zoomPct / 100
}

/**
 * Offset du marker (pixels) pour ancrer la pointe sur la coordonnée.
 *
 * `offsetX` compense l'écart entre le centre du SVG et la pointe ;
 * `offsetY` compense le bas du SVG (`height`) et la pointe (`TIP_Y`).
 */
export function labelMarkerOffset(
  geometry: LabelGeometry,
  zoomPct: number,
): [number, number] {
  const scale = labelScale(zoomPct)
  return [
    (geometry.vbW / 2 - geometry.tipInVbX) * scale,
    (geometry.height - LABEL_TIP_Y) * scale,
  ]
}

/** Taille rendue du SVG, redimensionné vectoriellement par `width`/`height`. */
export function labelRenderedSize(
  geometry: LabelGeometry,
  zoomPct: number,
): { width: number; height: number } {
  const scale = labelScale(zoomPct)
  return { width: geometry.width * scale, height: geometry.height * scale }
}

/**
 * Couleur principale de l'étiquette, lue sur le **dégradé de la bulle**
 * (stop à 45 % du PRD, sinon le stop du milieu). Sert à colorer le rectangle
 * de la timeline à la couleur de l'étiquette.
 *
 * @returns La couleur (`#RRGGBB`), ou `null` si le SVG n'expose pas de dégradé.
 */
export function extractLabelColor(svg: string): string | null {
  if (typeof DOMParser === 'undefined') return null
  const doc = new DOMParser().parseFromString(svg, 'image/svg+xml')
  const gradient = doc.querySelector('linearGradient')
  if (!gradient) return null
  const stops = Array.from(gradient.querySelectorAll('stop'))
  if (stops.length === 0) return null

  let chosen = stops[Math.min(1, stops.length - 1)]
  for (const stop of stops) {
    const offset = (stop.getAttribute('offset') ?? '').trim()
    if (offset.startsWith('45')) {
      chosen = stop
      break
    }
  }
  const color = chosen.getAttribute('stop-color')?.trim()
  return color ? color : null
}
