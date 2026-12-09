/**
 * Télécommande VisuGPS2 — page device servie par le module Rust `remote`.
 *
 * Trois canaux avec le serveur :
 *   - `GET /api/state`     : état initial (IP du device + instantané) ;
 *   - `GET /api/events`    : SSE descendant (`app_state`, `disconnect`) ;
 *   - `POST /api/message`  : commandes et heartbeat.
 *
 * L'UI est optimiste : les sliders/touchpads s'appliquent localement, puis
 * l'instantané renvoyé par le desktop réconcilie les valeurs.
 */

const $ = (id) => document.getElementById(id)

const SEND_INTERVAL_MS = 50
const LOCAL_GRACE_MS = 400
const COMPASS_VISIBLE_DEG = 140

/** Icônes MDI utiles (traits SVG 24×24, `fill: currentColor`). */
const SVG_PLAY =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8,5.14V19.14L19,12.14L8,5.14Z"/></svg>'
const SVG_PAUSE =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M14,19H18V5H14M6,19H10V5H6V19Z"/></svg>'

const CARDINALS = {
  0: 'N',
  45: 'NE',
  90: 'E',
  135: 'SE',
  180: 'S',
  225: 'SO',
  270: 'O',
  315: 'NO',
}

const state = {
  ip: null,
  heartbeatMs: 2000,
  app: null,
  connection: 'connecting', // connecting | open | reconnecting
  disconnected: false,
  forbidden: false,
  dragging: { pitch: false, zoom: false, bearing: false },
  local: { pitch: 0, zoom: 0, bearing: 0, until: { pitch: 0, zoom: 0, bearing: 0 } },
  /** Cap continu (non normalisé) pour le défilement fluide de la boussole. */
  compass: 0,
}

let sse = null
let heartbeatTimer = null
let sendTimer = null
const pendingSends = new Map()
let targetAccumulator = { dx: 0, dy: 0 }
let targetTimer = null

let compassScale = 2
let compassBuiltWidth = 0

const SCREENS = [
  'screen-connecting',
  'screen-forbidden',
  'screen-disconnected',
  'screen-accueil',
  'screen-edition',
]

// --- Utilitaires -----------------------------------------------------------

const clamp = (value, min, max) => Math.min(max, Math.max(min, value))
const normalize = (deg) => ((deg % 360) + 360) % 360

/** Copie la plus proche d'un angle autour de la valeur affichée (boussole). */
function nearestEquivalent(current, target) {
  return current + (normalize(target - current + 180) - 180)
}

function showScreen(id) {
  for (const screen of SCREENS) $(screen).hidden = screen !== id
}

async function post(message) {
  try {
    const response = await fetch('/api/message', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(message),
    })
    if (response.status === 403) showForbidden()
  } catch {
    // Réseau momentanément indisponible : le heartbeat suivant réessaiera.
  }
}

function act(key, value = true) {
  void post({ type: 'action', key, value })
}

function queueSend(key, value) {
  pendingSends.set(key, value)
  if (sendTimer !== null) return
  sendTimer = setTimeout(() => {
    sendTimer = null
    const entries = [...pendingSends.entries()]
    pendingSends.clear()
    for (const [entryKey, entryValue] of entries) {
      void post({ type: 'set_value', key: entryKey, value: entryValue })
    }
  }, SEND_INTERVAL_MS)
}

function scheduleTargetMove() {
  if (targetTimer !== null) return
  targetTimer = setTimeout(() => {
    targetTimer = null
    const { dx, dy } = targetAccumulator
    targetAccumulator = { dx: 0, dy: 0 }
    if (Math.abs(dx) >= 0.5 || Math.abs(dy) >= 0.5) {
      act('target_move', { dx, dy })
    }
  }, SEND_INTERVAL_MS)
}

/** Envoie immédiatement le reliquat du déplacement de cible. */
function flushTargetMove() {
  if (targetTimer !== null) {
    clearTimeout(targetTimer)
    targetTimer = null
  }
  const { dx, dy } = targetAccumulator
  targetAccumulator = { dx: 0, dy: 0 }
  if (Math.abs(dx) >= 0.5 || Math.abs(dy) >= 0.5) {
    act('target_move', { dx, dy })
  }
}

