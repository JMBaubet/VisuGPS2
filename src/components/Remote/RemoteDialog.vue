<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRemoteStore } from '../../stores/remote'
import { useRemoteStatusIcon } from '../../composables/useRemoteStatusIcon'
import { useTailscaleStore } from '../../stores/tailscale'
import { useUiStore } from '../../stores/ui'

const remote = useRemoteStore()
const tailscale = useTailscaleStore()
const ui = useUiStore()
const display = useRemoteStatusIcon()

const portDraft = ref(17890)
const manualIp = ref('')

const ips = computed(() => remote.status?.authorizedIps ?? [])
const devices = computed(() => remote.status?.devices ?? [])
const peers = computed(() => remote.peers?.peers ?? [])
const unauthorizedPeers = computed(() =>
  peers.value.filter(peer => !ips.value.includes(peer.ip)),
)
const canAdd = computed(() => ips.value.length < 5)
const effectiveUrl = computed(
  () => remote.qr?.url ?? remote.status?.url ?? '',
)

const LEGEND = [
  { color: '#9E9E9E', label: 'Tailscale arrêté' },
  { color: '#F44336', label: 'Aucune adresse' },
  { color: '#2196F3', label: 'Serveur prêt' },
  { color: '#4CAF50', label: 'Connectée' },
  { color: '#FF9800', label: 'Muette / arrêtée' },
] as const

watch(
  () => remote.dialogOpen,
  open => {
    if (!open) return
    portDraft.value = remote.status?.port ?? 17890
    manualIp.value = ''
    void remote.loadQr()
    void remote.refreshPeers()
    void remote.refreshStatus()
  },
)

function labelFor(ip: string): string {
  const peer = peers.value.find(candidate => candidate.ip === ip)
  return peer ? `${peer.hostname} · ${ip}` : ip
}

async function copyUrl(): Promise<void> {
  if (!effectiveUrl.value) return
  try {
    await navigator.clipboard.writeText(effectiveUrl.value)
    ui.showSuccess('URL copiée.')
  } catch {
    ui.showError("Copie impossible : sélectionnez l'URL à la main.")
  }
}

function formatDate(value: string): string {
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return date.toLocaleDateString('fr-FR', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
  })
}

function addManual(): void {
  const value = manualIp.value.trim()
  if (!value) return
  void remote.addIp(value)
  manualIp.value = ''
}

function applyPort(): void {
  const port = Number(portDraft.value)
  if (!Number.isFinite(port)) return
  void remote.setPort(port)
}

function deviceSubtitle(ip: string): string {
  const device = devices.value.find(candidate => candidate.ip === ip)
  if (!device) return ''
  const beat =
    device.lastHeartbeatAgoMs === null
      ? 'aucun heartbeat'
      : `heartbeat il y a ${Math.round(device.lastHeartbeatAgoMs / 1000)} s`
  return device.connected ? `connecté · ${beat}` : `hors ligne · ${beat}`
}
</script>

