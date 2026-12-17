/**
 * Horloge partagée des indicateurs de fraîcheur.
 *
 * Un seul intervalle d'une minute est actif tant qu'au moins une carte ou la
 * vue météo l'utilise. La couleur des icônes change ainsi sans rechargement.
 */
import { onMounted, onUnmounted, ref } from 'vue'

const now = ref(Date.now())
let consumers = 0
let timer: ReturnType<typeof setInterval> | null = null

export function useWeatherClock() {
  onMounted(() => {
    consumers += 1
    if (timer === null) {
      now.value = Date.now()
      timer = setInterval(() => {
        now.value = Date.now()
      }, 60_000)
    }
  })

  onUnmounted(() => {
    consumers = Math.max(0, consumers - 1)
    if (consumers === 0 && timer !== null) {
      clearInterval(timer)
      timer = null
    }
  })

  return now
}