function editionState() {
  return state.app?.edition ?? null
}

function currentKeyframe() {
  const edition = editionState()
  return edition?.onKeyframe ? edition.keyframe : null
}

function isLocked() {
  return currentKeyframe()?.locked === true
}

// --- Connexion -------------------------------------------------------------

async function boot() {
  try {
    const response = await fetch('/api/state', { cache: 'no-store' })
    if (response.status === 403) {
      showForbidden()
      return
    }
    if (!response.ok) throw new Error(`HTTP ${response.status}`)
    const data = await response.json()
    state.ip = data.ip ?? null
    state.heartbeatMs = Number(data.heartbeatIntervalMs) || 2000
    applyAppState(data.state?.app_state ?? null)
    connectSse()
    startHeartbeat()
  } catch {
    if (state.forbidden) return
    $('connecting-text').textContent = 'Serveur injoignable — nouvelle tentative…'
    setTimeout(() => void boot(), 3000)
  }
}

function connectSse() {
  sse?.close()
  sse = new EventSource('/api/events')
  sse.onopen = () => {
    state.connection = 'open'
    renderConnection()
  }
  sse.onmessage = (event) => {
    let message
    try {
      message = JSON.parse(event.data)
    } catch {
      return
    }
    if (!message || typeof message !== 'object') return
    if (message.key === 'app_state') {
      applyAppState(message.value)
      if (state.app) {
        state.connection = 'open'
        renderConnection()
      }
    } else if (message.key === 'disconnect' && String(message.value) === String(state.ip)) {
      hardDisconnect()
    } else if (message.key === 'resync') {
      void resync()
    }
  }
  sse.onerror = () => {
    state.connection = 'reconnecting'
    renderConnection()
    // Vérifie si l'adresse a été retirée entre-temps (403 → écran dédié).
    void resync()
  }
}

async function resync() {
  try {
    const response = await fetch('/api/state', { cache: 'no-store' })
    if (response.status === 403) {
      showForbidden()
      return
    }
    if (!response.ok) return
    const data = await response.json()
    applyAppState(data.state?.app_state ?? null)
  } catch {
    // Le flux SSE se reconnecte de lui-même.
  }
}

function startHeartbeat() {
  clearInterval(heartbeatTimer)
  const beat = () => void post({ type: 'heartbeat', key: 'heartbeat', value: Date.now() })
  beat()
  heartbeatTimer = setInterval(beat, state.heartbeatMs)
}

async function disconnect() {
  hardDisconnect()
  try {
    await fetch('/api/disconnect', { method: 'POST' })
  } catch {
    // Le serveur retirera la session à la fermeture du flux.
  }
}

function hardDisconnect() {
  state.disconnected = true
  sse?.close()
  sse = null
  clearInterval(heartbeatTimer)
  heartbeatTimer = null
  render()
}

function showForbidden() {
  state.forbidden = true
  sse?.close()
  sse = null
  clearInterval(heartbeatTimer)
  heartbeatTimer = null
  render()
}

// --- Rendu -----------------------------------------------------------------

function applyAppState(value) {
  if (!value || typeof value !== 'object') return
  state.app = value
  render()
}

function render() {
  if (state.forbidden) {
    showScreen('screen-forbidden')
    renderConnection()
    return
  }
  if (state.disconnected) {
    showScreen('screen-disconnected')
    renderConnection()
    return
  }
  if (!state.app) {
    showScreen('screen-connecting')
    renderConnection()
    return
  }
  renderConnection()
  if (state.app.view === 'editionCamera') {
    showScreen('screen-edition')
    renderEdition()
  } else {
    showScreen('screen-accueil')
  }
}

/** Bandeau transitoire : visible uniquement en reconnexion, jamais en régime. */
function renderConnection() {
  const visible =
    !!state.app &&
    state.connection !== 'open' &&
    !state.forbidden &&
    !state.disconnected
  $('connection-banner').hidden = !visible
}

function setPlayIcon(button, playing) {
  const next = playing ? 'pause' : 'play'
  if (button.dataset.icon === next) return
  button.dataset.icon = next
  button.innerHTML = playing ? SVG_PAUSE : SVG_PLAY
}

