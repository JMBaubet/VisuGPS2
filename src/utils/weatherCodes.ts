/**
 * Présentation des codes WMO Open-Meteo.
 *
 * Chaque code météo est rattaché à une famille visuelle (icône Material,
 * couleur de bordure, libellé français) utilisée par les marqueurs de carte.
 */

export type WeatherCodeCategory =
  | 'sunny'
  | 'cloudy'
  | 'fog'
  | 'ice'
  | 'snow'
  | 'rain'
  | 'storm'
  | 'unknown'

export interface WeatherCodeDisplay {
  category: WeatherCodeCategory
  icon: string
  color: string
  label: string
}

const UNKNOWN: WeatherCodeDisplay = {
  category: 'unknown',
  icon: 'mdi-help-circle-outline',
  color: '#9E9E9E',
  label: 'État non renseigné',
}

function display(
  category: WeatherCodeCategory,
  icon: string,
  color: string,
  label: string,
): WeatherCodeDisplay {
  return { category, icon, color, label }
}

/** Traduit un code WMO en icône, couleur et libellé. */
export function weatherCodeDisplay(
  code: number | null | undefined,
): WeatherCodeDisplay {
  if (code === null || code === undefined) return UNKNOWN
  if (code === 0) {
    return display('sunny', 'mdi-weather-sunny', '#F9A825', 'Ciel dégagé')
  }
  if (code === 1) {
    return display(
      'sunny',
      'mdi-weather-partly-cloudy',
      '#FBC02D',
      'Éclaircies',
    )
  }
  if (code === 2) {
    return display(
      'cloudy',
      'mdi-weather-partly-cloudy',
      '#78909C',
      'Partiellement nuageux',
    )
  }
  if (code === 3) {
    return display('cloudy', 'mdi-weather-cloudy', '#78909C', 'Couvert')
  }
  if (code === 45) {
    return display('fog', 'mdi-weather-fog', '#90A4AE', 'Brouillard')
  }
  if (code === 48) {
    return display(
      'fog',
      'mdi-weather-fog',
      '#80CBC4',
      'Brouillard givrant',
    )
  }
  if (code === 51 || code === 53 || code === 55) {
    const labels: Record<number, string> = {
      51: 'Bruine faible',
      53: 'Bruine',
      55: 'Bruine forte',
    }
    return display('rain', 'mdi-weather-rainy', '#1E88E5', labels[code])
  }
  if (code === 56 || code === 57) {
    return display(
      'ice',
      'mdi-weather-snowy-rainy',
      '#4FC3F7',
      'Bruine verglaçante',
    )
  }
  if (code === 61 || code === 63 || code === 65) {
    const labels: Record<number, string> = {
      61: 'Pluie faible',
      63: 'Pluie',
      65: 'Pluie forte',
    }
    return display('rain', 'mdi-weather-rainy', '#1E88E5', labels[code])
  }
  if (code === 66 || code === 67) {
    return display(
      'ice',
      'mdi-weather-snowy-rainy',
      '#4FC3F7',
      'Pluie verglaçante',
    )
  }
  if (code === 71 || code === 73 || code === 75) {
    const labels: Record<number, string> = {
      71: 'Neige faible',
      73: 'Neige',
      75: 'Neige forte',
    }
    return display('snow', 'mdi-weather-snowy', '#64B5F6', labels[code])
  }
  if (code === 77) {
    return display('snow', 'mdi-weather-snowy', '#64B5F6', 'Grains de neige')
  }
  if (code === 80 || code === 81 || code === 82) {
    const labels: Record<number, string> = {
      80: 'Averses faibles',
      81: 'Averses',
      82: 'Averses fortes',
    }
    return display(
      'rain',
      code === 82 ? 'mdi-weather-pouring' : 'mdi-weather-rainy',
      '#1E88E5',
      labels[code],
    )
  }
  if (code === 85 || code === 86) {
    return display(
      'snow',
      'mdi-weather-snowy',
      '#64B5F6',
      'Averses de neige',
    )
  }
  if (code === 95 || code === 96 || code === 99) {
    return display(
      'storm',
      'mdi-weather-lightning-rainy',
      '#8E24AA',
      code === 95 ? 'Orage' : 'Orage avec grêle',
    )
  }
  return UNKNOWN
}
