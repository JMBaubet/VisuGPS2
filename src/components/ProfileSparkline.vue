<template>
  <svg
    v-if="polyline"
    class="profile-sparkline"
    :style="{ height: `${height}px` }"
    viewBox="0 0 100 26"
    preserveAspectRatio="none"
    aria-hidden="true"
  >
    <!-- Plages surlignées : une bande, ou un trait pointillé si la plage est
         trop courte pour être lue comme une bande. -->
    <template v-for="(range, index) in bands" :key="index">
      <line
        v-if="range.short"
        :x1="range.mid"
        y1="2"
        :x2="range.mid"
        y2="24"
        :stroke="range.color"
        stroke-width="1"
        stroke-dasharray="2 2"
        vector-effect="non-scaling-stroke"
      />
      <rect
        v-else
        :x="range.x1"
        y="2"
        :width="range.width"
        height="22"
        :fill="range.color"
        :opacity="range.strong ? 0.38 : 0.22"
      />
    </template>

    <polyline
      :points="polyline"
      fill="none"
      stroke="currentColor"
      stroke-width="1.2"
      vector-effect="non-scaling-stroke"
    />
  </svg>
</template>

<script setup lang="ts">
/**
 * Mini-profil altimétrique partagé par les cartes Multiride et Audit.
 *
 * Même cadrage que les sparklines des cartes Altimétrie (viewBox 100×26, trace
 * sous-échantillonnée) : la trace est la courbe, les segments sont des bandes
 * colorées. Une plage plus courte que 2 % de la trace devient un trait
 * pointillé, comme un tunnel court.
 *
 * Présentation seule : aucune donnée métier, aucune dépendance aux stores.
 */
import { computed } from 'vue'
import {
  altitudeBounds,
  downsamplePolyline,
  type ProfilePoint,
  type ProfileRange,
} from '../utils/altitudeProfile'

const props = withDefaults(
  defineProps<{
    /** Trace complète : distance cumulée et altitude. */
    profile: ProfilePoint[]
    /** Plages à surligner, dans leur couleur. */
    ranges?: ProfileRange[]
    /** Longueur totale de la trace (m). */
    totalDistanceM: number
    /** Bornes d'altitude, calculées si absentes. */
    altMin?: number | null
    altMax?: number | null
    /** Hauteur rendue du SVG (px). */
    height?: number
  }>(),
  { ranges: () => [], altMin: null, altMax: null, height: 42 },
)

/** Bornes retenues : props explicites, sinon calcul sur le profil. */
const bounds = computed(() => {
  const derived = altitudeBounds(props.profile)
  return {
    min: props.altMin ?? derived?.min ?? 0,
    max: props.altMax ?? derived?.max ?? 1,
  }
})

const polyline = computed(() =>
  downsamplePolyline(
    props.profile,
    props.totalDistanceM,
    bounds.value.min,
    bounds.value.max,
  ),
)

/** Plages en coordonnées du viewBox, avec le cas « trop courte ». */
const bands = computed(() => {
  const total = props.totalDistanceM > 0 ? props.totalDistanceM : 1
  return props.ranges.map(range => {
    const start = Math.min(range.startM, range.endM)
    const end = Math.max(range.startM, range.endM)
    const x1 = Math.max(0, Math.min(100, (start / total) * 100))
    const x2 = Math.max(0, Math.min(100, (end / total) * 100))
    const width = Math.max(0, x2 - x1)
    return {
      x1,
      width,
      mid: (x1 + x2) / 2,
      short: width < 2,
      color: range.color,
      strong: range.strong === true,
    }
  })
})
</script>

<style scoped>
.profile-sparkline {
  display: block;
  width: 100%;
  height: 42px;
  color: rgba(var(--v-theme-on-surface), 0.72);
}
</style>