function renderEdition() {
  const edition = editionState()
  const ready = edition?.ready === true
  $('edition-loading').hidden = ready
  $('layout-outside').hidden = !ready || edition.onKeyframe
  $('layout-keyframe').hidden = !ready || !edition.onKeyframe
  if (!ready) return

  // --- Hors keyframe ---
  const aspect = edition.aspect === '4:3' ? '4/3' : '16/9'
  $('aspect-current').textContent = aspect
  $('aspect-other').textContent = aspect === '16/9' ? '→ 4/3' : '→ 16/9'
  $('btn-prev').disabled = !edition.canPrevRdv
  $('btn-next').disabled = !edition.canNextRdv
  $('btn-start').disabled = !edition.canGoStart
  $('btn-end').disabled = !edition.canGoEnd

  const segment = edition.segment ?? {}
  const hasSegment = segment.fromM !== null && segment.fromM !== undefined
  const canMark = hasSegment && !segment.inherited
  const validated = segment.locked === true

  // Bouton unique : il porte l'ACTION disponible (invalider = rouge,
  // valider = blanc) ; un second appui bascule l'état du segment.
  const validationButton = $('btn-validation')
  validationButton.disabled = !canMark
  validationButton.textContent = validated ? 'invalider' : 'valider'
  validationButton.classList.toggle('state-invalid', validated)
  validationButton.classList.toggle('state-valid', !validated)

  $('btn-add').disabled = !canMark || validated
  $('btn-mode').classList.toggle('active', edition.validationMode === true)
  $('mode-label').textContent = edition.validationMode ? 'validation' : 'lecture'
  $('btn-accel').classList.toggle('active', edition.accelerated === true)
  $('km').textContent = `Km : ${((edition.distanceM ?? 0) / 1000).toFixed(1)}`

  const canPlay = (edition.totalDistanceM ?? 0) > 0
  $('btn-play-out').disabled = !canPlay
  $('btn-play-kf').disabled = !canPlay
  setPlayIcon($('btn-play-out'), edition.isPlaying === true)
  setPlayIcon($('btn-play-kf'), edition.isPlaying === true)

  // --- Sur keyframe ---
  const keyframe = currentKeyframe()
  if (!keyframe) return

  const now = Date.now()
  const usePitch = state.dragging.pitch || now < state.local.until.pitch
  const useZoom = state.dragging.zoom || now < state.local.until.zoom
  const useBearing = state.dragging.bearing || now < state.local.until.bearing

  const pitch = usePitch ? state.local.pitch : keyframe.pitch
  const zoom = useZoom ? state.local.zoom : keyframe.zoom
  if (!usePitch) state.local.pitch = pitch
  if (!useZoom) state.local.zoom = zoom
  if (!useBearing) {
    state.compass = nearestEquivalent(state.compass, keyframe.bearing)
    state.local.bearing = normalize(keyframe.bearing)
  }

  $('btn-pitch').textContent = `${Math.round(pitch)}°`
  $('btn-zoom').textContent = Number(zoom).toFixed(1)
  $('btn-pitch').disabled = keyframe.locked === true
  $('btn-zoom').disabled = keyframe.locked === true
  $('pitch-track').classList.toggle('locked', keyframe.locked === true)
  $('zoom-track').classList.toggle('locked', keyframe.locked === true)
  $('touchpad').classList.toggle('locked', keyframe.locked === true)
  $('btn-delete').disabled = keyframe.canDelete !== true
  $('btn-prev-kf').disabled = !edition.canPrevRdv
  $('btn-next-kf').disabled = !edition.canNextRdv
  $('cap-value').textContent = `${Math.round(normalize(state.compass))}°`
  renderCompass(state.compass)
}

// --- Boussole --------------------------------------------------------------

/**
 * (Re)construit les graduations tous les 15° : nom cardinal sur les multiples
 * de 45°, valeur en degrés sous chaque graduation. L'échelle s'adapte à la
 * largeur du bandeau (~±70° visibles).
 */
