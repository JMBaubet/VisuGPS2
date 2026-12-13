<script setup lang="ts">
// Navigateur de catalogue d'étiquettes pour le paramètre de type `label`.
//
// Même présentation que le sélecteur de la vue Étiquettes : fil d'Ariane,
// dossiers, liste verticale des `*__center.svg` affichés à 100 % et sélection
// courante. Valeur stockée : `dossier|base`, ou "" pour « Aucune ». Le set
// Distance (`...Distance.etiquette`) ne propose que les bases `km-*`.
import { computed, onMounted, ref } from 'vue'
import type { SettingDefinition } from '../../stores/settings'
import { useLabelsStore } from '../../stores/labels'

const props = defineProps<{
  def: SettingDefinition
  modelValue: string
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
}>()

const labelsStore = useLabelsStore()

/** Dossier affiché dans le catalogue (`''` = racine). */
const currentFolder = ref('')

/** Le set Distance n'accepte que les modèles `km-*` ; les autres les excluent. */
const includeKm = computed(() => props.def.path.includes('.Distance.'))

function entryKey(folder: string, base: string): string {
  return `${folder}|${base}`
}

/** Entrées du catalogue éligibles à ce paramètre. */
const items = computed(() =>
  (labelsStore.catalog?.labels ?? []).filter(entry =>
    includeKm.value ? entry.base.startsWith('km-') : !entry.base.startsWith('km'),
  ),
)

const entries = computed(() =>
  items.value.filter(entry => entry.folder === currentFolder.value),
)

function parentOf(folder: string): string {
  const index = folder.lastIndexOf('/')
  return index === -1 ? '' : folder.slice(0, index)
}

const crumbs = computed(() => {
  const parts = currentFolder.value.split('/').filter(Boolean)
  const out: { label: string; path: string }[] = []
  let acc = ''
  for (const part of parts) {
    acc = acc ? `${acc}/${part}` : part
    out.push({ label: part, path: acc })
  }
  return out
})

const childFolders = computed(() => {
  const base = currentFolder.value
  const prefix = base ? `${base}/` : ''
  const seen = new Set<string>()
  const out: { name: string; path: string }[] = []
  for (const item of items.value) {
    if (item.folder === base || !item.folder.startsWith(prefix)) continue
    const name = item.folder.slice(prefix.length).split('/')[0]
    if (!name || seen.has(name)) continue
    seen.add(name)
    out.push({ name, path: prefix ? `${prefix}${name}` : name })
  }
  out.sort((a, b) => a.name.localeCompare(b.name))
  return out
})

const selectedValue = computed(() => props.modelValue ?? '')
const selectedEntry = computed(
  () => items.value.find(e => entryKey(e.folder, e.base) === selectedValue.value) ?? null,
)

onMounted(async () => {
  await labelsStore.loadCatalog()
  // Ouvre directement le dossier de l'étiquette déjà sélectionnée.
  if (selectedEntry.value) currentFolder.value = selectedEntry.value.folder
})
</script>

<template>
  <div class="label-picker">
    <header class="picker-header">
      <v-btn
        icon
        size="x-small"
        variant="text"
        :disabled="!currentFolder"
        title="Dossier parent"
        @click="currentFolder = parentOf(currentFolder)"
      >
        <v-icon>mdi-arrow-up</v-icon>
      </v-btn>
      <nav class="crumbs">
        <button type="button" class="crumb" @click="currentFolder = ''">
          Étiquettes
        </button>
        <template v-for="crumb in crumbs" :key="crumb.path">
          <span class="crumb-sep">/</span>
          <button type="button" class="crumb" @click="currentFolder = crumb.path">
            {{ crumb.label }}
          </button>
        </template>
      </nav>
      <v-btn
        icon
        size="x-small"
        variant="text"
        title="Recharger le catalogue"
        @click="labelsStore.loadCatalog(true)"
      >
        <v-icon>mdi-refresh</v-icon>
      </v-btn>
    </header>

    <div v-if="childFolders.length" class="folder-row">
      <v-btn
        v-for="folder in childFolders"
        :key="folder.path"
        size="x-small"
        variant="text"
        prepend-icon="mdi-folder"
        @click="currentFolder = folder.path"
      >
        {{ folder.name }}
      </v-btn>
    </div>

    <div class="entry-list">
      <button
        type="button"
        class="entry entry-none"
        :class="{ 'entry-selected': selectedValue === '' }"
        @click="emit('update:modelValue', '')"
      >
        <span class="entry-name">Aucune</span>
      </button>

      <button
        v-for="entry in entries"
        :key="entryKey(entry.folder, entry.base)"
        type="button"
        class="entry"
        :class="{ 'entry-selected': selectedValue === entryKey(entry.folder, entry.base) }"
        :title="entry.base"
        @click="emit('update:modelValue', entryKey(entry.folder, entry.base))"
      >
        <span class="entry-svg" v-html="entry.svg" />
      </button>

      <p v-if="!labelsStore.catalogLoaded" class="empty">
        Chargement du catalogue…
      </p>
      <p v-else-if="entries.length === 0" class="empty">
        Aucune étiquette dans ce dossier.
      </p>
    </div>

    <p class="hint">
      {{
        selectedEntry
          ? `Étiquette retenue : ${selectedEntry.base}`
          : 'Aucune étiquette sélectionnée.'
      }}
    </p>
  </div>
</template>

<style scoped>
.label-picker {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.picker-header {
  display: flex;
  align-items: center;
  gap: 2px;
}
.crumbs {
  display: flex;
  align-items: center;
  flex: 1 1 auto;
  min-width: 0;
  overflow-x: auto;
  white-space: nowrap;
  scrollbar-width: none;
}
.crumbs::-webkit-scrollbar {
  display: none;
}
.crumb {
  background: none;
  border: none;
  color: rgb(var(--v-theme-primary));
  font-size: 12px;
  cursor: pointer;
  padding: 2px 4px;
}
.crumb:hover {
  text-decoration: underline;
}
.crumb-sep {
  opacity: 0.5;
  font-size: 12px;
}
.folder-row {
  display: flex;
  flex-wrap: wrap;
  gap: 0;
}
.entry-list {
  max-height: 240px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding-right: 4px;
  scrollbar-width: thin;
  scrollbar-color: rgba(var(--v-theme-on-surface), 0.35) transparent;
}
.entry-list::-webkit-scrollbar {
  width: 8px;
}
.entry-list::-webkit-scrollbar-thumb {
  background: rgba(var(--v-theme-on-surface), 0.35);
  border-radius: 4px;
}
.entry {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 4px 6px;
  background: rgba(var(--v-theme-on-surface), 0.04);
  border: 1px solid transparent;
  border-radius: 6px;
  cursor: pointer;
}
.entry:hover {
  background: rgba(var(--v-theme-on-surface), 0.08);
}
.entry-selected {
  border-color: rgb(var(--v-theme-primary));
  background: rgba(var(--v-theme-primary), 0.14);
}
.entry-svg {
  flex: 0 0 auto;
  width: 100%;
  height: 72px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.entry-svg :deep(svg) {
  display: block;
}
.entry-none {
  min-height: 30px;
}
.entry-name {
  font-size: 12px;
  color: rgb(var(--v-theme-on-surface));
}
.empty {
  margin: 0;
  font-size: 11px;
  opacity: 0.6;
}
.hint {
  margin: 0;
  font-size: 11px;
  opacity: 0.7;
}
</style>
