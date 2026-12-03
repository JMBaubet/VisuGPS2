/**
 * Pilotage du client Tailscale local.
 *
 * L'application dépend du réseau privé Tailscale pour joindre le serveur
 * `hermes`. Ce store concentre l'orchestration réactive :
 *
 * - vérification de la connexion au lancement (`checkAtStartup`) et proposition
 *   ou démarrage silencieux selon `Hermes.Connexion.demarrageAutomatique` ;
 * - contrôle manuel (`start` / `stop`) depuis la carte « Serveur hermes » ;
 * - sortie de l'application (`guardExit` puis `finishExit`) avec arrêt
 *   silencieux ou proposé selon `Hermes.Connexion.arretAutomatique`.
 *
 * Aucun processus n'est lancé ici : les commandes Rust `tailscale_*` exécutent
 * le CLI. « Connecté » signifie `BackendState = Running` (connecté au tailnet).
 */

import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { useSettingsStore } from './settings'
import { useUiStore } from './ui'
import { parseTailscaleError } from '../utils/tailscale'

/** État rendu par la commande `tailscale_status`. */
export interface TailscaleStatus {
  installed: boolean
  running: boolean
  backendState: string
  version: string | null
}

const STARTUP_PARAM = 'Hermes.Connexion.demarrageAutomatique'
const EXIT_PARAM = 'Hermes.Connexion.arretAutomatique'