function buildCompass(width) {
  const strip = $('compass-strip')
  compassBuiltWidth = width
  compassScale = Math.max(2, width / COMPASS_VISIBLE_DEG)
  strip.style.width = `${1080 * compassScale}px`
  const fragment = document.createDocumentFragment()
  for (let copy = -1; copy <= 1; copy += 1) {
    for (let deg = 0; deg < 360; deg += 15) {
      const absolute = deg + copy * 360
      const cardinal = CARDINALS[deg]
      const mark = document.createElement('span')
      mark.className = `compass-mark${cardinal ? ' major' : ''}`
      mark.style.left = `${absolute * compassScale}px`
      const top = document.createElement('span')
      top.className = 'compass-cardinal'
      top.textContent = cardinal ?? ''
      const bottom = document.createElement('span')
      bottom.className = 'compass-degree'
      bottom.textContent = `${deg}°`
      mark.append(top, bottom)
      fragment.appendChild(mark)
    }
  }
  strip.replaceChildren(fragment)
}

function ensureCompass() {
  const width = $('compass').clientWidth
  if (width > 0 && width !== compassBuiltWidth) buildCompass(width)
}

function renderCompass(bearing) {
  ensureCompass()
  const center = $('compass').clientWidth / 2
  $('compass-strip').style.transform = `translateX(${
    center - (bearing + 360) * compassScale
  }px)`
}

// --- Gestes ----------------------------------------------------------------

/** Réinitialise un pad Pitch/Zoom à sa valeur par défaut (double-tap). */
function resetPadValue(kind) {
  const edition = editionState()
  const target = Number(
    kind === 'pitch' ? edition?.defaultPitch : edition?.defaultZoom,
  )
  if (Number.isFinite(target)) {
    state.local[kind] = target
    state.local.until[kind] = Date.now() + LOCAL_GRACE_MS
    if (kind === 'pitch') $('btn-pitch').textContent = `${Math.round(target)}°`
    else $('btn-zoom').textContent = target.toFixed(1)
  }
  act(kind === 'pitch' ? 'reset_pitch' : 'reset_zoom')
}

function bindVerticalSlider(kind, min, max, sensitivity) {
  const track = $(`${kind}-track`)
  let pointer = null
  let lastY = 0
  let value = min
  let startX = 0
  let startY = 0
  let moved = false
  let lastTapAt = 0
  let lastTapX = 0
  let lastTapY = 0

  track.addEventListener('pointerdown', (event) => {
    if (isLocked()) return
    pointer = event.pointerId
    track.setPointerCapture(pointer)
    lastY = startY = event.clientY
    startX = event.clientX
    moved = false
    value = Number(currentKeyframe()?.[kind]) || min
    state.dragging[kind] = true
    event.preventDefault()
  })

  track.addEventListener('pointermove', (event) => {
    if (pointer === null || event.pointerId !== pointer) return
    if (!moved && Math.hypot(event.clientX - startX, event.clientY - startY) >= 4) {
      moved = true
    }
    const dy = lastY - event.clientY
    if (dy === 0) return
    lastY = event.clientY
    const perPixel = ((max - min) / Math.max(80, track.clientHeight)) * sensitivity
    // `value` reste fractionnaire : arrondir à chaque mouvement perdait les
    // petits deltas (un glissement lent n'avançait plus du tout).
    value = clamp(value + dy * perPixel, min, max)
    // Pitch au degré, zoom au dixième.
    const applied = kind === 'pitch' ? Math.round(value) : Math.round(value * 10) / 10
    state.local[kind] = applied
    state.local.until[kind] = Date.now() + LOCAL_GRACE_MS
    if (kind === 'pitch') $('btn-pitch').textContent = `${applied}°`
    else $('btn-zoom').textContent = applied.toFixed(1)
    queueSend(kind, applied)
    event.preventDefault()
  })

  const end = (event, cancelled = false) => {
    if (pointer === null) return
    pointer = null
    state.dragging[kind] = false
    if (!moved && !cancelled) {
      // Double-tap : retour à la valeur par défaut (60° / 16.0).
      const now = Date.now()
      const near = Math.hypot(event.clientX - lastTapX, event.clientY - lastTapY) < 40
      if (now - lastTapAt < 300 && near) {
        resetPadValue(kind)
        lastTapAt = 0
      } else {
        lastTapAt = now
        lastTapX = event.clientX
        lastTapY = event.clientY
      }
    }
    if (track.hasPointerCapture?.(event.pointerId)) {
      track.releasePointerCapture(event.pointerId)
    }
  }
  track.addEventListener('pointerup', (event) => end(event))
  track.addEventListener('pointercancel', (event) => end(event, true))
  track.addEventListener('lostpointercapture', (event) => end(event, true))
}

