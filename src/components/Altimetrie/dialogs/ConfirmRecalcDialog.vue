<template>
  <v-dialog
    :model-value="modelValue"
    max-width="520"
    persistent
    @update:model-value="emit('update:modelValue', $event)"
  >
    <v-card>
      <v-card-title class="d-flex align-center ga-2">
        <v-icon icon="mdi-calculator-variant-outline" color="warning" />
        <span>Recalculer la détection ?</span>
      </v-card-title>

      <v-card-text>
        <p v-if="diffs.length > 0">
          Ces réglages diffèrent de ceux qui ont produit l'analyse :
        </p>
        <div v-if="diffs.length > 0" class="recalc-diffs mb-3">
          <div
            v-for="diff in diffs"
            :key="diff.label"
            class="recalc-diff"
          >
            <span class="recalc-diff__label">{{ diff.label }}</span>
            <span class="recalc-diff__values">
              {{ diff.before }} → {{ diff.after }}
            </span>
          </div>
        </div>

        <p>
          La détection sera rejouée avec les paramètres actuels : montées,
          segments, pente maximale et D+ seront recalculés.
        </p>
        <p v-if="losesEdits" class="mt-2 text-warning">
          Les modifications de montées non enregistrées seront perdues.
        </p>
      </v-card-text>

      <v-card-actions>
        <v-btn variant="text" @click="emit('cancel')">Annuler</v-btn>
        <v-spacer />
        <v-btn color="warning" variant="flat" @click="emit('confirm')">
          Recalculer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Confirmation d'un recalcul explicite.
 *
 * Le dialogue est désormais systématique : il liste les réglages qui diffèrent
 * de ceux du fichier analysé (valeur du fichier → valeur courante), ce qui
 * explique pourquoi les montées, la pente maximale et le D+ changent. Il
 * rappelle aussi que les éditions de montées non enregistrées seront perdues.
 */
defineProps<{
  modelValue: boolean
  /** Réglages différents du fichier, déjà formatés pour l'affichage. */
  diffs: { label: string; before: string; after: string }[]
  /** Des montées éditées ne sont pas enregistrées. */
  losesEdits?: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  confirm: []
  cancel: []
}>()
</script>

<style scoped>
.recalc-diffs {
  border: 1px solid rgba(var(--v-theme-on-surface), 0.15);
  border-radius: 8px;
  padding: 4px 10px;
}

.recalc-diff {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  padding: 4px 0;
  font-size: 0.85rem;
}

.recalc-diff + .recalc-diff {
  border-top: 1px solid rgba(var(--v-theme-on-surface), 0.08);
}

.recalc-diff__label {
  color: rgba(var(--v-theme-on-surface), 0.7);
}

.recalc-diff__values {
  font-weight: 600;
  white-space: nowrap;
}
</style>
