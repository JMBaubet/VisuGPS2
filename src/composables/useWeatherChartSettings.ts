/**
 * Réglages de visualisation des courbes météo.
 *
 * Lit les paramètres `Weather.Visualisation.*` et retourne un objet réactif
 * prêt pour les graphiques. Les valeurs de liste sont validées ici afin qu'un
 * réglage inconnu retombe sur le comportement par défaut.
 */
import { computed } from 'vue'
import { useSettingsStore } from '../stores/settings'
import type {
  GustLineStyle,
  WeatherAxisScaleMode,
  WeatherChartSettings,
  WeatherSeriesAxis,
  WeatherXAxisMode,
} from '../utils/weatherChart'
import { GUST_LINE_STYLES } from '../utils/weatherChart'

const DEFAULT_KM_PER_PIXEL = 0.0625
const MIN_KM_PER_PIXEL = 0.025
const MAX_KM_PER_PIXEL = 0.0875
const KM_PER_PIXEL_STEP = 0.00625

const FALLBACK_TEMPERATURE_COLORS = [
  '#3F51B5FF',
  '#2196F3FF',
  '#009688FF',
  '#4CAF50FF',
  '#FFEB3BFF',
  '#FFC107FF',
  '#FF9800FF',
  '#FF5722FF',
]

const FALLBACK_WIND_COLORS = [
  '#81C784FF',
  '#9CCC65FF',
  '#D4E157FF',
  '#FFEE58FF',
  '#FFCA28FF',
  '#FFA726FF',
  '#FF7043FF',
  '#EF5350FF',
  '#AB47BCFF',
]

export function useWeatherChartSettings() {
  const settingsStore = useSettingsStore()

  function valueOf(path: string, fallback: unknown): unknown {
    return settingsStore.getParamDef(path)?.value ?? fallback
  }

  function stringValue(path: string, fallback: string): string {
    const value = valueOf(path, fallback)
    return typeof value === 'string' ? value : fallback
  }

  function numberValue(path: string, fallback: number): number {
    const value = valueOf(path, fallback)
    return typeof value === 'number' && Number.isFinite(value) ? value : fallback
  }

  function colorList(paths: string[], fallback: string[]): string[] {
    return paths.map((path, index) =>
      stringValue(path, fallback[index] ?? fallback[0] ?? '#FF0000FF'),
    )
  }

  function axis(
    group: 'Temperature' | 'Vent' | 'Precipitations',
    defaults: { min: number; max: number },
  ): WeatherSeriesAxis {
    const prefix = `Weather.Visualisation.Echelles.${group}`
    const rawScale = stringValue(`${prefix}.echelle`, 'auto')
    const scale: WeatherAxisScaleMode =
      rawScale === 'manuel' ? 'manuel' : 'auto'
    return {
      scale,
      min: numberValue(`${prefix}.min`, defaults.min),
      max: numberValue(`${prefix}.max`, defaults.max),
    }
  }

  const settings = computed<WeatherChartSettings>(() => {
    const rawMode = stringValue(
      'Weather.Visualisation.Axe.axeAbscisses',
      'distance',
    )
    const xMode: WeatherXAxisMode =
      rawMode === 'temps' || rawMode === 'distanceTemps'
        ? rawMode
        : 'distance'
    const rawGustLineStyle = stringValue(
      'Weather.Visualisation.Rafales.typeTrait',
      'tirets',
    )
    const gustLineStyle: GustLineStyle = (
      GUST_LINE_STYLES as readonly string[]
    ).includes(rawGustLineStyle)
      ? (rawGustLineStyle as GustLineStyle)
      : 'tirets'
    const rawKmPerPixel = numberValue(
      'Weather.Visualisation.Axe.kmParPixel',
      DEFAULT_KM_PER_PIXEL,
    )
    const clampedKmPerPixel = Math.min(
      MAX_KM_PER_PIXEL,
      Math.max(MIN_KM_PER_PIXEL, rawKmPerPixel),
    )
    const kmPerPixel = Number(
      (
        MIN_KM_PER_PIXEL +
        Math.round(
          (clampedKmPerPixel - MIN_KM_PER_PIXEL) / KM_PER_PIXEL_STEP,
        ) *
          KM_PER_PIXEL_STEP
      ).toFixed(5),
    )
    const wind = axis('Vent', { min: 0, max: 80 })
    const rawElevationScale = stringValue(
      'Weather.Visualisation.CouleursProfil.echelleVerticale',
      'auto',
    )
    return {
      xMode,
      kmPerPixel,
      axes: {
        temperature: axis('Temperature', {
          min: -10,
          max: 40,
        }),
        wind,
        gust: wind,
        precipitation: axis('Precipitations', {
          min: 0,
          max: 10,
        }),
      },
      precipitationColor: stringValue(
        'Weather.Visualisation.CouleursPrecipitations.couleur',
        '#4FC3F7FF',
      ),
      precipitationOpacity: Math.min(
        1,
        Math.max(
          0,
          numberValue(
            'Weather.Visualisation.CouleursPrecipitations.opacite',
            0.35,
          ),
        ),
      ),
      gustOpacity: Math.min(
        1,
        Math.max(
          0,
          numberValue('Weather.Visualisation.Rafales.opacite', 1),
        ),
      ),
      gustLineStyle,
      temperatureColors: colorList(
        [
          'Weather.Visualisation.CouleursTemperature.jusqua5',
          'Weather.Visualisation.CouleursTemperature.jusqua10',
          'Weather.Visualisation.CouleursTemperature.jusqua15',
          'Weather.Visualisation.CouleursTemperature.jusqua20',
          'Weather.Visualisation.CouleursTemperature.jusqua25',
          'Weather.Visualisation.CouleursTemperature.jusqua30',
          'Weather.Visualisation.CouleursTemperature.jusqua35',
          'Weather.Visualisation.CouleursTemperature.jusqua40',
        ],
        FALLBACK_TEMPERATURE_COLORS,
      ),
      windColors: colorList(
        [
          'Weather.Visualisation.CouleursVent.vent0a10',
          'Weather.Visualisation.CouleursVent.vent10a20',
          'Weather.Visualisation.CouleursVent.vent20a30',
          'Weather.Visualisation.CouleursVent.vent30a40',
          'Weather.Visualisation.CouleursVent.vent40a50',
          'Weather.Visualisation.CouleursVent.vent50a60',
          'Weather.Visualisation.CouleursVent.vent60a70',
          'Weather.Visualisation.CouleursVent.vent70a80',
          'Weather.Visualisation.CouleursVent.vent80Plus',
        ],
        FALLBACK_WIND_COLORS,
      ),
      elevationColor: stringValue(
        'Weather.Visualisation.CouleursProfil.fondAltimetrie',
        '#607D8B40',
      ),
      elevationScale:
        rawElevationScale === 'manuel' ? 'manuel' : 'auto',
      elevationMin: numberValue(
        'Weather.Visualisation.CouleursProfil.altitudeMin',
        0,
      ),
      elevationMax: numberValue(
        'Weather.Visualisation.CouleursProfil.altitudeMax',
        3000,
      ),
    }
  })

  return { settings }
}
