<template>
  <v-navigation-drawer permanent width="360" class="alt-panel">
    <div class="alt-panel__body">
      <!-- Source analysée : principale ou trace alternative publiée. Deux
           onglets au-dessus des onglets de domaine, pour ne pas mélanger la
           source et le type d'élément examiné. -->
      <v-tabs
        v-if="alternativePublished"
        :model-value="variant"
        density="compact"
        color="info"
        class="alt-panel__source-tabs"
        show-arrows="false"
        @update:model-value="onSourceChange"
      >
        <v-tab value="main" prepend-icon="mdi-map-marker-path">
          Principale
        </v-tab>
        <v-tab value="alternative" prepend-icon="mdi-source-branch">
          Alternative
        </v-tab>
      </v-tabs>
      <v-divider v-if="alternativePublished" />

      <v-tabs
        v-model="tab"
        density="compact"
        color="primary"
        class="alt-panel__tabs"
        show-arrows="false"
      >
        <v-tab value="tunnels" prepend-icon="mdi-tunnel">
          Tunnels
          <v-chip size="x-small" variant="tonal" class="ml-2">
            {{ tunnelCount }}
          </v-chip>
        </v-tab>
        <v-tab value="climbs" prepend-icon="mdi-terrain">
          Montées
          <v-chip size="x-small" variant="tonal" class="ml-2">
            {{ climbs.length }}
          </v-chip>
        </v-tab>
      </v-tabs>

      <v-divider />

      <div ref="listRef" class="alt-panel__list">
        <template v-if="activeTab === 'climbs'">
          <template v-if="climbs.length > 0">
            <AltimetrieClimbCard
              v-for="climb in climbs"
              :key="climb.id"
              :data-climb-id="climb.id"
              :climb="climb"
              :profile="profile"
              :alt-min="altMin"
              :alt-max="altMax"
              :total-distance-m="totalDistanceM"
              :selected="climb.id === selectedId"
              :locked="sharedClimbIds.includes(climb.id)"
              :can-merge-adjacent="canMergeWithPrevious(climb)"
              :previous-gap-m="previousClimbGapM(climb)"
              @click="emit('select', climb.id)"
              @delete="emit('delete', climb.id)"
              @split="emit('split', climb.id)"
              @merge="emit('merge', climb.id)"
              @merge-adjacent="emit('merge-adjacent', climb.id)"
              @validate="emit('validate', climb.id)"
            />
          </template>

          <v-empty-state
            v-else
            icon="mdi-chart-bell-curve"
            title="Aucune montée détectée"
            text="La trace ne présente pas de montée selon les paramètres actuels."
          />
        </template>

        <template v-else>
          <v-alert
            v-if="tunnelError"
            type="error"
            variant="tonal"
            density="compact"
            :text="tunnelError"
          />
          <v-alert
            v-else-if="tunnelNotice"
            type="warning"
            variant="tonal"
            density="compact"
            :text="tunnelNotice"
          />

          <template v-if="tunnels.length > 0">
            <AltimetrieTunnelCard
              v-for="(group, index) in tunnels"
              :key="group.id"
              :data-tunnel-id="group.id"
              :group="group"
              :index="index"
              :profile="profile"
              :alt-min="altMin"
              :alt-max="altMax"
              :total-distance-m="totalDistanceM"
              :selected="selectedTunnelIds.includes(group.id)"
              :can-merge="canMerge(group)"
              :previous-gap-m="previousGapM(group)"
              :locked="isTunnelShared(group)"
              @click="emit('select-tunnel', group.id)"
              @delete="emit('delete-tunnel', group.id)"
              @merge="emit('merge-tunnel', group.id)"
              @split="emit('split-tunnel', group.id)"
              @validate="emit('validate-tunnel', group.id)"
            />
          </template>

          <v-empty-state
            v-else-if="tunnelPreparing || tunnelPending"
            icon="mdi-cloud-search-outline"
            title="Détection des tunnels"
            :text="
              tunnelPreparing
                ? 'Analyse via le serveur hermes en cours…'
                : 'En attente dans la file de détection…'
            "
          />

          <v-empty-state
            v-else
            icon="mdi-tunnel-outline"
            title="Aucun tunnel"
            text="Aucun tunnel détecté via hermes. Créez-en un manuellement ou relancez la détection. La détection est indicative, notamment en zone urbaine dense."
          />
        </template>
      </div>

      <v-divider />

      <div class="alt-panel__footer">
        <template v-if="activeTab === 'climbs'">
          <v-btn
            block
            color="primary"
            variant="tonal"
            prepend-icon="mdi-plus"
            :disabled="creating"
            @click="emit('create')"
          >
            Créer une montée
          </v-btn>
        </template>

        <template v-else>
          <v-btn
            block
            color="primary"
            variant="tonal"
            prepend-icon="mdi-plus"
            :disabled="
              tunnelCreating ||
              tunnelPending ||
              tunnelLoading ||
              !canCreateTunnel
            "
            :title="
              canCreateTunnel
                ? 'Créer un tunnel'
                : 'Création manuelle disponible avec le profil de tunnels'
            "
            @click="emit('create-tunnel')"
          >
            Créer un tunnel
          </v-btn>
          <v-btn
            block
            variant="text"
            prepend-icon="mdi-refresh"
            :disabled="tunnelPending || tunnelCreating || tunnelLoading"
            @click="emit('relaunch-tunnels')"
          >
            Relancer la détection
          </v-btn>
        </template>
      </div>
    </div>
  </v-navigation-drawer>
