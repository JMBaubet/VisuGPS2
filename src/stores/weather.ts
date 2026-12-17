/**
 * Store Pinia du module météo.
 *
 * Il orchestre les commandes Tauri et porte la sélection de vue (source, jour,
 * groupe). Les dates, les groupes et les calculs de profil restent côté Rust ;
 * ce store ne contient que l'état nécessaire à l'interface.
 */

import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import type { TraceVariant } from './traces'
import {
  browserTimeZone,
  localDateString,
  weatherDateRange,
} from '../utils/weatherDates'

/** Groupe de préparation, miroir de `WeatherGroup` côté Rust. */
export interface WeatherGroup {
  id: number
  captain: string
  departure: string
  speedKmh: number
  variant: TraceVariant
}

/** Résumé d'une source-date, sans les tableaux météo. */
export interface WeatherSourceSummary {
  fetchedAt: string
  timezone: string
  utcOffsetSeconds: number
  model: string
  sampleCount: number
}

/** Résumé d'une journée pour les deux sources. */
export interface WeatherDaySummary {
  date: string
  main: WeatherSourceSummary | null
  alternative: WeatherSourceSummary | null
}

/** Réponse de `weather_load`, `weather_save_groups` et `weather_fetch_day`. */
export interface WeatherDocumentView {
  version: number
  traceId: string
  groups: WeatherGroup[]
  days: WeatherDaySummary[]
}

/** Point du profil de passage, miroir de `WeatherProfilePoint`. */
export interface WeatherProfilePoint {
  distanceM: number
  elapsedSeconds: number
  passageLocal: string
  passageUtcMs: number
  marker: boolean
  summit: boolean
  elevationM: number | null
  temperatureC: number | null
  windKmh: number | null
  windGustKmh: number | null
  windDirectionDeg: number | null
  precipitationMm: number | null
  cloudCoverPct: number | null
  weatherCode: number | null
}

/** Point du relief altimétrique natif, exprimé sur la distance du profil. */
export interface WeatherElevationPoint {
  distanceM: number
  elevationM: number
}

/** Profil complet d'un groupe pour la date sélectionnée. */
export interface WeatherProfile {
  traceId: string
  groupId: number
  date: string
  variant: TraceVariant
  departureLocal: string
  timezone: string
  utcOffsetSeconds: number
  departureUtcMs: number
  totalDistanceM: number
  points: WeatherProfilePoint[]
  /** Relief lissé de `altimetrie.json`, à sa résolution native. */
  elevationProfile: WeatherElevationPoint[]
}

function messageOf(error: unknown): string {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return 'Erreur météo inconnue.'
}

