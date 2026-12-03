<template>
  <v-dialog v-model="store.startPromptOpen" max-width="480" persistent>
    <v-card>
      <v-card-title class="d-flex align-center text-h6">
        <v-icon icon="mdi-server-network-off" color="orange" class="mr-2" />
        Tailscale n'est pas connecté
      </v-card-title>
      <v-card-text>
        Le serveur hermes n'est joignable que par le réseau privé
        <b>Tailscale</b>. Voulez-vous démarrer Tailscale maintenant ?
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" :disabled="store.busy" @click="store.dismissStart()">
          Ignorer
        </v-btn>
        <v-btn
          color="primary"
          variant="flat"
          :loading="store.busy"
          @click="store.confirmStart()"
        >
          Démarrer
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>

  <v-dialog v-model="store.stopPromptOpen" max-width="640" persistent>
    <v-card>
      <v-card-title class="d-flex align-center text-h6">
        <v-icon icon="mdi-server-network" color="green" class="mr-2" />
        Quitter VisuGPS2
      </v-card-title>
      <v-card-text>
        Tailscale est connecté. Voulez-vous l'arrêter avant de quitter
        l'application ?
      </v-card-text>
      <v-card-actions class="flex-wrap">
        <v-spacer />
        <v-btn variant="text" :disabled="store.busy" @click="store.cancelExit()">
          Annuler
        </v-btn>
        <v-btn
          color="warning"
          variant="text"
          :disabled="store.busy"
          @click="store.exitWithoutStopping()"
        >
          Quitter sans arrêter
        </v-btn>
        <v-btn
          color="error"
          variant="flat"
          :loading="store.busy"
          @click="store.confirmStopAndExit()"
        >
          Arrêter et quitter
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>

  <v-dialog v-model="store.exitErrorOpen" max-width="520" persistent>
    <v-card>
      <v-card-title class="d-flex align-center text-h6">
        <v-icon icon="mdi-server-network-off" color="red" class="mr-2" />
        Arrêt de Tailscale impossible
      </v-card-title>
      <v-card-text>
        {{ store.lastError ?? "Tailscale n'a pas pu être arrêté." }}
        <div class="mt-3">
          Vous pouvez rester dans l'application pour réessayer, ou quitter
          quand même.
        </div>
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" @click="store.stayOnExitError()">
          Rester
        </v-btn>
        <v-btn color="error" variant="flat" @click="store.exitAnyway()">
          Quitter quand même
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup lang="ts">
/**
 * Modales globales du pilotage Tailscale.
 *
 * Monté une seule fois dans `App.vue` : les trois dialogues sont pilotés par
 * le store `tailscale`, qui décide à l'exécution lequel doit apparaître.
 */
import { useTailscaleStore } from '../../stores/tailscale'

const store = useTailscaleStore()
</script>