</template>

<script setup lang="ts">
/**
 * Panneau gauche de la vue Altimétrie : deux onglets, **Tunnels** et
 * **Montées**. Chaque onglet garde le même fonctionnement : position sur la
 * trace complète, métriques, sélection synchronisée avec la carte et le widget.
 *
 * L'onglet Tunnels porte en tête les alertes de détection (erreur ou trace hors
 * couverture du dataset servi), puis les cartes et les actions de
 * fusion/séparation.
 */
import { computed, nextTick, ref, watch } from 'vue'
import AltimetrieClimbCard from './AltimetrieClimbCard.vue'
import AltimetrieTunnelCard from './AltimetrieTunnelCard.vue'
import type { AltimetrieClimb, AltimetrieProfilePoint } from '../../stores/altimetrie'
import type { TunnelGroup } from '../../stores/tunnels'
import type { TraceVariant } from '../../stores/traces'

const props = defineProps<{
  activeTab: 'climbs' | 'tunnels'
  /** Source analysée (principale ou alternative). */
  variant: TraceVariant
  /** Une trace alternative publiée existe : l'onglet source est proposé. */
  alternativePublished: boolean
  climbs: AltimetrieClimb[]
  profile: AltimetrieProfilePoint[]
  altMin: number
  altMax: number
  totalDistanceM: number
  selectedId: number | null
  /** Une création manuelle de montée est en cours : le bouton est verrouillé. */
  creating: boolean
  // ── Tunnels ────────────────────────────────────────────────────────
  tunnels: TunnelGroup[]
  selectedTunnelIds: string[]
  tunnelCount: number
  /** Une création manuelle de tunnel est en cours. */
  tunnelCreating: boolean
  /** Une préparation est en cours ou en file pour cette trace. */
  tunnelPending: boolean
  /** Le fichier de tunnels est en cours de chargement. */
  tunnelLoading: boolean
  /** La trace est la détection en cours. */
  tunnelPreparing: boolean
  /** Message d'erreur de la dernière détection, ou `null`. */
  tunnelError: string | null
  /** Trace hors de la couverture du dataset servi (session ou registre). */
  tunnelNotice: string | null
  /** Le widget de profil sait créer un tunnel (étape suivante). */
  canCreateTunnel: boolean
  mergeGapM: number
  /** Écart maximal pour proposer la fusion d'une montée avec la précédente. */
  climbMergeGapM: number
  /** Montées de l'alternative identiques à la principale (validation héritée). */
  sharedClimbIds: number[]
  /** Clés des groupes de tunnels partagés (`groupId`, ou id du tunnel isolé). */
  sharedTunnelKeys: string[]
}>()

const emit = defineEmits<{
  'update:activeTab': [tab: 'climbs' | 'tunnels']
  'update:variant': [variant: TraceVariant]
  select: [id: number]
  delete: [id: number]
  split: [id: number]
  merge: [id: number]
  /** Fusion avec la montée précédente de la liste. */
  'merge-adjacent': [id: number]
  /** Bascule le marqueur d'examen d'une montée. */
  validate: [id: number]
  create: []
  'select-tunnel': [id: string]
  'delete-tunnel': [id: string]
  'merge-tunnel': [id: string]
  'split-tunnel': [id: string]
  /** Bascule le marqueur d'examen d'un groupe de tunnels. */
  'validate-tunnel': [id: string]
  'create-tunnel': []
  'relaunch-tunnels': []
}>()

const listRef = ref<HTMLDivElement | null>(null)

/** v-model des onglets : la valeur appartient à la vue, pas au panneau. */
const tab = computed({
  get: () => props.activeTab,
  set: (value: string) => {
    emit('update:activeTab', value === 'tunnels' ? 'tunnels' : 'climbs')
  },
})

