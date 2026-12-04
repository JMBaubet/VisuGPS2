<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon
          :icon="isApply ? 'mdi-content-save-check' : 'mdi-alert'"
          :color="isApply ? 'success' : 'warning'"
        />
        <span>
          {{
            isApply
              ? 'Écrire le GPX avant de quitter ?'
              : 'Anomalies non traitées'
          }}
        </span>
      </v-card-title>

      <v-card-text>
        <template v-if="isApply">
          <p>
            Le fichier GPX sera réécrit à la sortie — l'original reste conservé
            en <code>.gpx.orig</code> — et la trace sera marquée auditée.
          </p>
          <p class="mt-2">
            Les analyses (communes, altimétrie, tunnels, passages multiples)
            seront recalculées sur ce nouveau fichier.
          </p>
          <p v-if="pct > 0" class="mt-2 text-warning">
            L'édition 3D en cours (<b>{{ pct }} %</b>) sera perdue : les
            keyframes des deux ratios seront supprimés.
          </p>
          <p v-if="hasAlternative" class="mt-2 text-warning">
            La trace alternative et ses analyses (communes, montées, tunnels,
            multiride) seront supprimées.
          </p>
        </template>

        <template v-else>
          <p>
            <b>{{ pendingCount ?? 0 }}</b> anomalie(s) restent à traiter : le
            fichier GPX ne sera pas réécrit.
          </p>
          <p class="mt-2">
            En quittant, la trace repassera à auditer. L'édition 3D sera
            bloquée et les analyses (communes, altimétrie, tunnels) seront
            invalidées sur le GPX appliqué.
          </p>
          <p class="mt-2">
            Le travail reste archivé : il sera restitué à la prochaine ouverture
            de la vue.
          </p>
          <p v-if="hasAlternative" class="mt-2 text-warning">
            La trace alternative et ses analyses (communes, montées, tunnels,
            multiride) seront supprimées.
          </p>
        </template>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" @click="emit('cancel')">
          Rester
        </v-btn>
        <v-spacer />
        <v-btn
          v-if="isApply"
          color="success"
          variant="flat"
          @click="emit('confirm')"
        >
          Appliquer et quitter
        </v-btn>
        <v-btn
          v-else
          color="warning"
          variant="flat"
          @click="emit('confirm')"
        >
          Quitter sans appliquer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation de sortie de la vue Audit.
 *
 * Deux modes, décidés par `Audit.vue` :
 * - `apply` : du travail est applicable. L'écriture du GPX est **automatique**
 *   à la sortie ; le dialogue n'apparaît que pour annoncer la perte des
 *   keyframes d'édition 3D (il n'est donc jamais ouvert sans édition en cours) ;
 * - `revert` : des anomalies restent à traiter sur une trace déjà validée. La
 *   sortie repasse la trace à auditer et invalide les analyses calculées sur le
 *   GPX appliqué — action destructive, d'où la confirmation.
 *
 * Le travail est archivé au fil des gestes : quitter ne perd rien.
 */
import { computed } from 'vue'

const props = defineProps<{
  modelValue: boolean
  /** Nature de la sortie confirmée. */
  mode: 'apply' | 'revert'
  /** Anomalies restant à traiter (mode `revert`). */
  pendingCount?: number
  /** Taux de segments verrouillés (0..1), pour l'avertissement 3D. */
  editionRatio?: number
  /** Une trace alternative sera supprimée par la sortie. */
  hasAlternative?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
}>()

const isApply = computed(() => props.mode === 'apply')

/** Pourcentage d'édition 3D réalisé, arrondi et borné. */
const pct = computed(() => {
  const ratio = props.editionRatio ?? 0
  return Math.round(Math.min(1, Math.max(0, ratio)) * 100)
})
</script>
