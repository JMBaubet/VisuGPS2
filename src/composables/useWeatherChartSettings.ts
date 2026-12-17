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
  WeatherAxisScaleMode,
  WeatherAxisSide,
  WeatherChartSettings,
  WeatherSeriesAxis,
  WeatherSeriesKey,
  WeatherXAxisMode,
} from '../utils/weatherChart'

const DEFAULT_KM_PER_PIXEL = 0.1

const FALLBACK_TEMPERATURE_COLORS = [
  '#2196F3FF',
  '#4CAF50FF',
  '#FBC02DFF',
  '#FF9800FF',
  '#F44336FF',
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
    key: WeatherSeriesKey,
    defaults: { position: WeatherAxisSide; min: number; max: number },
  ): WeatherSeriesAxis {
    const prefix = `Weather.Visualisation.Echelles.${key}`
    const rawPosition = stringValue(
      `${prefix}Position`,
      defaults.position,
    )
    const position: WeatherAxisSide =
      rawPosition === 'droite' ? 'droite' : 'gauche'
    const rawScale = stringValue(`${prefix}Echelle`, 'auto')
    const scale: WeatherAxisScaleMode =
      rawScale === 'manuel' ? 'manuel' : 'auto'
    return {
      position,
      scale,
      min: numberValue(`${prefix}Min`, defaults.min),
      max: numberValue(`${prefix}Max`, defaults.max),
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
    return {
      xMode,
      kmPerPixel: Math.max(
        0.01,
        numberValue(
          'Weather.Visualisation.Axe.kmParPixel',
          DEFAULT_KM_PER_PIXEL,
        ),
      ),
      axes: {
        temperature: axis('temperature', {
          position: 'gauche',
          min: -10,
          max: 40,
        }),
        wind: axis('wind', { position: 'droite', min: 0, max: 80 }),
        gust: axis('gust', { position: 'droite', min: 0, max: 120 }),
        precipitation: axis('precipitation', {
          position: 'gauche',
          min: 0,
          max: 10,
        }),
      },
      temperatureColors: colorList(
        [
          'Weather.Visualisation.CouleursTemperature.froid',
          'Weather.Visualisation.CouleursTemperature.frais',
          'Weather.Visualisation.CouleursTemperature.doux',
          'Weather.Visualisation.CouleursTemperature.chaud',
          'Weather.Visualisation.CouleursTemperature.tresChaud',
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
    }
  })

  return { settings }
}
