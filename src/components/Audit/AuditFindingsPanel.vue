<template>
  <v-navigation-drawer permanent width="360" class="py-1">
    <div class="audit-findings">
      <div class="audit-findings-list">
        <v-list v-if="findings.length > 0"  nav>
          <v-list-item
            v-for="f in findings"
            :key="f.id"
            :active="f.id === selectedId"
            class="audit-finding"
            :class="{ 'audit-finding--selected': f.id === selectedId }"
            @click="emit('select', f.id)"
          >
            <template #prepend>
              <v-icon
                :icon="f.kind === 'rp' ? 'mdi-rotate-360' : 'mdi-swap-horizontal'"
                :color="kindColor(f)"
              />
            </template>

            <v-list-item-title>{{ f.label }}</v-list-item-title>
            <v-list-item-subtitle>{{ f.summary }}</v-list-item-subtitle>

            <ProfileSparkline
              class="mt-1"
              :profile="profileData.profile"
              :ranges="profileRanges(f)"
              :total-distance-m="profileData.totalM"
            />

            <template #append>
              <v-chip :color="statusColor(f)" size="x-small" variant="tonal">
                {{ statusText(f) }}
              </v-chip>
            </template>
          </v-list-item>
        </v-list>

        <v-empty-state
          v-else
          icon="mdi-check-circle"
          title="Aucune anomalie"
          text="La trace est propre."
        />
      </div>

      <v-divider />

      <AuditSynthesis :findings="findings" :total-distance-m="totalDistanceM" />
    </div>
  </v-navigation-drawer>
</template>

<script setup lang="ts">
/**
 * Liste latérale des anomalies détectées, avec leur statut
 * (« À traiter », « Faux positif », « Points supprimés », « Routage… »).
 *
 * La sélection d'une ligne remonte au parent, qui la publie dans le store ;
 * le panneau d'action et la carte s'y synchronisent.
 */
import { computed } from 'vue'
import { useAuditStore, type Finding } from '../../stores/audit'
import {
  cumulativeDistances,
  fromGeoPoints,
  type ProfileRange,
} from '../../utils/altitudeProfile'
import { AUDIT_COLORS } from './auditMapLayers'
import ProfileSparkline from '../ProfileSparkline.vue'
import AuditSynthesis from './AuditSynthesis.vue'

const auditStore = useAuditStore()

defineProps<{
  findings: Finding[]
  selectedId: string | null
  totalDistanceM: number
}>()

const emit = defineEmits<{
  select: [findingId: string]
}>()

/**
 * Profil altimétrique **brut** de la trace de travail : altitudes des points
 * (sans lissage) et distances cumulées 2D, recalculés après chaque correction.
 */
const profileData = computed(() => {
  const points = auditStore.working
  const distances = cumulativeDistances(points)
  return {
    distances,
    profile: fromGeoPoints(points, distances),
    totalM: distances[distances.length - 1] ?? 0,
  }
})

/**
 * Couleur de la plage d'une anomalie : l'aperçu de routage en cours prime pour
 * l'anomalie sélectionnée (violet commun, violet clair/sombre selon le profil),
 * sinon la couleur d'état — bleu faux positif, gris suppression, rouge à traiter.
 */
function rangeColor(f: Finding): string {
  const preview =
    f.id === auditStore.selectedFindingId ? auditStore.routePreview : null
  if (preview) {
    if (preview.identical) return AUDIT_COLORS.route
    return preview.profile === 'cycling-road'
      ? AUDIT_COLORS.routeBike
      : AUDIT_COLORS.routeCar
  }
  if (f.status === 'fp') return AUDIT_COLORS.fp
  if (f.status === 'corrected') {
    if (f.correction === 'delete') return AUDIT_COLORS.orig
    return f.correction === 'route-bike'
      ? AUDIT_COLORS.routeBike
      : AUDIT_COLORS.routeCar
  }
  return AUDIT_COLORS.warn
}

/** Plages d'une anomalie : emprise, et cœur d'une boucle plus soutenu. */
function profileRanges(f: Finding): ProfileRange[] {
  const { distances } = profileData.value
  const color = rangeColor(f)
  const ranges: ProfileRange[] = []
  const extent = f.parts[0]
  if (extent) {
    ranges.push({
      startM: distances[extent.s] ?? 0,
      endM: distances[extent.e] ?? 0,
      color,
    })
  }
  const core = f.parts[1]
  if (core) {
    ranges.push({
      startM: distances[core.s] ?? 0,
      endM: distances[core.e] ?? 0,
      color,
      strong: true,
    })
  }
  return ranges
}

function kindColor(f: Finding): string {
  if (f.status === 'fp') return 'info'
  if (f.status === 'corrected') return 'success'
  return f.kind === 'rp' ? 'warning' : 'error'
}

function statusColor(f: Finding): string {
  if (f.status === 'fp') return 'warning'
  if (f.status === 'corrected') return 'success'
  return 'error'
}

function statusText(f: Finding): string {
  if (f.status === 'pending') return 'À traiter'
  if (f.status === 'fp') return 'Faux positif'
  if (f.correction === 'delete') return 'Points supprimés'
  if (f.correction === 'route-car') return 'Routage voiture'
  if (f.correction === 'route-bike') return 'Routage vélo'
  return 'Corrigé'
}
</script>

<style scoped>
.audit-findings {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.audit-findings-list {
  flex: 1;
  overflow-y: auto;
  min-height: 0;
}

/* Même présentation que les cartes d'Altimétrie : cadre par défaut, violet à
   la sélection. */
.audit-finding {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.45);
  border-radius: 8px;
  margin: 4px 8px;
  padding: 8px 10px;
}

.audit-finding:hover {
  border-color: rgba(156, 39, 176, 0.55);
}

.audit-finding--selected {
  border-color: #9c27b0;
  background: rgba(156, 39, 176, 0.08);
}
</style>