function bindCompass() {
  const compass = $('compass')
  let pointer = null
  let lastX = 0
  let bearing = 0

  compass.addEventListener('pointerdown', (event) => {
    if (isLocked()) return
    pointer = event.pointerId
    compass.setPointerCapture(pointer)
    lastX = event.clientX
    bearing = state.compass
    state.dragging.bearing = true
    event.preventDefault()
  })

  compass.addEventListener('pointermove', (event) => {
    if (pointer === null || event.pointerId !== pointer) return
    const dx = event.clientX - lastX
    if (dx === 0) return
    lastX = event.clientX
    bearing += dx * 0.5
    state.compass = bearing
    state.local.bearing = normalize(bearing)
    state.local.until.bearing = Date.now() + LOCAL_GRACE_MS
    $('cap-value').textContent = `${Math.round(state.local.bearing)}°`
    renderCompass(bearing)
    queueSend('bearing', state.local.bearing)
    event.preventDefault()
  })

  const end = (event) => {
    if (pointer === null) return
    pointer = null
    state.dragging.bearing = false
    if (compass.hasPointerCapture?.(event.pointerId)) {
      compass.releasePointerCapture(event.pointerId)
    }
  }
  compass.addEventListener('pointerup', end)
  compass.addEventListener('pointercancel', end)
  compass.addEventListener('lostpointercapture', end)
}

function bindTouchpad() {
  const pad = $('touchpad')
  let pointer = null
  let lastX = 0
  let lastY = 0
  let startX = 0
  let startY = 0
  let dragging = false
  let lastTapAt = 0
  let lastTapX = 0
  let lastTapY = 0

  pad.addEventListener('pointerdown', (event) => {
    if (isLocked()) return
    pointer = event.pointerId
    pad.setPointerCapture(pointer)
    lastX = startX = event.clientX
    lastY = startY = event.clientY
    dragging = false
    event.preventDefault()
  })

  pad.addEventListener('pointermove', (event) => {
    if (pointer === null || event.pointerId !== pointer) return
    const dx = event.clientX - lastX
    const dy = event.clientY - lastY
    if (!dragging) {
      const travelled = Math.hypot(event.clientX - startX, event.clientY - startY)
      if (travelled < 4) return
      dragging = true
      // Vue du dessus (pitch 0°) pendant le déplacement, comme le switch Cible.
      act('target_begin')
    }
    lastX = event.clientX
    lastY = event.clientY
    targetAccumulator.dx += dx
    targetAccumulator.dy += dy
    scheduleTargetMove()
    event.preventDefault()
  })

  const end = (event, cancelled = false) => {
    if (pointer === null) return
    pointer = null
    if (dragging) {
      dragging = false
      flushTargetMove()
      act('target_end')
    } else if (!cancelled) {
      // Double-tap (deux appuis rapprochés) : recentre sur le point courant.
      const now = Date.now()
      const near = Math.hypot(event.clientX - lastTapX, event.clientY - lastTapY) < 40
      if (now - lastTapAt < 300 && near) {
        act('target_recenter')
        lastTapAt = 0
      } else {
        lastTapAt = now
        lastTapX = event.clientX
        lastTapY = event.clientY
      }
    }
    if (pad.hasPointerCapture?.(event.pointerId)) {
      pad.releasePointerCapture(event.pointerId)
    }
  }
  pad.addEventListener('pointerup', (event) => end(event))
  pad.addEventListener('pointercancel', (event) => end(event, true))
  pad.addEventListener('lostpointercapture', (event) => end(event, true))
}

// --- Câblage ---------------------------------------------------------------

