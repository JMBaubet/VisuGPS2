/**
 * Pins de borne des cartes — repère commun des vues Altimétrie, Multiride et
 * Audit.
 *
 * Un pin est la goutte dessinée par la vue Altimétrie pour les portails de
 * tunnel et les bornes de montée : vert pour le début, rouge pour la fin, avec
 * un liseré blanc et un cœur blanc. Le dessin est produit en 2× (48×60) puis
 * affiché en 24×30 ; la pointe désigne la coordonnée, d'où l'ancrage `bottom`
 * des marqueurs qui l'utilisent.
 *
 * Le module ne dépend pas de Mapbox : il rend un canvas (marqueur DOM) et son
 * `ImageData` (source d'image pour une couche symbole).
 */

/** Couleurs des bornes : début en vert, fin en rouge (Material Design). */
export const PIN_COLORS = {
  start: '#4CAF50',
  end: '#F44336',
  /**
   * Variantes claires : bornes de la trace alternative superposée à la
   * principale, pour distinguer ses extrémités sans les confondre avec celles
   * de la source.
   */
  startLight: '#81C784',
  endLight: '#E57373',
} as const

/** Facteur de résolution du dessin (2× pour les écrans Retina). */
const PIN_PIXEL_RATIO = 2
/** Dimensions du dessin en pixels bitmap. */
const PIN_WIDTH = 48
const PIN_HEIGHT = 60

/**
 * Dessine un pin dans un canvas 2× et le retourne.
 *
 * Même tracé que les portails de tunnel de la vue Altimétrie : goutte pleine,
 * liseré blanc de 4 px et disque blanc au centre. `null` si le contexte 2D
 * manque (environnement sans canvas).
 */
export function createPinCanvas(color: string): HTMLCanvasElement | null {
  const canvas = document.createElement('canvas')
  canvas.width = PIN_WIDTH
  canvas.height = PIN_HEIGHT
  const context = canvas.getContext('2d')
  if (!context) return null

  context.clearRect(0, 0, PIN_WIDTH, PIN_HEIGHT)
  context.beginPath()
  context.moveTo(24, 58)
  context.bezierCurveTo(20, 50, 6, 38, 6, 22)
  context.bezierCurveTo(6, 12, 14, 4, 24, 4)
  context.bezierCurveTo(34, 4, 42, 12, 42, 22)
  context.bezierCurveTo(42, 38, 28, 50, 24, 58)
  context.closePath()
  context.fillStyle = color
  context.fill()
  context.lineWidth = 4
  context.strokeStyle = '#FFFFFF'
  context.stroke()

  context.beginPath()
  context.arc(24, 22, 7, 0, Math.PI * 2)
  context.fillStyle = '#FFFFFF'
  context.fill()

  return canvas
}

/** Image du pin, prête pour `map.addImage` (couche symbole). */
export function createPinImage(color: string): ImageData | null {
  const canvas = createPinCanvas(color)
  return (
    canvas
      ?.getContext('2d')
      ?.getImageData(0, 0, PIN_WIDTH, PIN_HEIGHT) ?? null
  )
}

/**
 * Élément DOM d'un pin, pour un marqueur Mapbox créé avec
 * `{ element, anchor: 'bottom', draggable: true }`.
 */
export function createPinElement(
  color: string,
  title: string,
): HTMLCanvasElement | null {
  const canvas = createPinCanvas(color)
  if (!canvas) return null
  canvas.style.display = 'block'
  canvas.style.width = `${PIN_WIDTH / PIN_PIXEL_RATIO}px`
  canvas.style.height = `${PIN_HEIGHT / PIN_PIXEL_RATIO}px`
  canvas.style.cursor = 'grab'
  canvas.title = title
  return canvas
}