export const useWeatherStore = defineStore('weather', () => {
  // ─── State ──────────────────────────────────────────────────────────
  const traceId = ref<string | null>(null)
  const groups = ref<WeatherGroup[]>([])
  const captains = ref<string[]>([])
  const days = ref<WeatherDaySummary[]>([])
  const alternativeAvailable = ref(false)
  const activeSource = ref<TraceVariant>('main')
  const selectedDay = ref<string>(localDateString(new Date()))
  const selectedGroupId = ref<number | null>(null)
  const loading = ref(false)
  const fetching = ref(false)
  const saving = ref(false)
  const captainsSaving = ref(false)
  const error = ref<string | null>(null)
  const captainsError = ref<string | null>(null)
  const profiles = ref<Record<number, WeatherProfile>>({})
  const profileErrors = ref<Record<number, string>>({})
  const profileLoading = ref<number[]>([])
  const profileEpoch = ref(0)

  // ─── Getters ────────────────────────────────────────────────────────
  const orderedGroups = computed(() =>
    [...groups.value].sort((first, second) => first.id - second.id),
  )

  const groupCount = computed(() => groups.value.length)

  const selectedGroup = computed(
    () => groups.value.find(group => group.id === selectedGroupId.value) ?? null,
  )

  const selectedGroupLabel = computed(() => {
    const group = selectedGroup.value
    return group ? `G${group.id} · ${group.captain}` : ''
  })

  const selectedDaySummary = computed(
    () => days.value.find(day => day.date === selectedDay.value) ?? null,
  )

  const selectedSourceSummary = computed<WeatherSourceSummary | null>(
    () => selectedDaySummary.value?.[activeSource.value] ?? null,
  )

  const selectedDayHasData = computed(() => selectedSourceSummary.value !== null)

  const selectedProfile = computed<WeatherProfile | null>(() =>
    selectedGroupId.value === null
      ? null
      : profiles.value[selectedGroupId.value] ?? null,
  )

  const selectedProfileLoading = computed(
    () =>
      selectedGroupId.value !== null &&
      profileLoading.value.includes(selectedGroupId.value),
  )

  const selectedProfileError = computed<string | null>(() =>
    selectedGroupId.value === null
      ? null
      : profileErrors.value[selectedGroupId.value] ?? null,
  )

  // ─── Fonctions ──────────────────────────────────────────────────────
  function isUsableGroup(group: WeatherGroup): boolean {
    return group.variant === 'main' || alternativeAvailable.value
  }

  function summaryFor(
    date: string,
    source: TraceVariant = activeSource.value,
  ): WeatherSourceSummary | null {
    return days.value.find(day => day.date === date)?.[source] ?? null
  }

  function hasData(
    date: string,
    source: TraceVariant = activeSource.value,
  ): boolean {
    return summaryFor(date, source) !== null
  }

  function applyDocument(document: WeatherDocumentView): void {
    groups.value = document.groups
    days.value = document.days
  }

  async function loadCaptains(): Promise<void> {
    if (!traceId.value) {
      captains.value = []
      return
    }
    try {
      captains.value = await invoke<string[]>('weather_captains_load', {
        traceId: traceId.value,
      })
    } catch (cause) {
      captains.value = []
      console.error('Chargement des capitaines impossible :', cause)
    }
  }

  function invalidateProfiles(): void {
    profileEpoch.value += 1
    profiles.value = {}
    profileErrors.value = {}
    profileLoading.value = []
  }

  async function ensureProfile(
    groupId: number,
    force = false,
  ): Promise<WeatherProfile | null> {
    if (!traceId.value) return null
    const group = groups.value.find(candidate => candidate.id === groupId)
    if (!group || !hasData(selectedDay.value, group.variant)) return null
    if (!force && profiles.value[groupId]) return profiles.value[groupId]
    if (profileLoading.value.includes(groupId)) return null

    const epoch = profileEpoch.value
    profileLoading.value = [...profileLoading.value, groupId]
    if (profileErrors.value[groupId]) {
      const { [groupId]: _discarded, ...rest } = profileErrors.value
      profileErrors.value = rest
    }
    try {
      const profile = await invoke<WeatherProfile>('weather_profile', {
        traceId: traceId.value,
        date: selectedDay.value,
        groupId,
      })
      if (epoch !== profileEpoch.value) return null
      profiles.value = { ...profiles.value, [groupId]: profile }
      return profile
    } catch (cause) {
      if (epoch === profileEpoch.value) {
        profileErrors.value = {
          ...profileErrors.value,
          [groupId]: messageOf(cause),
        }
      }
      return null
    } finally {
      if (epoch === profileEpoch.value) {
        profileLoading.value = profileLoading.value.filter(
          id => id !== groupId,
        )
      }
    }
  }

  function ensureSelectedProfile(): void {
    const group = selectedGroup.value
    if (!group) return
    if (!hasData(selectedDay.value, group.variant)) return
    void ensureProfile(group.id)
  }

  function firstDayWithData(source: TraceVariant): string {
    const today = localDateString(new Date())
    const range = weatherDateRange(new Date(), 15)
    if (hasData(today, source)) return today
    return range.find(date => hasData(date, source)) ?? today
  }

  function initializeSelection(): void {
    const usable = orderedGroups.value.filter(isUsableGroup)
    if (usable.length > 0) {
      selectedGroupId.value = usable[0].id
      activeSource.value = usable[0].variant
    } else {
      selectedGroupId.value = null
      activeSource.value = 'main'
    }
    selectedDay.value = firstDayWithData(activeSource.value)
    invalidateProfiles()
    ensureSelectedProfile()
  }

  function reconcileGroupSelection(): void {
    const current = groups.value.find(group => group.id === selectedGroupId.value)
    if (current && isUsableGroup(current)) {
      activeSource.value = current.variant
      return
    }
    const fallback = orderedGroups.value.find(
      group => group.variant === activeSource.value && isUsableGroup(group),
    )
    selectedGroupId.value = fallback?.id ?? null
  }

  // ─── Actions ────────────────────────────────────────────────────────
  async function initialize(
    traceIdValue: string,
    hasAlternative: boolean,
  ): Promise<boolean> {
    traceId.value = traceIdValue
    alternativeAvailable.value = hasAlternative
    groups.value = []
    captains.value = []
    days.value = []
    selectedGroupId.value = null
    activeSource.value = 'main'
    selectedDay.value = localDateString(new Date())
    error.value = null
    loading.value = true
    try {
      const document = await invoke<WeatherDocumentView>('weather_load', {
        traceId: traceIdValue,
      })
      applyDocument(document)
      await loadCaptains()
      initializeSelection()
      return true
    } catch (cause) {
      error.value = messageOf(cause)
      return false
    } finally {
      loading.value = false
    }
  }

  function setSource(source: TraceVariant): void {
    if (source === 'alternative' && !alternativeAvailable.value) return
    activeSource.value = source
    if (selectedGroup.value && selectedGroup.value.variant !== source) {
      const fallback = orderedGroups.value.find(
        group => group.variant === source && isUsableGroup(group),
      )
      selectedGroupId.value = fallback?.id ?? null
    } else if (!selectedGroup.value) {
      const fallback = orderedGroups.value.find(
        group => group.variant === source && isUsableGroup(group),
      )
      selectedGroupId.value = fallback?.id ?? null
    }
    ensureSelectedProfile()
  }

  function selectGroup(groupId: number | null): void {
    if (groupId === null) {
      selectedGroupId.value = null
      return
    }
    const group = groups.value.find(candidate => candidate.id === groupId)
    if (!group || !isUsableGroup(group)) return
    selectedGroupId.value = group.id
    activeSource.value = group.variant
    ensureSelectedProfile()
  }

  function selectDay(date: string): void {
    if (date === selectedDay.value) return
    selectedDay.value = date
    invalidateProfiles()
    ensureSelectedProfile()
  }

  async function fetchDay(): Promise<boolean> {
    if (!traceId.value) return false
    fetching.value = true
    error.value = null
    try {
      const document = await invoke<WeatherDocumentView>('weather_fetch_day', {
        traceId: traceId.value,
        variant: activeSource.value,
        date: selectedDay.value,
        timezone: browserTimeZone(),
      })
      applyDocument(document)
      reconcileGroupSelection()
      invalidateProfiles()
      ensureSelectedProfile()
      return true
    } catch (cause) {
      error.value = messageOf(cause)
      return false
    } finally {
      fetching.value = false
    }
  }

  async function saveGroups(nextGroups: WeatherGroup[]): Promise<boolean> {
    if (!traceId.value) return false
    saving.value = true
    error.value = null
    try {
      const document = await invoke<WeatherDocumentView>('weather_save_groups', {
        traceId: traceId.value,
        groups: nextGroups,
      })
      applyDocument(document)
      reconcileGroupSelection()
      invalidateProfiles()
      ensureSelectedProfile()
      return true
    } catch (cause) {
      error.value = messageOf(cause)
      return false
    } finally {
      saving.value = false
    }
  }

  async function saveCaptains(nextCaptains: string[]): Promise<boolean> {
    if (!traceId.value) return false
    captainsSaving.value = true
    captainsError.value = null
    try {
      captains.value = await invoke<string[]>('weather_captains_save', {
        traceId: traceId.value,
        captains: nextCaptains,
      })
      return true
    } catch (cause) {
      captainsError.value = messageOf(cause)
      return false
    } finally {
      captainsSaving.value = false
    }
  }

  function clearCaptainsError(): void {
    captainsError.value = null
  }

  function clearError(): void {
    error.value = null
  }

  return {
    // State
    traceId,
    groups,
    captains,
    days,
    alternativeAvailable,
    activeSource,
    selectedDay,
    selectedGroupId,
    loading,
    fetching,
    saving,
    captainsSaving,
    error,
    captainsError,
    profiles,
    profileErrors,
    profileLoading,
    // Getters
    orderedGroups,
    groupCount,
    selectedGroup,
    selectedGroupLabel,
    selectedDaySummary,
    selectedSourceSummary,
    selectedDayHasData,
    selectedProfile,
    selectedProfileLoading,
    selectedProfileError,
    // Actions
    isUsableGroup,
    summaryFor,
    hasData,
    invalidateProfiles,
    ensureProfile,
    ensureSelectedProfile,
    loadCaptains,
    initialize,
    setSource,
    selectGroup,
    selectDay,
    fetchDay,
    saveGroups,
    saveCaptains,
    clearCaptainsError,
    clearError,
  }
})