/** Clé d'identité d'un groupe : son `groupId`, ou l'id de son tronçon isolé. */
function tunnelGroupKey(group: TunnelGroup): string {
  return group.groupId ?? group.id
}

/** Le groupe est identique à celui de la trace principale. */
function isTunnelShared(group: TunnelGroup): boolean {
  return props.sharedTunnelKeys.includes(tunnelGroupKey(group))
}

/** Relaie le choix de source : la vue pilote le rechargement. */
function onSourceChange(value: unknown): void {
  const next: TraceVariant = value === 'alternative' ? 'alternative' : 'main'
  if (next === props.variant) return
  emit('update:variant', next)
}

/** Écart en mètres avec le groupe précédent, ou `null` pour le premier. */
function previousGapM(group: TunnelGroup): number | null {
  const index = props.tunnels.findIndex(candidate => candidate.id === group.id)
  if (index <= 0) return null
  return (group.startKm - props.tunnels[index - 1].endKm) * 1000
}

/** Fusion proposée seulement si l'écart est positif et sous le réglage. */
function canMerge(group: TunnelGroup): boolean {
  const gap = previousGapM(group)
  return gap !== null && gap >= 0 && gap <= props.mergeGapM
}

/** Écart en mètres avec la montée précédente, ou `null` pour la première. */
function previousClimbGapM(climb: AltimetrieClimb): number | null {
  const index = props.climbs.findIndex(candidate => candidate.id === climb.id)
  if (index <= 0) return null
  return (climb.startKm - props.climbs[index - 1].endKm) * 1000
}

/**
 * Fusion avec la montée précédente proposée si l'écart est positif et sous le
 * seuil. Réservée aux montées non séparées (un groupe séparé se refusionne par
 * l'action de groupe) et hors montées héritées de la principale — la fusion
 * modifierait aussi la montée voisine.
 */
function canMergeWithPrevious(climb: AltimetrieClimb): boolean {
  if (climb.isSeparated) return false
  const index = props.climbs.findIndex(candidate => candidate.id === climb.id)
  if (index <= 0) return false
  const previous = props.climbs[index - 1]
  if (
    props.sharedClimbIds.includes(climb.id) ||
    props.sharedClimbIds.includes(previous.id)
  ) {
    return false
  }
  const gap = (climb.startKm - previous.endKm) * 1000
  return gap >= 0 && gap <= props.climbMergeGapM
}

async function revealCard(selector: string): Promise<void> {
  await nextTick()
  const list = listRef.value
  if (!list) return

  const card = list.querySelector<HTMLElement>(selector)
  if (!card) return

  const listRect = list.getBoundingClientRect()
  const cardRect = card.getBoundingClientRect()
  const cardTop = cardRect.top - listRect.top + list.scrollTop
  const cardBottom = cardTop + cardRect.height
  const viewTop = list.scrollTop
  const viewBottom = viewTop + list.clientHeight
  const margin = 8

  if (cardTop < viewTop) {
    list.scrollTo({ top: Math.max(0, cardTop - margin), behavior: 'smooth' })
  } else if (cardBottom > viewBottom) {
    list.scrollTo({
      top: cardBottom - list.clientHeight + margin,
      behavior: 'smooth',
    })
  }
}

async function revealSelected(id: number | null): Promise<void> {
  if (id === null) return
  await revealCard(`[data-climb-id="${id}"]`)
}

async function revealSelectedTunnel(ids: string[]): Promise<void> {
  const id = ids[0]
  if (!id) return
  await revealCard(`[data-tunnel-id="${id}"]`)
}

watch(
  () => props.selectedId,
  id => {
    if (props.activeTab === 'climbs') void revealSelected(id)
  },
  { immediate: true, flush: 'post' },
)

watch(
  () => props.selectedTunnelIds.join('|'),
  () => {
    if (props.activeTab === 'tunnels') {
      void revealSelectedTunnel(props.selectedTunnelIds)
    }
  },
  { immediate: true, flush: 'post' },
)
</script>

<style scoped>
.alt-panel__body {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.alt-panel__tabs {
  flex: 0 0 auto;
}

/* Onglets de source : même rang que les onglets de domaine, au-dessus. */
.alt-panel__source-tabs {
  flex: 0 0 auto;
}

.alt-panel__list {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 12px;
}

/* Les cartes gardent leur hauteur naturelle : la liste déborde et défile
   au lieu de comprimer les cartes pour les faire tenir. */
.alt-panel__list > * {
  flex: 0 0 auto;
}

/* Le défilement appartient à la liste : les onglets et le pied restent fixes. */
.alt-panel :deep(.v-navigation-drawer__content) {
  overflow: hidden;
}

.alt-panel__footer {
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex: 0 0 auto;
  padding: 12px;
}
</style>
