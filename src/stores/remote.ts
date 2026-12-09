/**
 * Store de la télécommande côté desktop.
 *
 * Trois responsabilités :
 *  - interroger l'état du serveur embarqué (`remote_status`) pour l'icône de
 *    la toolbar et le dialogue d'appairage ;
 *  - recevoir les messages montants (`tailremote:message_received`) et les
 *    appliquer au store d'édition (lecture, navigation, keyframes, caméra) ;
 *  - publier un instantané de la vue Édition (`remote_push_event`) à chaque
 *    changement significatif, pour que la page device suive le poste.
 *
 * Le pont n'est installé que dans la fenêtre principale (`main`) : la fenêtre
 * secondaire monte aussi `App.vue` mais ne doit ni piloter ni pousser d'état.
 */

import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useEditionStore } from './edition'
import { useTailscaleStore } from './tailscale'
import { useUiStore } from './ui'
import {
  adjustBearing,
  adjustPitch,
  adjustZoom,
  applyBearing,
  applyPitch,
  applyZoom,
  beginTargetMove,
  endTargetMove,
  moveTarget,
  recenterTarget,
  resetPitch,
  resetZoom,
} from '../composables/editionCameraCommands'

// --- Contrats IPC (miroir des structs Rust) --------------------------------

export interface RemoteDeviceStatus {
  ip: string
  connected: boolean
  lastHeartbeatAgoMs: number | null
}

export interface RemoteStatus {
  running: boolean
  port: number
  serverIp: string | null
  authorizedIps: string[]
  heartbeatIntervalMs: number
  devices: RemoteDeviceStatus[]
  /** Le serveur écoute en TLS. */
  https: boolean
  /** HTTPS demandé dans remote.json. */
  httpsEnabled: boolean
  /** URL réelle (`https://dns:port/` ou `http://ip:port/`). */
  url: string | null
  /** Expiration approximative du certificat (RFC 3339). */
  certExpiresAt: string | null
  /** Dernière erreur d'émission (`REMOTE_TLS_*`). */
  certError: string | null
}

export interface RemoteQrPayload {
  svg: string
  url: string
}

export interface RemotePeer {
  ip: string
  hostname: string
  dnsName: string | null
  os: string | null
  online: boolean
}

export interface RemotePeersPayload {
  selfIp: string | null
  selfHostname: string | null
  /** Nom MagicDNS complet du poste, sans point final. */
  selfDnsName: string | null
  peers: RemotePeer[]
}

export interface RemoteMessage {
  type: string
  key: string
  value: unknown
}

/** Vue desktop transmise au device : accueil, édition ou autre. */
export type RemoteView = 'accueil' | 'editionCamera' | 'other'

export interface RemoteKeyframeSnapshot {
  distanceM: number
  pitch: number
  zoom: number
  bearing: number
  locked: boolean
  inherited: boolean
  isStart: boolean
  canDelete: boolean
}

export interface RemoteEditionSnapshot {
  ready: boolean
  isPlaying: boolean
  accelerated: boolean
  speed: number
  validationMode: boolean
  aspect: '16:9' | '4:3'
  distanceM: number
  totalDistanceM: number
  onKeyframe: boolean
  keyframe: RemoteKeyframeSnapshot | null
  segment: { fromM: number | null; locked: boolean; inherited: boolean }
  canPrevRdv: boolean
  canNextRdv: boolean
  canGoStart: boolean
  canGoEnd: boolean
  defaultPitch: number
  defaultZoom: number
}

export interface RemoteAppSnapshot {
  view: RemoteView
  edition?: RemoteEditionSnapshot
}

/** Tolérance (m) des bornes début/fin, comme `PlaybackControls`. */
const ROLLOVER_EPSILON_M = 0.5
/** Période d'interrogation de l'état serveur (ms). */
const STATUS_POLL_MS = 2000
/** Cadence maximale des instantanés poussés vers le device (ms). */
const PUSH_THROTTLE_MS = 180
/** Délai de sauvegarde après une édition caméra venue du device (ms). */
const REMOTE_SAVE_DELAY_MS = 500

