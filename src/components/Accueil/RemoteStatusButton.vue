<script setup lang="ts">
import { useRemoteStore } from '../../stores/remote'
import { useRemoteStatusIcon } from '../../composables/useRemoteStatusIcon'
import RemoteDialog from '../Remote/RemoteDialog.vue'

const remoteStore = useRemoteStore()
const display = useRemoteStatusIcon()

function onClick(): void {
  remoteStore.openDialog()
}
</script>

<template>
  <v-tooltip location="bottom end" :open-delay="300" max-width="380">
    <template #activator="{ props }">
      <v-btn
        v-bind="props"
        variant="text"
        density="comfortable"
        slim
        :aria-label="display.tooltip"
        @click="onClick"
      >
        <v-icon :color="display.color">mdi-remote</v-icon>
      </v-btn>
    </template>
    <div>{{ display.tooltip }}</div>
  </v-tooltip>

  <RemoteDialog />
</template>