function wire() {
  bindVerticalSlider('pitch', 0, 85, 1)
  bindVerticalSlider('zoom', 0, 22, 0.1)
  bindCompass()
  bindTouchpad()

  $('btn-disconnect-home').addEventListener('click', () => void disconnect())
  document.querySelectorAll('[data-action="reload"]').forEach((button) => {
    button.addEventListener('click', () => location.reload())
  })

  // Hors keyframe
  $('btn-aspect').addEventListener('click', () => {
    const edition = editionState()
    act('set_aspect', edition?.aspect === '16:9' ? '4:3' : '16:9')
  })
  $('btn-prev').addEventListener('click', () => act('prev_rdv'))
  $('btn-next').addEventListener('click', () => act('next_rdv'))
  $('btn-start').addEventListener('click', () => act('go_start'))
  $('btn-end').addEventListener('click', () => act('go_end'))
  $('btn-validation').addEventListener('click', () => {
    const segment = editionState()?.segment
    if (!segment || segment.fromM === null || segment.inherited) return
    act(segment.locked ? 'invalidate_segment' : 'validate_segment')
  })
  $('btn-add').addEventListener('click', () => act('add_keyframe'))
  $('btn-play-out').addEventListener('click', () => act('play_pause'))
  $('btn-mode').addEventListener('click', () => act('toggle_validation_mode'))
  $('btn-accel').addEventListener('click', () => act('toggle_accelerated'))

  // Sur keyframe
  $('btn-prev-kf').addEventListener('click', () => act('prev_rdv'))
  $('btn-next-kf').addEventListener('click', () => act('next_rdv'))
  $('btn-play-kf').addEventListener('click', () => act('play_pause'))
  $('btn-delete').addEventListener('click', () => act('delete_keyframe'))
  $('btn-pitch').addEventListener('click', () => act('reset_pitch'))
  $('btn-zoom').addEventListener('click', () => act('reset_zoom'))

  const relayout = () => {
    compassBuiltWidth = 0
    if (state.app) render()
  }
  window.addEventListener('resize', relayout)
  window.addEventListener('orientationchange', relayout)
}

wire()
void boot()

// --- Garde iOS : double-tap ---
// `touch-action: manipulation` ne suffit pas sur certaines versions de Safari
// iOS : on annule le second `touchend` à moins de 300 ms. `passive: false` est
// indispensable pour que `preventDefault()` soit pris en compte.
let lastTouchEnd = 0
document.addEventListener(
  'touchend',
  (event) => {
    const now = Date.now()
    const elapsed = now - lastTouchEnd
    if (elapsed > 0 && elapsed < 300) {
      event.preventDefault()
    }
    lastTouchEnd = now
  },
  { passive: false },
)

// --- Wake Lock : garder l'écran allumé ---
// iOS/Safari n'accorde le verrou qu'après un **vrai toucher** ; le mode
// économie d'énergie (Auto-Lock 30 s) peut le neutraliser. On demande donc le
// verrou à chaque appui tant qu'il n'est pas tenu, on le redemande au retour
// de visibilité, et on affiche un indicateur + une aide en cas d'échec.

let wakeLock = null
let wakeLockRequestId = 0
let wakeLockLastAttempt = 0
let wakeLockError = null
let wakeBannerTimer = null
let wakeHintShown = false

function isIos() {
  return /iPad|iPhone|iPod/.test(navigator.userAgent)
}

function isStandalone() {
  return (
    window.navigator.standalone === true ||
    window.matchMedia?.('(display-mode: standalone)')?.matches === true
  )
}

function iosVersion() {
  const match = navigator.userAgent.match(/OS (\d+)[._](\d+)/)
  return match ? { major: Number(match[1]), minor: Number(match[2]) } : null
}

/** iOS 16.4–18.3 : le Wake Lock ne fonctionne pas en mode écran d'accueil. */
function iosStandaloneWakeLockBroken() {
  if (!isIos() || !isStandalone()) return false
  const version = iosVersion()
  if (!version) return true
  return version.major < 18 || (version.major === 18 && version.minor < 4)
}

function wakeLockSupported() {
  return 'wakeLock' in navigator && window.isSecureContext
}