export const useTailscaleStore = defineStore('tailscale', () => {
  const settingsStore = useSettingsStore()
  const ui = useUiStore()

  // ─── State ─────────────────────────────────────────────────────────

  /** Dernier état connu, `null` avant la première sonde. */
  const status = ref<TailscaleStatus | null>(null)
  const checking = ref(false)
  const busy = ref(false)
  const lastError = ref<string | null>(null)
  /** Modale « Démarrer Tailscale ? » (paramètre de démarrage à `false`). */
  const startPromptOpen = ref(false)
  /** Modale « Arrêter Tailscale avant de quitter ? » (arrêt à `false`). */
  const stopPromptOpen = ref(false)
  /** Modale après un échec d'arrêt pendant la sortie. */
  const exitErrorOpen = ref(false)

  // ─── Getters ───────────────────────────────────────────────────────

  const installed = computed(() => status.value?.installed ?? false)
  const running = computed(() => status.value?.running ?? false)

  /** Libellé de la carte « Serveur hermes ». */
  const stateLabel = computed<string>(() => {
    if (!status.value) return 'Inconnu'
    if (!status.value.installed) return 'Introuvable'
    if (status.value.running) return 'Connecté'
    if (status.value.backendState === 'NeedsLogin') return 'Connexion requise'
    return 'Arrêté'
  })

  /** Couleur du chip d'état : vert connecté, orange arrêté, gris absent. */
  const stateColor = computed<string>(() => {
    if (!status.value || !status.value.installed) return 'grey'
    return status.value.running ? 'green' : 'orange'
  })

  // ─── Actions ───────────────────────────────────────────────────────

  /** Lit un paramètre `bool` ; absent vaut `false` (défauts du schéma). */
  function settingEnabled(path: string): boolean {
    return settingsStore.getParamDef(path)?.value === true
  }

  /** Sonde l'état du client. Rend `null` si la commande échoue. */
  async function refresh(): Promise<TailscaleStatus | null> {
    if (checking.value) return status.value
    checking.value = true
    try {
      const result = await invoke<TailscaleStatus>('tailscale_status')
      status.value = result
      lastError.value = null
      return result
    } catch (error) {
      lastError.value = parseTailscaleError(error).message
      return null
    } finally {
      checking.value = false
    }
  }

  /** Connecte Tailscale (`tailscale up`) ; toaste le résultat. */
  async function start(): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    try {
      status.value = await invoke<TailscaleStatus>('tailscale_start')
      lastError.value = null
      ui.showSuccess('Tailscale est connecté.')
      return true
    } catch (error) {
      const parsed = parseTailscaleError(error)
      lastError.value = parsed.message
      ui.showError(parsed.message)
      return false
    } finally {
      busy.value = false
    }
  }

  /**
   * Déconnecte Tailscale (`tailscale down`).
   *
   * @param silent - Ne pas afficher de toast (sortie de l'application).
   */
  async function stop(silent = false): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    try {
      status.value = await invoke<TailscaleStatus>('tailscale_stop')
      lastError.value = null
      if (!silent) ui.showSuccess('Tailscale est déconnecté.')
      return true
    } catch (error) {
      const parsed = parseTailscaleError(error)
      lastError.value = parsed.message
      if (!silent) ui.showError(parsed.message)
      return false
    } finally {
      busy.value = false
    }
  }

  /**
   * Vérification du lancement : CLI absent → avertissement ; non connecté →
   * démarrage silencieux (paramètre activé) ou proposition (paramètre à `false`).
   */
  async function checkAtStartup(): Promise<void> {
    const current = await refresh()
    if (!current) return
    if (!current.installed) {
      ui.showWarning(
        'Tailscale est introuvable sur ce poste : le serveur hermes ne sera pas joignable.',
      )
      return
    }
    if (current.running) return
    if (settingEnabled(STARTUP_PARAM)) {
      await start()
    } else {
      startPromptOpen.value = true
    }
  }

  /** Démarre Tailscale depuis la modale de lancement. */
  async function confirmStart(): Promise<void> {
    startPromptOpen.value = false
    await start()
  }

  function dismissStart(): void {
    startPromptOpen.value = false
  }

  /**
   * Prépare la sortie de l'application.
   *
   * Rend `true` quand la confirmation générique de quitter doit s'afficher.
   * Quand Tailscale est connecté et que l'arrêt automatique est désactivé, la
   * modale d'arrêt est ouverte à sa place (`false`).
   */
  async function guardExit(): Promise<boolean> {
    const current = await refresh()
    if (!current || !current.installed || !current.running) return true
    if (settingEnabled(EXIT_PARAM)) return true
    stopPromptOpen.value = true
    return false
  }

  /** Sortie confirmée : arrêt silencieux éventuel, puis fermeture. */
  async function finishExit(): Promise<void> {
    const current = status.value
    if (current?.installed && current.running && settingEnabled(EXIT_PARAM)) {
      const ok = await stop(true)
      if (!ok) {
        exitErrorOpen.value = true
        return
      }
    }
    await exitNow()
  }

  /** « Arrêter et quitter » depuis la modale d'arrêt. */
  async function confirmStopAndExit(): Promise<void> {
    const ok = await stop(true)
    stopPromptOpen.value = false
    if (!ok) {
      exitErrorOpen.value = true
      return
    }
    await exitNow()
  }

  /** « Quitter sans arrêter » depuis la modale d'arrêt. */
  async function exitWithoutStopping(): Promise<void> {
    stopPromptOpen.value = false
    await exitNow()
  }

  /** « Annuler » depuis la modale d'arrêt : la vue reste ouverte. */
  function cancelExit(): void {
    stopPromptOpen.value = false
  }

  /** « Quitter quand même » après un échec d'arrêt. */
  async function exitAnyway(): Promise<void> {
    exitErrorOpen.value = false
    await exitNow()
  }

  /** « Rester » après un échec d'arrêt. */
  function stayOnExitError(): void {
    exitErrorOpen.value = false
  }

  async function exitNow(): Promise<void> {
    try {
      await invoke('exit_app')
    } catch (error) {
      lastError.value = parseTailscaleError(error).message
    }
  }

  return {
    // State
    status,
    checking,
    busy,
    lastError,
    startPromptOpen,
    stopPromptOpen,
    exitErrorOpen,
    // Getters
    installed,
    running,
    stateLabel,
    stateColor,
    // Actions
    refresh,
    start,
    stop,
    checkAtStartup,
    confirmStart,
    dismissStart,
    guardExit,
    finishExit,
    confirmStopAndExit,
    exitWithoutStopping,
    cancelExit,
    exitAnyway,
    stayOnExitError,
  }
})