<template>
  <v-dialog v-model="remote.dialogOpen" max-width="600" scrollable>
    <v-card>
      <v-card-title class="d-flex align-center">
        Télécommande
        <v-spacer />
        <v-btn
          icon="mdi-close"
          variant="text"
          size="small"
          @click="remote.dialogOpen = false"
        />
      </v-card-title>

      <v-card-text>
        <v-alert
          v-if="!tailscale.running"
          type="warning"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          Tailscale n'est pas connecté : le QR code et la liaison seront
          indisponibles.
          <template #append>
            <v-btn size="small" variant="text" @click="tailscale.start()">
              Démarrer
            </v-btn>
          </template>
        </v-alert>

        <div class="d-flex align-center ga-2 mb-2">
          <v-icon :color="display.color" size="small">mdi-remote</v-icon>
          <span class="text-body-2">{{ display.label }}</span>
          <v-spacer />
          <v-chip
            size="small"
            :color="remote.status?.https ? 'green' : 'default'"
            variant="tonal"
          >
            <v-icon start size="x-small">
              {{ remote.status?.https ? 'mdi-lock' : 'mdi-lock-open-variant' }}
            </v-icon>
            {{ remote.status?.https ? 'HTTPS' : 'HTTP' }}
          </v-chip>
          <v-chip size="small" variant="tonal">
            {{
              remote.status?.running
                ? `port ${remote.status.port}`
                : 'serveur arrêté'
            }}
          </v-chip>
        </div>

        <v-alert
          v-if="remote.status?.certError"
          type="warning"
          variant="tonal"
          density="compact"
          class="mb-3"
        >
          {{ remote.certErrorLabel }}
          <template #append>
            <v-btn
              size="small"
              variant="text"
              :loading="remote.busy"
              @click="remote.refreshCertificate()"
            >
              Réessayer
            </v-btn>
          </template>
        </v-alert>

        <div
          v-else-if="remote.status?.https"
          class="d-flex align-center ga-2 mb-3"
        >
          <v-icon size="small" color="green">mdi-lock</v-icon>
          <span class="text-caption">
            HTTPS actif
            <template v-if="remote.status.certExpiresAt">
              — certificat jusqu'au
              {{ formatDate(remote.status.certExpiresAt) }}
            </template>
          </span>
          <v-spacer />
          <v-btn
            size="small"
            variant="text"
            :loading="remote.busy"
            @click="remote.refreshCertificate()"
          >
            Renouveler
          </v-btn>
        </div>

        <div
          v-else-if="remote.status?.httpsEnabled && remote.status?.running"
          class="d-flex align-center ga-2 mb-3"
        >
          <v-icon size="small" color="orange">mdi-lock-open-variant</v-icon>
          <span class="text-caption">
            HTTPS indisponible — le Wake Lock restera inactif tant que la page
            n'est pas servie en HTTPS.
          </span>
          <v-spacer />
          <v-btn
            size="small"
            variant="text"
            :loading="remote.busy"
            @click="remote.refreshCertificate()"
          >
            Réessayer
          </v-btn>
        </div>

        <div class="legend mb-3">
          <span v-for="entry in LEGEND" :key="entry.label" class="legend-item">
            <span class="legend-dot" :style="{ background: entry.color }" />
            {{ entry.label }}
          </span>
        </div>

        <div class="qr-zone mb-2">
          <div v-if="remote.qr" class="qr" v-html="remote.qr.svg" />
          <div v-else class="qr-empty">
            {{ remote.lastError ?? 'QR indisponible' }}
          </div>
        </div>

        <div class="d-flex align-center ga-2 mb-4">
          <v-text-field
            :model-value="effectiveUrl"
            label="URL de la télécommande"
            density="compact"
            readonly
            hide-details
            placeholder="https://…ts.net:17890/"
          />
          <v-btn
            icon="mdi-content-copy"
            variant="text"
            size="small"
            :disabled="!effectiveUrl"
            title="Copier l'URL"
            @click="copyUrl"
          />
        </div>

        <div class="text-subtitle-2 mb-1">
          Appareils autorisés ({{ ips.length }}/5)
        </div>
        <div v-if="!ips.length" class="text-caption text-medium-emphasis mb-2">
          Aucune adresse : le serveur refuse toutes les connexions.
        </div>
        <v-list v-else density="compact" class="mb-2">
          <v-list-item v-for="ip in ips" :key="ip" :title="labelFor(ip)">
            <template #append>
              <v-btn
                icon="mdi-delete"
                variant="text"
                size="small"
                title="Retirer de la liste blanche"
                @click="remote.removeIp(ip)"
              />
            </template>
          </v-list-item>
        </v-list>

        <div v-if="unauthorizedPeers.length" class="mb-2">
          <div class="text-caption text-medium-emphasis mb-1">
            Pairs Tailscale
          </div>
          <v-list density="compact" max-height="180" class="overflow-y-auto">
            <v-list-item
              v-for="peer in unauthorizedPeers"
              :key="peer.ip"
              :title="peer.hostname || peer.ip"
              :subtitle="`${peer.ip}${peer.os ? ' · ' + peer.os : ''}`"
            >
              <template #prepend>
                <v-icon :color="peer.online ? 'green' : 'grey'" size="small">
                  {{ peer.online ? 'mdi-laptop' : 'mdi-laptop-off' }}
                </v-icon>
              </template>
              <template #append>
                <v-btn
                  size="small"
                  variant="text"
                  :disabled="!canAdd"
                  @click="remote.addIp(peer.ip)"
                >
                  Autoriser
                </v-btn>
              </template>
            </v-list-item>
          </v-list>
        </div>

        <div class="d-flex align-center ga-2">
          <v-text-field
            v-model="manualIp"
            label="Adresse IP manuelle"
            density="compact"
            hide-details
            placeholder="100.x.y.z"
            @keyup.enter="addManual"
          />
          <v-btn
            variant="tonal"
            size="small"
            :disabled="!manualIp.trim() || !canAdd"
            @click="addManual"
          >
            Ajouter
          </v-btn>
        </div>

        <v-divider class="my-4" />

        <div class="d-flex align-center ga-2">
          <v-text-field
            v-model.number="portDraft"
            label="Port d'écoute"
            type="number"
            :min="1024"
            :max="65535"
            density="compact"
            hide-details
          />
          <v-btn
            variant="tonal"
            size="small"
            :loading="remote.busy"
            @click="applyPort"
          >
            Appliquer
          </v-btn>
        </div>

        <template v-if="devices.length">
          <v-divider class="my-4" />
          <div class="text-subtitle-2 mb-1">Connectés</div>
          <v-list density="compact">
            <v-list-item
              v-for="device in devices"
              :key="device.ip"
              :title="device.ip"
              :subtitle="deviceSubtitle(device.ip)"
            >
              <template #append>
                <v-btn
                  size="small"
                  variant="text"
                  @click="remote.kickDevice(device.ip)"
                >
                  Déconnecter
                </v-btn>
              </template>
            </v-list-item>
          </v-list>
        </template>
      </v-card-text>

      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" @click="remote.dialogOpen = false">Fermer</v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<style scoped>
.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 14px;
  font-size: 11px;
  color: rgba(var(--v-theme-on-surface), 0.7);
}
.legend-item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.legend-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}

.qr-zone {
  display: flex;
  justify-content: center;
}
.qr {
  width: 220px;
  height: 220px;
  padding: 8px;
  border-radius: 8px;
  background: #fff;
}
.qr :deep(svg) {
  width: 100%;
  height: 100%;
  display: block;
}
.qr-empty {
  width: 220px;
  min-height: 120px;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: 12px;
  border: 1px dashed rgba(var(--v-theme-on-surface), 0.25);
  border-radius: 8px;
  font-size: 12px;
  color: rgba(var(--v-theme-on-surface), 0.6);
}
</style>