export const useRemoteStore = defineStore('remote', () => {
  const edition = useEditionStore()
  const tailscale = useTailscaleStore()
  const ui = useUiStore()

  // --- État ---

  /** Dernier état du serveur ; `null` avant la première sonde. */
  const status = ref<RemoteStatus | null>(null)
  const qr = ref<RemoteQrPayload | null>(null)
  const peers = ref<RemotePeersPayload | null>(null)
  const dialogOpen = ref(false)
  const busy = ref(false)
  const lastError = ref<string | null>(null)
  /** Vue courante du desktop, alimentée par App.vue. */
  const activeView = ref<RemoteView>('other')

  // --- Cycle de vie du pont ---

  let installed = false
  let pollTimer: number | null = null
  let unlistenMessage: UnlistenFn | null = null
  let unlistenDevices: UnlistenFn | null = null
  let pushTimer: number | null = null
  let saveTimer: number | null = null
  let lastPushed = ''

  /** Normalise une erreur Tauri (`CODE: message`) pour l'UI. */
  function parseError(error: unknown): string {
    const text =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : String(error)
    return text.replace(/^[A-Z_]+:\s*/, '')
  }

  /** Message lisible de l'erreur de certificat (code machine retiré). */
  const certErrorLabel = computed<string | null>(() => {
    const error = status.value?.certError
    return error ? parseError(error) : null
  })

  async function refreshStatus(): Promise<void> {
    try {
      status.value = await invoke<RemoteStatus>('remote_status')
      lastError.value = null
    } catch (error) {
      lastError.value = parseError(error)
    }
  }

  async function loadQr(): Promise<void> {
    try {
      qr.value = await invoke<RemoteQrPayload>('remote_get_qr')
      lastError.value = null
    } catch (error) {
      qr.value = null
      lastError.value = parseError(error)
    }
  }

  async function refreshPeers(): Promise<void> {
    try {
      peers.value = await invoke<RemotePeersPayload>('tailscale_peers')
    } catch {
      peers.value = null
    }
  }

  /** Ouvre le dialogue et rafraîchit QR, pairs et état. */
  function openDialog(): void {
    dialogOpen.value = true
    void refreshStatus()
    void loadQr()
    void refreshPeers()
  }

  async function setPort(port: number): Promise<void> {
    if (busy.value) return
    busy.value = true
    try {
      await invoke('remote_set_port', { port })
      ui.showSuccess(`Serveur télécommande sur le port ${port}.`)
    } catch (error) {
      ui.showError(parseError(error))
    } finally {
      busy.value = false
      await refreshStatus()
    }
  }

  async function addIp(ip: string): Promise<void> {
    try {
      const list = await invoke<string[]>('remote_add_ip', { ip })
      applyAuthorizedIps(list)
    } catch (error) {
      ui.showError(parseError(error))
    }
  }

  async function removeIp(ip: string): Promise<void> {
    try {
      const list = await invoke<string[]>('remote_remove_ip', { ip })
      applyAuthorizedIps(list)
    } catch (error) {
      ui.showError(parseError(error))
    }
  }

  async function kickDevice(ip: string): Promise<void> {
    try {
      await invoke('remote_kick_device', { ip })
      await refreshStatus()
    } catch (error) {
      ui.showError(parseError(error))
    }
  }

  async function startServer(): Promise<void> {
    try {
      await invoke('remote_start')
      await refreshStatus()
    } catch (error) {
      ui.showError(parseError(error))
    }
  }

  /** Réémet le certificat HTTPS et recharge l'URL/QR (bouton Renouveler). */
  async function refreshCertificate(): Promise<void> {
    if (busy.value) return
    busy.value = true
    try {
      const next = await invoke<RemoteStatus>('remote_refresh_certificate', {
        force: true,
      })
      status.value = next
      if (next.https && !next.certError) {
        ui.showSuccess('Certificat HTTPS renouvelé.')
      } else if (next.certError) {
        ui.showWarning(parseError(next.certError))
      }
      await loadQr()
    } catch (error) {
      ui.showError(parseError(error))
    } finally {
      busy.value = false
      await refreshStatus()
    }
  }

  /** Reprise silencieuse : bascule HTTP → HTTPS sans réémettre inutilement. */
  async function ensureHttps(): Promise<void> {
    try {
      status.value = await invoke<RemoteStatus>('remote_refresh_certificate', {
        force: false,
      })
      await loadQr()
    } catch {
      // L'erreur est reportée par le prochain `remote_status`.
    }
  }

  function applyAuthorizedIps(list: string[]): void {
    if (status.value) {
      status.value = { ...status.value, authorizedIps: list }
    }
    void refreshStatus()
  }

  // --- Instantané poussé vers le device ---

  const snapshot = computed<RemoteAppSnapshot>(() => {
    if (activeView.value !== 'editionCamera') {
      return { view: activeView.value }
    }
    const keyframeSet = edition.keyframeSet
    const keyframes = keyframeSet?.keyframes ?? []
    const keyframe = edition.currentKeyframe
    const segmentFrom = edition.currentSegmentFromDistance
    const startDistance = keyframes[0]?.distance_from_start_m
    const isStart =
      !!keyframe &&
      startDistance !== undefined &&
      keyframe.distance_from_start_m === startDistance
    return {
      view: 'editionCamera',
      edition: {
        ready: edition.editionViewReady,
        isPlaying: edition.isPlaying,
        accelerated: edition.accelerated,
        speed: edition.speed,
        validationMode: edition.validationMode,
        aspect: edition.viewportAspect,
        distanceM: edition.currentDistanceM,
        totalDistanceM: edition.totalDistanceM,
        onKeyframe: !!keyframe,
        keyframe: keyframe
          ? {
              distanceM: keyframe.distance_from_start_m,
              pitch: keyframe.cam.pitch,
              zoom: keyframe.cam.zoom,
              bearing: keyframe.cam.bearing,
              locked: edition.isKeyframeCamLocked(keyframe.distance_from_start_m),
              inherited: keyframe.inherited === true,
              isStart,
              canDelete:
                !isStart &&
                keyframes.length > 2 &&
                !edition.isKeyframeLocked(keyframe.distance_from_start_m),
            }
          : null,
        segment: {
          fromM: segmentFrom,
          locked: segmentFrom !== null && edition.isSegmentLocked(segmentFrom),
          inherited: segmentFrom !== null && edition.isSegmentInherited(segmentFrom),
        },
        canPrevRdv: edition.canGoPrevRdv,
        canNextRdv: edition.canGoNextRdv,
        canGoStart: edition.currentDistanceM > ROLLOVER_EPSILON_M,
        canGoEnd:
          edition.currentDistanceM < edition.totalDistanceM - ROLLOVER_EPSILON_M,
        defaultPitch: edition.defaultPitch,
        defaultZoom: edition.defaultZoom,
      },
    }
  })

  async function pushNow(force = false): Promise<void> {
    const payload = JSON.stringify(snapshot.value)
    if (!force && payload === lastPushed) return
    try {
      await invoke('remote_push_event', { key: 'app_state', value: snapshot.value })
      lastPushed = payload
    } catch {
      lastPushed = ''
    }
  }

  /** `true` si au moins une télécommande a un flux SSE ouvert. */
  function hasConnectedDevice(): boolean {
    return (status.value?.devices ?? []).some(device => device.connected)
  }

  function schedulePush(immediate = false): void {
    if (immediate) {
      if (pushTimer !== null) {
        clearTimeout(pushTimer)
        pushTimer = null
      }
      void pushNow(true)
      return
    }
    // Sans device connecté, l'instantané est utile pour /api/state mais la
    // cadence de la lecture ne doit pas traverser l'IPC pour rien.
    if (!hasConnectedDevice()) return
    if (pushTimer !== null) return
    pushTimer = window.setTimeout(() => {
      pushTimer = null
      void pushNow()
    }, PUSH_THROTTLE_MS)
  }

  /** Définit la vue courante (App.vue observe le routeur). */
  function setView(name: unknown): void {
    const next: RemoteView =
      name === 'editionCamera'
        ? 'editionCamera'
        : name === 'accueil'
          ? 'accueil'
          : 'other'
    if (activeView.value === next) return
    activeView.value = next
    schedulePush(true)
  }

  // --- Application des messages montants ---

  /** Persiste l'édition caméra venue du device (debounce). */
  function scheduleRemoteSave(): void {
    if (saveTimer !== null) clearTimeout(saveTimer)
    saveTimer = window.setTimeout(() => {
      saveTimer = null
      edition.saveKeyframes()
    }, REMOTE_SAVE_DELAY_MS)
  }

  function handleMessage(message: RemoteMessage): void {
    if (!message || typeof message.key !== 'string') return
    const key = message.key
    const value = message.value

    switch (key) {
      case 'play_pause':
        if (edition.hasKeyframes) edition.togglePlay()
        break
      case 'prev_rdv':
        edition.goToPrevRdv()
        break
      case 'next_rdv':
        edition.goToNextRdv()
        break
      case 'go_start':
        edition.seekToDistance(0)
        break
      case 'go_end':
        edition.seekToDistance(edition.totalDistanceM)
        break
      case 'toggle_accelerated':
        edition.toggleAccelerated()
        break
      case 'toggle_validation_mode':
        edition.toggleValidationMode()
        break
      case 'validate_segment':
        edition.validateCurrentSegment()
        break
      case 'invalidate_segment':
        edition.invalidateCurrentSegment()
        break
      case 'add_keyframe':
        edition.addKeyframe(edition.currentDistanceM)
        break
      case 'delete_keyframe': {
        const keyframe = edition.currentKeyframe
        if (keyframe) edition.removeKeyframe(keyframe.distance_from_start_m)
        break
      }
      case 'set_aspect':
        if (value === '16:9' || value === '4:3') edition.setViewportAspect(value)
        break
      case 'reset_pitch':
        edition.pause()
        if (resetPitch() !== null) scheduleRemoteSave()
        break
      case 'reset_zoom':
        edition.pause()
        if (resetZoom() !== null) scheduleRemoteSave()
        break
      case 'pitch':
        if (typeof value === 'number') {
          edition.pause()
          if (applyPitch(value) !== null) scheduleRemoteSave()
        }
        break
      case 'zoom':
        if (typeof value === 'number') {
          edition.pause()
          if (applyZoom(value) !== null) scheduleRemoteSave()
        }
        break
      case 'bearing':
        if (typeof value === 'number') {
          edition.pause()
          if (applyBearing(value) !== null) scheduleRemoteSave()
        }
        break
      case 'pitch_delta':
        if (typeof value === 'number') {
          edition.pause()
          if (adjustPitch(value) !== null) scheduleRemoteSave()
        }
        break
      case 'zoom_delta':
        if (typeof value === 'number') {
          edition.pause()
          if (adjustZoom(value) !== null) scheduleRemoteSave()
        }
        break
      case 'bearing_delta':
        if (typeof value === 'number') {
          edition.pause()
          if (adjustBearing(value) !== null) scheduleRemoteSave()
        }
        break
      case 'target_begin':
        edition.pause()
        beginTargetMove()
        break
      case 'target_end':
        endTargetMove()
        break
      case 'target_recenter':
        edition.pause()
        recenterTarget()
        scheduleRemoteSave()
        break
      case 'target_move': {
        if (!value || typeof value !== 'object') break
        const delta = value as { dx?: unknown; dy?: unknown }
        const dx = Number(delta.dx) || 0
        const dy = Number(delta.dy) || 0
        if (dx === 0 && dy === 0) break
        edition.pause()
        moveTarget(dx, dy)
        scheduleRemoteSave()
        break
      }
    }
    schedulePush(true)
  }

  /**
   * Installe le pont (une seule fois, fenêtre principale uniquement).
   * Appelé par `App.vue` après le chargement des paramètres.
   */
  async function install(): Promise<void> {
    if (installed) return
    if (getCurrentWindow().label !== 'main') return
    installed = true

    await refreshStatus()
    pollTimer = window.setInterval(() => {
      void refreshStatus()
    }, STATUS_POLL_MS)

    unlistenMessage = await listen<RemoteMessage>(
      'tailremote:message_received',
      event => handleMessage(event.payload),
    )
    unlistenDevices = await listen('tailremote:devices_changed', () => {
      void refreshStatus()
      schedulePush(true)
    })

    // Tailscale vient d'être démarré après le serveur : retenter HTTPS.
    watch(
      () => tailscale.running,
      running => {
        if (!running) return
        const current = status.value
        if (current?.running && current.httpsEnabled && !current.https) {
          void ensureHttps()
        }
      },
    )

    watch(snapshot, () => schedulePush(), { deep: true })
    // Premier instantané : le serveur peut déjà avoir des devices connectés.
    window.setTimeout(() => void pushNow(true), 500)
  }

  function uninstall(): void {
    installed = false
    if (pollTimer !== null) {
      clearInterval(pollTimer)
      pollTimer = null
    }
    unlistenMessage?.()
    unlistenMessage = null
    unlistenDevices?.()
    unlistenDevices = null
    if (pushTimer !== null) {
      clearTimeout(pushTimer)
      pushTimer = null
    }
    if (saveTimer !== null) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
  }

  return {
    // État
    status,
    qr,
    peers,
    dialogOpen,
    busy,
    lastError,
    activeView,
    certErrorLabel,
    // Instantané
    snapshot,
    // Actions
    install,
    uninstall,
    setView,
    refreshStatus,
    loadQr,
    refreshPeers,
    openDialog,
    setPort,
    addIp,
    removeIp,
    kickDevice,
    startServer,
    refreshCertificate,
    pushNow,
  }
})
