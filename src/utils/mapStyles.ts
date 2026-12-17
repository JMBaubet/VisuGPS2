// Catalogue des styles de carte partagé par les vues Audit, Multiride,
// Altimétrie et Météo.
//
// La valeur persistée par les réglages `Carte.Style.<vue>.style` est
// l'**identifiant court** (`outdoors`, `satellite`…) et non l'URL Mapbox : il
// est stable, lisible dans le fichier de configuration, et le libellé affiché
// peut changer sans invalider les réglages existants. `styleUrlFor` fait la
// traduction au moment de créer la carte ou de changer son style.

/** Une entrée du catalogue : identifiant persisté, libellé et URL Mapbox. */
export interface MapStyleOption {
  /** Identifiant persisté (valeur du paramètre `list`). */
  id: string
  /** Libellé affiché dans le widget et le drawer. */
  label: string
  /** URL du style pour `mapboxgl.Map` et `map.setStyle`. */
  url: string
}

/** Style de repli : réglage absent ou identifiant inconnu. */
const FALLBACK_STYLE: MapStyleOption = {
  id: 'outdoors',
  label: 'Extérieur',
  url: 'mapbox://styles/mapbox/outdoors-v12',
}

/**
 * Styles proposés par le widget de la carte.
 *
 * `satellite` pointe sur le style Standard satellite, celui de l'édition
 * caméra : il porte le relief 3D sans configuration supplémentaire.
 */
export const MAP_STYLE_OPTIONS: readonly MapStyleOption[] = [
  FALLBACK_STYLE,
  { id: 'streets', label: 'Rues', url: 'mapbox://styles/mapbox/streets-v12' },
  {
    id: 'satellite',
    label: 'Satellite',
    url: 'mapbox://styles/mapbox/standard-satellite',
  },
  { id: 'standard', label: 'Standard', url: 'mapbox://styles/mapbox/standard' },
  { id: 'light', label: 'Clair', url: 'mapbox://styles/mapbox/light-v11' },
  { id: 'dark', label: 'Sombre', url: 'mapbox://styles/mapbox/dark-v11' },
]

/** Identifiants du catalogue, dans l'ordre d'affichage (valeurs `choices`). */
export const MAP_STYLE_IDS: readonly string[] = MAP_STYLE_OPTIONS.map(
  option => option.id,
)

/** Identifiant du style de repli. */
export const DEFAULT_MAP_STYLE_ID: string = FALLBACK_STYLE.id

/** URL Mapbox d'un identifiant de style (repli sur le style par défaut). */
export function styleUrlFor(id: string | null | undefined): string {
  return (MAP_STYLE_OPTIONS.find(option => option.id === id) ?? FALLBACK_STYLE)
    .url
}

/** Libellé d'un identifiant de style (repli sur le style par défaut). */
export function styleLabelFor(id: string | null | undefined): string {
  return (MAP_STYLE_OPTIONS.find(option => option.id === id) ?? FALLBACK_STYLE)
    .label
}