function wakeLockHint() {
  if (!window.isSecureContext) {
    return 'Page non HTTPS : le maintien d’écran est impossible.'
  }
  if (!('wakeLock' in navigator)) {
    return 'Maintien d’écran non supporté par ce navigateur (iOS 16.4+ requis).'
  }
  if (iosStandaloneWakeLockBroken()) {
    return 'Sur iOS < 18.4, ouvrez la page dans Safari (pas depuis l’écran d’accueil) pour maintenir l’écran allumé.'
  }
  if (wakeLockError?.name === 'NotAllowedError') {
    return 'Maintien d’écran refusé : touchez l’écran, et désactivez le mode économie d’énergie (Auto-Lock 30 s).'
  }
  if (wakeLockError) {
    return `Maintien d’écran indisponible (${wakeLockError.name}).`
  }
  return 'Touchez l’écran pour activer le maintien d’écran.'
}

function showWakeBanner(message, autoHide = true) {
  const banner = $('wake-banner')
  if (!banner) return
  banner.textContent = message
  banner.hidden = false
  if (wakeBannerTimer !== null) clearTimeout(wakeBannerTimer)
  wakeBannerTimer = null
  if (autoHide) {
    wakeBannerTimer = setTimeout(() => {
      banner.hidden = true
      wakeBannerTimer = null
    }, 8000)
  }
}

function hideWakeBanner() {
  const banner = $('wake-banner')
  if (banner) banner.hidden = true
  if (wakeBannerTimer !== null) {
    clearTimeout(wakeBannerTimer)
    wakeBannerTimer = null
  }
}

function updateWakeIndicator() {
  const indicator = $('wake-indicator')
  if (!indicator) return
  const supported = wakeLockSupported()
  const active = !!wakeLock && !wakeLock.released
  indicator.classList.toggle('active', active)
  indicator.classList.toggle('inactive', supported && !active)
  indicator.classList.toggle('unsupported', !supported)
  indicator.title = active ? 'Écran maintenu allumé' : wakeLockHint()
  indicator.setAttribute('aria-label', indicator.title)
  if (active) hideWakeBanner()
}

async function requestWakeLock(force = false) {
  if (!wakeLockSupported() || document.visibilityState !== 'visible') {
    updateWakeIndicator()
    return
  }
  const now = Date.now()
  if (!force && now - wakeLockLastAttempt < 400) return
  wakeLockLastAttempt = now
  const id = ++wakeLockRequestId
  try {
    const sentinel = await navigator.wakeLock.request('screen')
    if (id !== wakeLockRequestId) {
      void sentinel.release()
      return
    }
    wakeLock = sentinel
    wakeLockError = null
    sentinel.addEventListener('release', () => {
      if (wakeLock !== sentinel) return
      wakeLock = null
      updateWakeIndicator()
      // Verrou libéré par le système : retenter si la page reste visible.
      setTimeout(() => {
        if (!wakeLock && document.visibilityState === 'visible') {
          void requestWakeLock(true)
        }
      }, 1500)
    })
    updateWakeIndicator()
    if (isIos() && !wakeHintShown) {
      wakeHintShown = true
      showWakeBanner(
        'Écran maintenu. Si la veille persiste : désactivez le mode économie d’énergie (Auto-Lock 30 s).',
      )
    }
  } catch (error) {
    if (id !== wakeLockRequestId) return
    wakeLock = null
    wakeLockError = error
    updateWakeIndicator()
    showWakeBanner(wakeLockHint())
  }
}

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible' && !wakeLock) {
    void requestWakeLock(true)
  }
})

// Safari iOS exige un vrai toucher : on (re)demande le verrou à chaque appui
// tant qu'il n'est pas tenu.
document.addEventListener(
  'pointerdown',
  () => {
    if (!wakeLock) void requestWakeLock(true)
  },
  { passive: true },
)

// Bilan initial : sur iOS le verrou demandé au chargement échoue tant que
// l'utilisateur n'a pas touché la page.
setTimeout(() => {
  updateWakeIndicator()
  if (!wakeLock && wakeLockSupported() && document.visibilityState === 'visible') {
    showWakeBanner(wakeLockHint())
  }
  if (iosStandaloneWakeLockBroken()) {
    showWakeBanner(wakeLockHint(), false)
  }
}, 1500)

void requestWakeLock(true)
