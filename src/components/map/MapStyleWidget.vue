<template>
  <div class="map-style-widget">
    <v-menu location="bottom end" :close-on-content-click="false">
      <template #activator="{ props: activatorProps }">
        <v-btn
          v-bind="activatorProps"
          class="map-style-widget__btn"
          icon="mdi-palette-outline"
          size="small"
          color="surface"
          elevation="2"
          title="Style de la carte"
        />
      </template>

      <v-card min-width="240" class="py-1">
        <div class="text-caption text-medium-emphasis px-4 pt-1">Fond de carte</div>
        <v-list density="compact" nav>
          <v-list-item
            v-for="option in MAP_STYLE_OPTIONS"
            :key="option.id"
            :active="option.id === styleId"
            @click="selectStyle(option.id)"
          >
            <v-list-item-title>{{ option.label }}</v-list-item-title>
            <template #append>
              <v-icon
                v-if="option.id === styleId"
                icon="mdi-check"
                size="small"
              />
            </template>
          </v-list-item>
        </v-list>

        <v-divider class="my-1" />

        <div class="px-2">
          <v-switch
            :model-value="mode3D"
            label="Relief 3D"
            color="primary"
            density="compact"
            hide-details
            inset
            @update:model-value="setMode3D"
          />
          <v-switch
            v-if="slope"
            :model-value="colorerPentes"
            label="Colorer les pentes"
            color="primary"
            density="compact"
            hide-details
            inset
            @update:model-value="setColorerPentes"
          />
        </div>
      </v-card>
    </v-menu>
  </div>
</template>

<script setup lang="ts">
/**
 * Widget de style de carte, partagé par les vues Audit, Multiride, Altimétrie
 * et Météo.
 *
 * Il est posé à gauche de la boussole (coin supérieur droit). Il lit et écrit
 * lui-même les réglages de la vue — `Carte.Style.<vue>.style` et `.mode3D` —
 * sans emit : les cartes observent les réglages et appliquent le changement.
 * En Altimétrie, il porte aussi la bascule `colorerPentes`.
 */
import { computed } from 'vue'
import { useSettingsStore } from '../../stores/settings'
import {
  DEFAULT_MAP_STYLE_ID,
  MAP_STYLE_OPTIONS,
} from '../../utils/mapStyles'

const props = withDefaults(
  defineProps<{
    /** Vue propriétaire du widget : choisit le jeu de réglages. */
    view: 'audit' | 'multiride' | 'altimetrie' | 'weather'
    /** Altimétrie : proposer la bascule « colorer les pentes ». */
    slope?: boolean
  }>(),
  { slope: false },
)

const settingsStore = useSettingsStore()

const stylePath = computed(() => `Carte.Style.${props.view}.style`)
const mode3DPath = computed(() => `Carte.Style.${props.view}.mode3D`)
const SLOPE_PATH = 'Altimetrie.Visualisation.colorerPentes'

/** Valeur persistée d'un paramètre, ou repli si les réglages ne sont pas chargés. */
function valueOf(path: string, fallback: unknown): unknown {
  return settingsStore.getParamDef(path)?.value ?? fallback
}

const styleId = computed(() => {
  const value = valueOf(stylePath.value, DEFAULT_MAP_STYLE_ID)
  return typeof value === 'string' ? value : DEFAULT_MAP_STYLE_ID
})

const mode3D = computed(() => valueOf(mode3DPath.value, false) === true)

const colorerPentes = computed(() => valueOf(SLOPE_PATH, true) !== false)

/** Persiste un réglage ; l'échec est déjà journalisé par le store. */
async function persist(path: string, value: unknown): Promise<void> {
  try {
    await settingsStore.updateSetting(path, value)
  } catch {
    /* le store a journalisé l'échec */
  }
}

function selectStyle(id: string): void {
  if (id === styleId.value) return
  void persist(stylePath.value, id)
}

function setMode3D(value: unknown): void {
  void persist(mode3DPath.value, value === true)
}

function setColorerPentes(value: unknown): void {
  void persist(SLOPE_PATH, value === true)
}
</script>

<style scoped>
/* Posé à gauche de la NavigationControl de Mapbox (top-right, marge 10 px,
   largeur ≈ 29 px). */
.map-style-widget {
  position: absolute;
  top: 10px;
  right: 48px;
  z-index: 6;
}
</style>
