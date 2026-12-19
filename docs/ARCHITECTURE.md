# Architecture du Template

> Documentation technique détaillée de l'architecture du projet

## Vue d'ensemble

Ce template suit une architecture en couches séparant clairement les responsabilités :

```
┌─────────────────────────────────────────────┐
│           Vue 3 + Vuetify (UI)             │
├─────────────────────────────────────────────┤
│        Vue Router (Navigation)              │
├─────────────────────────────────────────────┤
│      Pinia (State Management)               │
├─────────────────────────────────────────────┤
│       Tauri API (Bridge)                    │
├─────────────────────────────────────────────┤
│      Rust Backend (Tauri Core)              │
└─────────────────────────────────────────────┘
```

## Couche Frontend (Vue 3)

### Point d'entrée : `src/main.ts`

```typescript
import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import { pinia } from './stores'
import vuetify from './plugins/vuetify'

createApp(App)
  .use(router)      // Navigation
  .use(pinia)       // State management
  .use(vuetify)     // UI components
  .mount('#app')
```

**Ordre d'initialisation important** :
1. Router (pour que les stores puissent l'utiliser)
2. Pinia (pour que les composants puissent accéder aux stores)
3. Vuetify (pour les composants UI)

### Layout principal : `src/App.vue`

Structure :
```
App.vue
├── v-app (racine Vuetify avec thème)
│   └── v-main
│       └── <router-view /> (pages dynamiques)
```

Responsabilités :
- Fournir le layout global avec thème
- Détecter le label de la fenêtre courante
- Router vers le composant approprié (Accueil vs ScreenBis)
- Charger les informations de displays (écrans)
- Ouvrir la fenêtre secondaire si dual-screen détecté
- Synchroniser le thème entre fenêtres

**Détection multi-fenêtres** :
```typescript
const currentWindow = getCurrentWindow()
if (currentWindow.label === 'screen-bis') {
  // Naviguer vers ScreenBis pour la fenêtre secondaire
  await router.replace({ name: 'screenBis' })
}
```

## Couche de navigation (Vue Router)

### Configuration : `src/router/index.ts`

```typescript
const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'accueil', component: Accueil },
    { path: '/visualisation', name: 'visualisation', component: Visualisation },
    { path: '/edition-camera', name: 'editionCamera', component: EditionCamera },
    { path: '/audit', name: 'audit', component: () => import('../views/Audit.vue') },
    { path: '/multiride', name: 'multiride', component: () => import('../views/Multiride.vue') },
    { path: '/altimetrie', name: 'altimetrie', component: () => import('../views/Altimetrie.vue') },
    { path: '/screen-bis', name: 'screenBis', component: ScreenBis }
  ]
})
```

**Stratégie de routing** :
- `createWebHistory()` : URLs propres sans `#`
- Navigation par `name` recommandée (plus stable que `path`)
- 7 routes : `accueil`, `visualisation`, `editionCamera`, `audit`, `multiride`, `altimetrie`, `screenBis`
- Les routes `audit`, `multiride` et `altimetrie` sont en **lazy loading** (les autres sont chargées statiquement) : Mapbox GL ne doit pas alourdir le bundle principal au démarrage.

**Ajout de routes** :
```typescript
{
  path: '/nouvelle-page',
  name: 'nouvelle-page',
  component: () => import('../views/NouvellePage.vue'),
  meta: { requiresAuth: true } // métadonnées optionnelles
}
```

## Couche de gestion d'état (Pinia)

### Configuration : `src/stores/index.ts`

```typescript
import { createPinia } from 'pinia'
export const pinia = createPinia()
```

### Pattern Setup Store : `src/stores/app.ts`

```typescript
export const useAppStore = defineStore('app', () => {
  // State (reactive)
  const isDarkMode = ref(false)

  // Getters (computed)
  const theme = computed(() => isDarkMode.value ? 'dark' : 'light')

  // Actions (functions)
  function toggleDarkMode() {
    isDarkMode.value = !isDarkMode.value
  }

  // Exposition publique
  return { isDarkMode, theme, toggleDarkMode }
})
```

**Avantages du Setup Store** :
- Plus proche de la Composition API
- TypeScript inference automatique
- Plus flexible pour la logique complexe
- Meilleure performance

**Architecture d'un store** :
```
Store
├── State (ref)
├── Getters (computed)
├── Actions (functions)
└── Return (API publique)
```

## Couche UI (Vuetify)

### Configuration : `src/plugins/vuetify.ts`

```typescript
export default createVuetify({
  components,      // Tous les composants Vuetify
  directives,      // Toutes les directives
  icons: { mdi },  // Material Design Icons
  theme: {
    defaultTheme: 'light',
    themes: { light: {...}, dark: {...} }
  }
})
```

**Auto-import** via `vite-plugin-vuetify` :
- Pas besoin d'importer les composants `v-*`
- Tree-shaking automatique en production
- Meilleure DX (Developer Experience)

**Thèmes** :
- Définition dans `vuetify.ts`
- Application via `<v-app :theme="appStore.theme">`
- Changement dynamique via store

## Couche Build (Vite)

### Configuration : `vite.config.ts`

```typescript
export default defineConfig({
  plugins: [
    vue(),                         // Support Vue 3
    vuetify({ autoImport: true })  // Auto-import Vuetify
  ],
  server: {
    port: 1420,        // Port du dev server
    strictPort: true   // Erreur si port occupé
  },
  envPrefix: ['VITE_', 'TAURI_'],  // Variables d'env accessibles
  build: {
    target: ['es2021', 'chrome100', 'safari13'],  // Cibles de compilation
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_DEBUG
  }
})
```

**Processus de build** :
```
Dev:   Vite Dev Server (port 1420) → Tauri → Fenêtre native
Build: Vite Build → dist/ → Tauri Build → Executable
```

## Couche Desktop (Tauri)

### Configuration : `src-tauri/tauri.conf.json` (Tauri v2)

```json
{
  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devUrl": "http://localhost:1420",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [
      { "label": "main", "title": "VisuGPS2", "width": 800, "height": 600, "resizable": false, "maximizable": false, "closable": false },
      { "label": "screen-bis", "width": 8, "height": 6, "visible": false, "closable": false }
    ],
    "security": { "csp": null }
  },
  "bundle": {
    "resources": ["settings.default.toml"]
  }
}
```

**Spécificités Tauri v2** :
- `devUrl`/`frontendDist` (et non `devPath`/`distDir` comme en v1)
- Section `app` (et non `tauri`)
- Permissions gérées via `capabilities/default.json` (et non `allowlist`)

### Backend Rust : `src-tauri/src/lib.rs`

```rust
mod display;  // Module séparé pour les displays

use tauri::Manager;
use display::get_displays;

#[tauri::command]
async fn open_second_window(app: tauri::AppHandle) -> Result<(), String> {
    // Logique pour ouvrir une fenêtre secondaire
    // ...
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            // 131 commandes : voir COMMANDS.md pour le catalogue complet
            exit_app, get_displays, open_second_window, close_second_window,
            gestionMode::*, settings::*, import_gpx::*, gpx_audit::commands::*,
            gpx_multiride::commands::*, gpx_communes::commands::*,
            gpx_altimetrie::commands::*, gpx_tunnels::commands::*, osm::commands::*
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

**Architecture modulaire Rust** :

Pour garder le code Rust maintenable, les fonctionnalités sont organisées en modules:

- `lib.rs` : Point d'entrée, orchestration, commandes de fenêtres
- `display.rs` : Détection des écrans (macOS NSScreen, Windows Tauri)
- `gestionMode.rs` : Gestion des modes d'exécution (CRUD, sélection, fichier `.env`)
- `settings.rs` : Système de paramètres de configuration (TOML, chiffrement des secrets)
- `import_gpx.rs` : Import de fichiers GPX (parsing, statistiques, registre de traces, points avec distance cumulée, persistance des keyframes)
- `gpx_audit/` : Module Audit GPX (détection AR/RP, corrections, export, commandes Tauri) — voir § « Audit GPX » ci-dessous
- `gpx_multiride/` : Module Multiride (détection des portions parcourues plusieurs fois, ajustements, fichier de description) — voir § « Passage multiples » ci-dessous
- `gpx_communes/` : Module Communes (croisement avec les limites administratives OSM par le serveur hermes, lissage client et description des passages) — voir § « Détection des communes » ci-dessous
- `gpx_altimetrie/` : Module Altimétrie (profil lissé, segments de pente, détection et reconstruction des montées) — voir § « Altimétrie » ci-dessous
- `gpx_tunnels/` : Module Tunnels (matching OSM, acquisition Geofabrik, portails, édition) — voir § « Tunnels et gestion des données OSM » ci-dessous
- `osm/` : Gestion partagée des données OSM (inventaire des PBF, dates de génération, catalogue, géométries, commandes) — voir le même §
- `trace_info.rs` : Agrégation **en lecture seule** des artefacts d'une trace pour le volet Info de la carte (compteurs d'audit et de passages multiples, montées, profil sous-échantillonné, communes) — voir § « Informations de circuit » ci-dessous

Chaque module peut être étendu sans surcharger `lib.rs`.

**Communication Frontend ↔ Backend** :

Frontend (TypeScript) :
```typescript
import { invoke } from '@tauri-apps/api/core'
const result = await invoke<string>('my_command', { arg: 'value' })
```

Backend (Rust) :
```rust
#[tauri::command]
fn my_command(arg: String) -> String {
    format!("Processed: {}", arg)
}
```

**Communication Inter-fenêtres** :

Les fenêtres communiquent via le système d'événements Tauri :

Frontend (TypeScript) :
```typescript
import { emit, listen } from '@tauri-apps/api/event'

// Émettre un événement
await emit('event-name', { payload: 'data' })

// Écouter un événement
const unlisten = await listen<T>('event-name', (event) => {
  console.log(event.payload)
})
```

Exemple : Synchronisation du thème dark/light entre fenêtres :
```typescript
// Émission depuis appStore
emit('theme-changed', isDarkMode.value)

// Écoute dans les fenêtres
listen<boolean>('theme-changed', (event) => {
  isDarkMode.value = event.payload
})
```

## Structure des dossiers

### `src/` - Code source frontend

```
src/
├── router/           # Configuration du routing
│   └── index.ts
├── stores/           # Stores Pinia (state management)
│   ├── index.ts      # Configuration
│   ├── app.ts        # Store applicatif (thème, displays, modes d'exécution)
│   ├── settings.ts   # Store des paramètres de configuration
│   ├── tailscale.ts  # Store du pilotage Tailscale (statut, démarrage, sortie)
│   ├── remote.ts     # Store de la télécommande (état serveur, messages, instantané)
│   ├── traces.ts     # Store des traces GPX importées
│   ├── keyframes.ts  # Store de persistance des keyframes (loadKeyframes, saveKeyframes, clearKeyframes)
│   ├── edition.ts    # Store de la vue d'édition caméra (trace, lecture, keyframes)
│   ├── audit.ts      # Store du module Audit GPX (détection, archive, corrections)
│   ├── multiride.ts  # Store du module Multiride (détection, ajustements, validation)
│   ├── communes.ts   # Store des communes traversées (file d'attente, consultation)
│   ├── altimetrie.ts # Store Altimétrie (analyse, montées, édition, sauvegarde)
│   ├── tunnels.ts    # Store Tunnels (fichier, édition, file d'attente)
│   ├── osm.ts        # Store gestion OSM (inventaire, catalogue, aperçu carte)
│   └── ui.ts         # Store des notifications (snackbar)
├── algorithms/       # Logique métier isolée, sans dépendance UI
│   ├── keyframeGenerator.ts  # Génération + interpolation des keyframes caméra (simple + délégation frustum)
│   ├── frustum.ts            # Algorithme de frustum (spec §3.3) — placement récursif par visibilité
│   ├── headingChanges.ts     # Analyse des changements de cap entre keyframes (Δcap, sens, taux °/km, couleur MD)
│   └── segmentBounds.ts      # Bornes de segment le long d'une trace : accrochage au point / sur la trace, ordre, km, découpe
├── utils/            # Fonctions utilitaires (named exports)
│   ├── format.ts     # Helpers de formatage (distance, élévation, durée)
│   ├── geo.ts        # Utilitaires géographiques (Haversine, bearing, cap)
│   ├── auditRanges.ts          # Domaine des plages de correction de l'audit (voisines, écarts minimaux)
│   ├── mapPins.ts              # Pins de borne (vert début / rouge fin) partagés par les cartes
│   ├── mapStyles.ts            # Catalogue des styles de carte (identifiant → URL Mapbox)
│   ├── mapTheme.ts             # Charte des cartes : palette, sélection, cadrage 80 %, relief 3D
│   ├── altitudeProfile.ts      # Profils d'altitude bruts/lissés et polylignes des sparklines
│   ├── auditEdit.ts            # Charges utiles de l'éditeur de trace (déports, portion)
│   ├── editionProgress.ts      # Taux de segments verrouillés des keyframes (max 16:9 / 4:3)
│   ├── altimetrieCategories.ts # Catégories et couleurs de pente
│   ├── altimetrieClimbs.ts     # Contraintes de bornes, segments minimaux, projections
│   ├── altimetrieDiagnostics.ts # Diagnostic de cohérence des paramètres
│   ├── altimetrieTunnels.ts    # Contraintes, groupes et libellés des tunnels
│   ├── altimetrieMapPick.ts    # Sélection d'un passage proche de la carte
│   ├── osmFiles.ts            # États, libellés et infobulle de l'icône OSM
│   └── tailscale.ts           # Décodage des erreurs TAILSCALE_* du pilotage Tailscale
├── plugins/          # Plugins Vue (Vuetify, etc.)
│   └── vuetify.ts
├── views/            # Pages complètes (routes)
│   ├── Accueil.vue   # Fenêtre principale (route `/`)
│   ├── Visualisation.vue # Page visualisation (stub)
│   ├── EditionCamera.vue # Édition caméra (route `/edition-camera`)
│   ├── Audit.vue     # Audit GPX (route `/audit`) — carte, panneau des anomalies, panneau d'action
│   ├── Multiride.vue # Passages multiples (route `/multiride`) — carte, panneau des segments
│   ├── Altimetrie.vue # Altimétrie (route `/altimetrie`) — montées, carte 3D, widget de profil
│   └── ScreenBis.vue # Fenêtre secondaire (route `/screen-bis`)
├── components/       # Composants réutilisables
│   ├── ProfileSparkline.vue # Mini-profil altimétrique partagé (Multiride, Audit)
│   ├── map/          # Composants partagés par les cartes d'analyse
│   │   └── MapStyleWidget.vue   # Style de carte, relief 3D, coloration des pentes
│   ├── Accueil/      # Composants de la page d'accueil
│   │   ├── CircuitsDrawer.vue   # Panneau latéral liste des circuits (triée par distance)
│   │   ├── Circuit.vue          # Carte d'un circuit (2 lignes d'icônes d'action, extension Info, focus carte, édition caméra)
│   │   ├── CircuitAltitudeProfile.vue # Sparkline du profil d'altitude avec les montées surlignées (volet Info)
│   │   ├── Map.vue              # Carte Mapbox GL (clusters, favoris, traces affichées, focus, aperçu OSM)
│   │   ├── OsmStatusButton.vue  # Icône d'état OSM de la toolbar (usb/map-legend, infobulle)
│   │   ├── RemoteStatusButton.vue # Icône « Télécommande » de la toolbar (couleur = état de la liaison)
│   │   ├── AppBar.vue
│   │   ├── ModeExecutionCard.vue
│   │   ├── SettingsDrawer.vue   # Drawer de paramètres (dynamique, piloté par [_meta])
│   │   └── SettingsCategory.vue # Rendu d'une catégorie (accordéon / aplati / handler)
│   ├── Osm/          # Fenêtre de gestion OSM
│   │   ├── OsmFilesDialog.vue        # Dialogue translucide à deux zones
│   │   ├── OsmFileRow.vue            # Ligne d'un PBF présent (date, état, actions)
│   │   ├── OsmRegionDownloadPanel.vue# Arborescence Continent/pays/région et téléchargement
│   │   ├── OsmDeleteDialog.vue       # Confirmation de suppression
│   │   └── OsmFlag.vue               # Drapeau de pays (flag-icons) avec repli MDI
   │   ├── Edition/      # Composants de la vue d'édition caméra
   │   │   ├── EditionMap.vue       # Carte Mapbox GL satellite + terrain (trace, curseur GL CircleLayer, lecture rAF)
	   │   │   ├── EditionToolbar.vue   # Barre d'outils supérieure (Home, toggle cadre ViewPort, sélecteur Algorithme, Gap min)
   │   │   ├── ViewportFrame.vue    # Overlay CSS du cadre ViewPort 16:9 (masque sombre + trait blanc)
   │   │   ├── PlaybackControls.vue # Bandeau bas — Composant A (colonne boutons + graphe §4.6)
   │   │   ├── ProgressGraph.vue    # Graphe SVG d'avancement (§4.6) — timeline proportionnelle, 3 zones, auto-scroll
   │   │   ├── TelemetryHud.vue     # Overlay — Composant C (HUD télémétrie caméra ↔ curseur)
   │   │   ├── HeadingChangesPanel.vue # Overlay — tableau des changements de cap brutaux (à la demande)
   │   │   ├── DistanceHud.vue      # Overlay — HUD distance parcourue/total (barre bas, orange)
   │   │   └── CameraEditor.vue     # Composant B — édition des keyframes (widgets manipulation directe)
│   ├── Audit/        # Composants de la vue d'audit GPX
│   │   ├── AuditToolbar.vue       # Barre d'outils (retour, titre, consultation, paramètres)
│   │   ├── AuditFindingsPanel.vue # Panneau latéral — anomalies et modifications, pied de l'éditeur
│   │   ├── AuditActionPanel.vue   # Panneau d'action — routage automatique + actions secondaires
│   │   ├── AuditEditPanel.vue     # Panneau de l'éditeur de trace (déports, portion)
│   │   ├── AuditEditSegmentMenu.vue # Menu d'un segment édité (Voiture/Vélo/Manuel)
│   │   ├── AuditMap.vue           # Carte Mapbox GL (3ᵉ instance) — trace, findings, aperçus
│   │   ├── auditMapFeatures.ts    # Construction des features GeoJSON de la carte
│   │   ├── auditMapLayers.ts      # Déclaration et style des couches Mapbox
│   │   └── dialogs/
│   │       ├── ConfirmExitDialog.vue   # Avertissement avant de quitter avec un travail en cours
│   │       ├── ConfirmApplyDialog.vue  # Confirmation du point de non-retour (« Appliquer »)
│   │       ├── UnlockEditionDialog.vue # Déverrouillage d'un audit appliqué (perte de l'édition 3D)
│   │       └── SaveProposalDialog.vue  # Proposition de sauvegarde à la fin de l'audit
│   ├── Multiride/    # Composants de la vue des passages multiples
│   │   ├── MultirideToolbar.vue   # Barre d'outils (état, relance, validation, paramètres)
│   │   ├── MultirideSegmentsPanel.vue # Panneau latéral — synthèse, ruban, emprunts, ajustements
│   │   ├── MultirideMap.vue       # Carte Mapbox GL (4ᵉ instance) — trace, emprunts, bornes
│   │   ├── multirideMapFeatures.ts # Construction des features (découpage des emprunts)
│   │   ├── multirideMapLayers.ts  # Contrat de rendu : palette, couches, libellés de sens
│   │   ├── multirideFormat.ts     # Libellés et types partagés (en-tête de segment, brouillon de bornes)
│   │   └── dialogs/
│   │       └── SaveProposalDialog.vue  # Proposition de validation (fin d'examen ou sortie)
│   ├── Altimetrie/   # Composants de la vue altimétrie
│   │   ├── AltimetrieToolbar.vue      # Barre d'outils (statut des paramètres, sauvegarde, recalcul)
│   │   ├── AltimetrieClimbsPanel.vue  # Panneau latéral — liste des montées (défilement, révélation)
│   │   ├── AltimetrieClimbCard.vue    # Carte d'une montée (mini-profil, métriques, D+, pente max)
│   │   ├── AltimetrieMap.vue          # Carte Mapbox GL 3D (5ᵉ instance) — segments colorés, bornes
│   │   ├── altimetrieMapLayers.ts     # Sources, couches et découpage sur la géométrie d'origine
│   │   ├── AltimetrieProfileWidget.vue # Widget canvas — axes fixes, profil défilant, bornes, échelles
│   │   └── dialogs/
│   │       ├── ConfirmExitDialog.vue  # Sortie avec des montées non enregistrées
│   │       ├── CreateClimbDialog.vue  # Aide de création manuelle (deux clics)
│   │       └── ConfirmRecalcDialog.vue # Recalcul explicite avec éditions en cours
│   ├── parameters/   # Composants d'édition des paramètres
│       ├── ParameterCard.vue
│       ├── InputBool.vue
│       └── …
├── composables/      # Logique réutilisable (Composition API)
│   ├── useSettingsTree.ts  # Construit l'arbre catégories/params du drawer (filtré par route)
│   ├── useAuditOrs.ts      # Requêtes OpenRouteService du module Audit (2 clés en bascule)
│   ├── useEditionMap.ts    # Logique partagée de la carte d'édition caméra
│   └── useCircuitInfo.ts   # Chargement et cache de la synthèse du volet Info (get_trace_info)
├── assets/           # Ressources statiques
│   └── styles/
├── App.vue          # Layout racine
└── main.ts          # Point d'entrée
```

**Règles de structure** :
- **views/** : Un fichier = une route
- **components/** : Composants réutilisables, sans logique métier
- **stores/** : Un store par domaine fonctionnel
- **assets/** : Images, fonts, styles globaux

### `src-tauri/` - Code Rust (généré)

```
src-tauri/
├── src/
│   ├── lib.rs            # Point d'entrée + orchestration
│   ├── display.rs        # Détection et gestion des écrans
│   ├── gestionMode.rs    # Gestion des modes d'exécution
│   ├── settings.rs       # Système de paramètres de configuration
│   ├── import_gpx.rs     # Import de fichiers GPX
│   ├── gpx_audit/        # Module Audit GPX (16 fichiers + tests)
│   ├── gpx_multiride/    # Module Multiride (12 fichiers + tests)
│   ├── gpx_communes/     # Module Communes (8 fichiers + tests)
│   ├── gpx_altimetrie/   # Module Altimétrie (6 fichiers + tests)
│   ├── gpx_tunnels/      # Module Tunnels (12 fichiers + tests)
│   ├── osm/              # Gestion partagée des données OSM (types, params, inventory, commands)
│   └── main.rs           # Point d'entrée (auto-généré)
├── capabilities/
│   │   └── default.json  # Permissions pour les fenêtres
├── icons/                # Icônes de l'application
│   ├── icon.png
│   └── ...
├── settings.default.toml # Paramètres par défaut (embarqué)
├── Cargo.toml            # Dépendances Rust
└── tauri.conf.json       # Configuration Tauri
```

**Modules Rust** :
- `lib.rs` : Orchestration principale, commandes Tauri publiques, plugins
- `display.rs` : Détection des moniteurs (macOS NSScreen, Windows Tauri API)
- `gestionMode.rs` : CRUD des modes d'exécution, lecture/écriture du `.env`, fichier `ModeExe.toml`
- `settings.rs` : Lecture/écriture des paramètres TOML, chiffrement des secrets (AES-256-GCM)
- `import_gpx.rs` : Parsing GPX, calcul de stats (Haversine), détection d'éditeur, registre de traces
- `gpx_audit/` : Module Audit GPX (détection AR/RP, moteur de correction, archive d'audit, réécriture GPX) — 16 fichiers : `types.rs`, `geometry.rs`, `consolidation.rs`, `ar.rs`, `rp.rs`, `anchor.rs`, `corrections.rs`, `edit.rs`, `migration.rs`, `export.rs`, `archive.rs`, `overlay.rs`, `preview.rs`, `routing.rs`, `pipeline.rs`, `commands.rs`. Détails au § « Audit GPX » ci-dessous.
- `gpx_multiride/` : Module Multiride (détection des portions répétées, ajustements, fichier de description) — 12 fichiers : `types.rs`, `projection.rs`, `resample.rs`, `runs.rs`, `direction.rs`, `segments.rs`, `adjustments.rs`, `editing.rs`, `file.rs`, `detection.rs`, `commands.rs`, plus `tests/`. Détails au § « Passage multiples » ci-dessous.
- `gpx_communes/` : Module Communes (détection par hermes, lissage client, écriture de la description) — 8 fichiers : `types.rs`, `hermes.rs`, `geometry.rs`, `osm.rs`, `pipeline.rs`, `file.rs`, `commands.rs`, `mod.rs`, plus `tests/`. `osm`/`pipeline` ne servent plus qu'au moteur Overpass historique, dormant. Détails au § « Détection des communes » ci-dessous.
- `gpx_altimetrie/` : Module Altimétrie (profil, segments de pente, montées) — 6 fichiers : `types.rs`, `params.rs`, `pipeline.rs`, `file.rs`, `commands.rs`, `mod.rs`, plus `tests/`. Détails au § « Altimétrie » ci-dessous.
- `gpx_tunnels/` : Module Tunnels (matching OSM, acquisition Geofabrik, portails, lissage d'altitude) — `types.rs`, `geometry.rs`, `elevation.rs`, `params.rs`, `file.rs`, `pbf.rs`, `regions.rs`, `download.rs`, `pipeline.rs`, `hermes.rs`, `commands.rs`, `mod.rs`, plus `tests/`. Détails au § « Tunnels et gestion des données OSM ».
- `osm/` : Gestion partagée des données OSM — `types.rs`, `params.rs`, `inventory.rs`, `commands.rs`, `mod.rs`, plus `tests/`. Détails au même §.
- `tailscale/` : Pilotage du client Tailscale local (statut, `up`, `down`) — `types.rs`, `cli.rs`, `commands.rs`, `mod.rs`, plus `tests.rs`. Le CLI est découvert aux emplacements d'installation connus (macOS : bundle, Homebrew, `PATH` ; Windows : `Program Files`, `PATH`) et exécuté côté Rust (`tokio::process`), sans plugin `shell` ni permission supplémentaire. La sonde lit `BackendState` dans `status --json`. `peers.rs` extrait l'IP du poste et les pairs du tailnet pour l'appairage de la télécommande.
- `remote/` : Serveur HTTP/HTTPS de la télécommande (Axum + `axum-server`/rustls) — `types.rs`, `config.rs`, `qr.rs`, `tls.rs`, `server.rs`, `commands.rs`, `mod.rs`, plus `tests.rs`. Il sert la page device statique de `src-tauri/remote/` (embarquée via `rust-embed`), le flux SSE descendant, les messages montants et le QR d'appairage. Liste blanche de 5 adresses, heartbeat 2 s, `remote.json` dans le dossier du mode. En HTTPS, le certificat Let's Encrypt est émis par `tailscale cert` pour le nom MagicDNS et stocké dans `remote-tls/` (renouvellement à 60 jours) ; repli HTTP si l'émission échoue. Détails dans `docs/SPEC_TELECOMMANDE.md` et `docs/SPEC_HTTPS_TELECOMMANDE.md`.
- `trace_info.rs` : Agrégation **en lecture seule** (`get_trace_info`) pour le volet Info de la carte — compteurs d'audit (AR, RP et modifications manuelles), segments Multiride, montées Altimétrie avec profil sous-échantillonné, communes distinctes. Aucun fichier n'est écrit ; chaque bloc est `None` si son artefact manque.

**Capacités Tauri** :
- `default.json` : Permissions appliquées aux fenêtres `main` et `screen-bis`
  - `core:default` : permissions de base
  - `opener:default` : ouverture de liens dans le navigateur
  - `dialog:allow-open` : sélecteur de fichiers natif (import GPX)

> Note : Tauri v2 utilise le système de **capabilities** (et non l'`allowlist` de v1). Aucune permission `fs:` n'est déclarée : l'accès disque se fait via `std::fs` côté Rust.

## Flux de données

### 1. Navigation utilisateur

```
User clique
  → router.push()
  → Vue Router change la route
  → <router-view> charge le composant
  → Composant s'affiche
```

### 2. Modification d'état global

```
User action (click)
  → Composant appelle store.action()
  → Store modifie son state (ref)
  → Vue détecte le changement (réactivité)
  → Tous les composants utilisant ce state sont re-rendus
```

### 3. Communication Tauri

```
Frontend appelle invoke()
  → Tauri sérialise les arguments (JSON)
  → Appel de la fonction Rust
  → Rust traite et retourne
  → Tauri désérialise le résultat
  → Frontend reçoit le résultat
```

### 4. Synchronisation carte ↔ liste (filtrage viewport)

```
Utilisateur déplace/zoome la carte
  → Map.vue : événement moveend (debounce 150 ms)
  → tracesStore.updateMapCenter(lat, lng)
  → Map.vue : scheduleVisibleRefresh() (attend l'état stable de la carte)
  → Map.vue (à l'état stable / idle) : refreshVisibleTraceIds()
      - queryRenderedFeatures({ layers: ['unclustered-point'] }) → IDs points individuels
      - queryRenderedFeatures({ layers: ['clusters'] }) → pour chaque cluster
          → source.getClusterLeaves(clusterId, pointCount, 0) → IDs feuilles
      - Dédoublonnage (Set) → tracesStore.setVisibleTraceIds(ids)
  → Invalidation du getter computed visibleTracesByDistance
  → CircuitsDrawer.vue : la v-for se met à jour automatiquement
  → L'utilisateur voit uniquement les circuits visibles dans le viewport,
    triés par distance croissante, plafonnés à nbrCircuits
```

**Points clés** :
- Le calcul utilise l'événement `idle` de Mapbox (carte dans un état stable, clusters rendus) pour garantir que `queryRenderedFeatures` retourne des résultats fiables. Un drapeau `pendingVisibleRefresh` est levé par `scheduleVisibleRefresh()` et consommé par le handler `idle`.
- Le pattern d'epoch (`visibleEpoch`) annule les résultats périmés si un nouveau `moveend` survient pendant les appels asynchrones à `getClusterLeaves`.
- Pendant un focus (`focusedTraceId` positionné), `refreshVisibleTraceIds()` est court-circuité pour garder le drawer stable (cohérent avec `moveend`).
- **Durée de vie du focus** : le focus est un état de **store**, il survit donc à la navigation, alors que les deux gardes qui le consomment (`moveend` et `refreshVisibleTraceIds`) appartiennent à `Map.vue`. Il est par conséquent **libéré au démontage de `Map.vue`** (`onUnmounted`), aux côtés du popup et du `map.remove()`. Sans cette libération, sortir de l'accueil par un bouton de la section Info — clic qui navigue sans que le curseur quitte la carte, donc sans `mouseleave`, seul geste qui relâchait le focus — laissait le focus armé pour le reste de la session : `moveend` et `refreshVisibleTraceIds` restaient court-circuités au retour, et la liste des circuits se figeait au dernier ensemble calculé avant le départ, un redémarrage étant seul à la rétablir.

### 5. Analyse altimétrique

```text
Import d'une trace propre / validation d'audit
  → generate_status (best-effort, fichier périmé supprimé)
  → traces/{trace_id}/altimetrie.json
  → ouverture /altimetrie : loadOrDetect
      - altimetrie_load → fichier présent
      - sinon altimetrie_detect → pipeline Rust → écriture
  → édition des montées : altimetrie_preview (sans écriture) → store.dirty
  → « Valider » (première fois) / « Sauvegarder » : altimetrie_save
      (écriture atomique + altimetrie_validated = true dans le registre)
  → « Recalculer » : altimetrie_detect avec les réglages courants
      (repose altimetrie_validated = false : analyse non revue)
```

`preview` et `save` reprennent les paramètres **du fichier** : modifier un
réglage dans le drawer ne suffit pas, il faut un recalcul explicite. Les
réglages `Altimetrie.Visualisation` font exception : ils ne touchent que les
couches Mapbox et s'appliquent en direct.

La génération automatique du fichier n'est qu'une **proposition** : le drapeau
`altimetrie_validated` du registre reste faux jusqu'à une sauvegarde de
l'opérateur. La carte du circuit le lit directement — sans lire
`altimetrie.json` ni appeler l'IPC — pour colorer l'icône `mdi-terrain` en
jaune (à valider), en vert (validée) ou en **blanc** (validée sans aucune
montée). Le nombre de montées est porté par `altimetrie_climb_count`, maintenu
par `altimetrie_save` / `altimetrie_detect` et rattrapé par `get_traces` sur
les analyses validées antérieures au champ. Le **D+ lissé** du profil est porté
de la même façon par `altimetrie_dplus_m` : c'est la valeur affichée sur la
carte du circuit, jamais les stats brutes d'import (qui additionnent le bruit
altimétrique point à point et doublent souvent le chiffre d'un outil de
routage). Sans analyse, le champ est `null` et la carte n'affiche aucun D+ ;
`backfill_dplus` le rattrape pour les traces déjà analysées.

### 6. Informations de circuit (volet Info)

Le volet Info de `Circuit.vue` est chargé **à la demande**, à la première
ouverture : `useCircuitInfo().load(traceId)` appelle `get_trace_info`, qui lit
les artefacts déjà écrits et renvoie une synthèse compacte. Le résultat est
gardé par l'instance de carte ; un retour sur l'accueil remonte les cartes et
rafraîchit donc l'état.

| Source | Information renvoyée |
|---|---|
| `traces/{id}/audit.json` | AR et **rond-points** traités / non traités (findings non `pending`), `updatedAt` |
| `traces/{id}/multiride.json` | segments traités (approuvés ou écartés) / non traités, `updatedAt` |
| `traces/{id}/altimetrie.json` + registre | montées simples / fusionnées / séparées, état `validated`, `updatedAt`, profil réduit à ~120 points, bornes d'altitude |
| `traces/{id}/communes.json` | nombre de communes **distinctes** traversées |

La commande ne sérialise jamais les points d'audit ni les emprunts complets :
la carte n'a besoin que des compteurs et d'une sparkline. La lecture de
`audit.json` est **partielle** — seuls le type et le statut des findings sont
désérialisés —, ce qui évite de charger la trace de travail et les
enregistrements d'annulation. Un artefact absent laisse son bloc à `null`, et le
volet affiche l'information comme indisponible.

## Patterns architecturaux

### 1. Single Source of Truth

Chaque donnée a **une seule source de vérité** :
- État local → `ref()` dans le composant
- État partagé → Store Pinia
- Configuration → `.env` ou `tauri.conf.json`

### 2. Unidirectional Data Flow

```
Store (source)
  ↓
Computed/Getter (transformation)
  ↓
Composant (affichage)
  ↓
Action (modification)
  ↓
Store (mise à jour)
```

### 3. Composition over Inheritance

Utiliser la Composition API et les composables :

```typescript
// composables/useTheme.ts
export function useTheme() {
  const store = useAppStore()
  return {
    isDark: computed(() => store.isDarkMode),
    toggle: () => store.toggleDarkMode()
  }
}

// Dans un composant
const { isDark, toggle } = useTheme()
```

### 4. Plugin Architecture

Chaque fonctionnalité majeure = un plugin :
- Router → Plugin de navigation
- Pinia → Plugin de state
- Vuetify → Plugin UI

Avantage : Découplage, testabilité, réutilisabilité

## Performance

### 1. Code splitting

```typescript
// Lazy loading des routes
const About = () => import('../views/About.vue')
```

Résultat : Fichiers JS séparés, chargés à la demande

### 2. Tree shaking

Vite + Vuetify auto-import :
- Seuls les composants utilisés sont inclus
- Build optimisé automatiquement

### 3. Réactivité fine-grained

Vue 3 avec Proxy :
- Détection automatique des changements
- Re-render minimal (composants affectés uniquement)

## Sécurité

### 1. Capabilities Tauri v2

Le système de capabilities remplace l'`allowlist` de Tauri v1. Déclaré dans `src-tauri/capabilities/default.json` :

```json
{
  "permissions": ["core:default", "opener:default", "dialog:allow-open"]
}
```

Seules les permissions strictement nécessaires sont activées. Aucun accès disque direct côté frontend (`fs` non déclaré) : tout passe par les commandes Tauri.

### 2. Content Security Policy

Configuré dans `tauri.conf.json` : `"csp": null` (désactivé — acceptable pour une app desktop sans contenu distant).

### 3. Chiffrement des secrets

Les paramètres de type `secret` sont chiffrés en **AES-256-GCM** avant écriture disque (clé keyring OS en prod, statique en dev). Voir [DATA_STORAGE.md](./DATA_STORAGE.md).

### 4. Variables d'environnement

- Seules les variables `VITE_*` / `TAURI_*` sont exposées au frontend (`envPrefix` dans `vite.config.ts`)
- Variables sensibles uniquement côté Rust
- Pas de secrets dans le code frontend

## Extensibilité

### Ajouter un nouveau plugin Vue

```typescript
// src/plugins/monplugin.ts
export default {
  install(app: App) {
    app.config.globalProperties.$monPlugin = ...
  }
}

// src/main.ts
import monPlugin from './plugins/monplugin'
createApp(App).use(monPlugin)
```

### Ajouter un middleware de routing

```typescript
// src/router/index.ts
router.beforeEach((to, from, next) => {
  // Logique de guard
  if (to.meta.requiresAuth && !isAuthenticated()) {
    next({ name: 'login' })
  } else {
    next()
  }
})
```

### Ajouter une dépendance Rust

```toml
# src-tauri/Cargo.toml
[dependencies]
serde_json = "1.0"
```

## Déploiement

### Build process

```
1. npm run build
   → Vite compile le frontend → dist/

2. npm run tauri build
   → Tauri compile l'app native
   → Inclut dist/ dans l'executable
   → Crée les installers
   → Output: src-tauri/target/release/bundle/
```

### Targets de build

- **macOS** : `.dmg`, `.app`
- **Windows** : `.exe`, `.msi`
- **Linux** : `.deb`, `.AppImage`

Configuration dans `src-tauri/tauri.conf.json` → `tauri.bundle`

## Diagrammes

### Diagramme de composants

```
┌──────────────────────────────────────┐
│           App.vue                    │
│  ┌────────────────────────────────┐ │
│  │      v-app-bar                 │ │
│  └────────────────────────────────┘ │
│  ┌────────────────────────────────┐ │
│  │   v-navigation-drawer          │ │
│  └────────────────────────────────┘ │
│  ┌────────────────────────────────┐ │
│  │      v-main                    │ │
│  │  ┌──────────────────────────┐ │ │
│  │  │   <router-view />        │ │ │
│  │  │   (Home.vue / About.vue) │ │ │
│  │  └──────────────────────────┘ │ │
│  └────────────────────────────────┘ │
└──────────────────────────────────────┘
```

### Diagramme de flux d'installation

```
setup.sh
   │
   ├──→ check-requirements.sh
   │    └──→ Vérifie Node, npm, Rust, Cargo
   │
   ├──→ install-dependencies.sh
   │    ├──→ npm create tauri-app
   │    ├──→ npm install vuetify pinia vue-router
   │    └──→ npm install -D sass vite-plugin-vuetify
   │
   ├──→ create-structure.sh
   │    ├──→ Crée src/router/, stores/, plugins/, views/
   │    ├──→ Génère router/index.ts
   │    ├──→ Génère stores/app.ts
   │    ├──→ Génère plugins/vuetify.ts
   │    ├──→ Génère views/Home.vue, About.vue
   │    └──→ Génère App.vue, main.ts
   │
   └──→ configure-app.sh
        ├──→ Génère vite.config.ts
        └──→ Génère tsconfig.json
```

## Gestion des Modes d'Exécution (Multi-environnement)

### 1. Variables de mode d'exécution dans le store Pinia (`src/stores/app.ts`)

Pour gérer les configurations multi-environnements en DEV et PROD, le store `app` expose plusieurs états :
- `activeModeDev` : Le mode d'exécution actif pour le développement (lu à partir de la variable `APP_ENV_DEV` du fichier `.env`).
- `activeModeProd` : Le mode d'exécution actif pour la production.
- `isDev` : Un booléen indiquant si l'application s'exécute en mode développement.

### 2. Contrôles de l'interface utilisateur (`ModeExecutionCard.vue`)

- **Puces d'état (Chips)** :
  - Un chip **Actif** est affiché sur le mode correspondant à `activeModeProd` (vert si le mode est `OPE`, bleu dans les autres cas).
  - Un chip **Actif Dev** (orange) s'affiche sur le mode correspondant à `activeModeDev` uniquement si l'application s'exécute en mode DEV (`isDev` est vrai).
- **Restrictions sur les actions (Édition/Suppression)** :
  - Les boutons **Supprimer** (`mdi-delete`) et **Modifier** (`mdi-pencil`) sont conditionnellement masqués :
    - Si le mode est le mode de production principal (`OPE`).
    - Si le mode correspond à `activeModeDev` ou à `activeModeProd`. Cela empêche toute suppression accidentelle du mode de développement ou du mode de production actif.

## Gestion des Paramètres (Settings)

L'application intègre un système robuste de gestion des paramètres de configuration.

### Architecture du système de paramètres

1. **Définition (Backend Rust)** :
   - Les paramètres par défaut sont définis dans `src-tauri/settings.default.toml` (embarqué dans l'exécutable). Chaque paramètre porte `description`, `documentation` (Markdown), `type`, `default`, et optionnellement `min`/`max`/`step`/`unit`/`choices`/`critical`/`icon` (icône MDI pour le drawer). Les types disponibles incluent `int`, `float`, `bool`, `string`, `directory`, `secret`, `list`, `string_list`, `rgba`, `material_primary`, `material_extended`, `monitor` et **`label`** (référence d'étiquette `dossier|base`, validée à l'enregistrement : format, existence dans le catalogue fusionné, contrainte `km-*` pour le set Distance).
   - Ce même fichier contient une **table spéciale `[_meta]`** qui décrit l'organisation du drawer : vues (associées aux noms de routes), groupes système communs à toutes les vues (ex. `Systeme.Key`, qui regroupe les clés de licence Mapbox et OpenRouteService), actions (entrées non-paramètres comme les modes d'exécution), handlers (catégories à carte dédiée, ex. `Affichage.moniteurs`), et libellés/icônes des catégories. Cette table est **exclue du « flatten »** des paramètres et exposée par la commande `get_settings_meta`. Un groupe n'affiche que ses paramètres **directs** : `Edition.Etiquettes` garde ses 4 défauts, les sous-groupes `.Depart`, `.Distance`, `.Arrivee` portant les leurs.
   - Les paramètres modifiés par l'utilisateur sont sauvegardés dans un fichier `config-dev.toml` (en mode dev) ou `config.toml` (en production) dans le dossier de configuration de l'OS (`Application Support` sur macOS).

2. **Sécurité (Secrets)** :
   - Les paramètres sensibles (type `Secret`, comme les clés API) sont chiffrés avec AES-256-GCM avant écriture sur disque.
   - La clé de chiffrement ("master key") est stockée dans le gestionnaire de mots de passe de l'OS en production (Keyring/Trousseau), ou codée en dur en développement pour éviter les pop-ups macOS incessants lors des recompilations.

3. **Store (Frontend Pinia)** :
   - `src/stores/settings.ts` charge les paramètres via la commande Tauri `get_settings`, et l'organisation du drawer via `get_settings_meta` (état `meta`, chargé une fois).
   - Il maintient l'état réactif de chaque paramètre (`value`, `default`, `is_overridden`, etc.).
   - L'état d'ouverture du drawer (`isSettingsDrawerOpen`) vit dans le store `app`.

4. **Interface (Vue)** :
   - Une carte d'édition générique ([ParameterCard.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/parameters/ParameterCard.vue)) s'appuie sur des composants d'entrée spécifiques par type ([InputBool.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/parameters/InputBool.vue), [InputInt.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/parameters/InputInt.vue), etc.) pour modifier, sauvegarder et réinitialiser (undo) les paramètres individuels.
   - Un composant spécifique ([SettingsEditMonitor.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/Accueil/SettingsEditMonitor.vue)) gère la configuration combinée des écrans principal et secondaire.
   - Le panneau latéral des paramètres ([SettingsDrawer.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/Accueil/SettingsDrawer.vue)) est **entièrement dynamique** : aucune entrée n'est codée en dur. L'arbre des catégories est construit par le composable [useSettingsTree.ts](file:///Volumes/Externe/Dev/VisuGPS2/src/composables/useSettingsTree.ts) à partir de `[_meta]` et filtré selon la route active ; chaque catégorie est rendue par [SettingsCategory.vue](file:///Volumes/Externe/Dev/VisuGPS2/src/components/Accueil/SettingsCategory.vue). Les indicateurs visuels sont : icône en orange si critique, libellé en bleu si surchargé (remontés au niveau catégorie). Une prop `showSystem` (défaut `true`) masque les sections système — la vue Édition l'utilise à `false` pour n'afficher que ses propres catégories.

## Import de traces GPX

L'application permet d'importer des fichiers GPX provenant de plateformes comme Garmin Connect, Strava, OpenRunner ou RideWithGPS.

### Architecture du module GPX

1. **Backend Rust** (`src-tauri/src/import_gpx.rs`) :
   - Le sélecteur de fichier natif est ouvert via le plugin `tauri-plugin-dialog` (pas d'API Tauri 1.x).
   - Le parsing utilise le crate `gpx` (version 0.10) et les calculs géodésiques le crate `geo` (Haversine).
   - Les données sont stockées dans le **dossier du mode d'exécution actif** : **un dossier par trace** `{app_data_dir}/{active_mode}/traces/{trace_id}/` (GPX, GeoJSON, keyframes) + `traces.json` pour le registre. La migration depuis l'ancien agencement plat (`gpx/`, `geojson/`, `keyframes/`) est automatique au premier accès au mode (`migrate_mode_storage`) ; le dossier hérité `cleaning/` de l'ancien module est supprimé au passage, et les fichiers `cleaning.*.json` résiduels effacés par la purge D2c (cf. § « Audit GPX »).
   - Le registre est sauvegardé avec une **écriture atomique** (fichier `.tmp` + `rename`), et **toutes ses mutations passent par `update_registry`** : chargement, modification et écriture forment une **section critique** protégée par un verrou. L'atomicité du fichier ne suffisait pas — deux commandes simultanées qui chargent le registre avant de l'écrire se perdent mutuellement leurs champs (un drapeau, un favori, un statut). Le défaut s'est manifesté le jour où la détection des communes a travaillé en tâche de fond pendant une validation d'audit. Seule la **mutation** est verrouillée : le calcul (analyse, réseau, réécriture du GPX) reste hors section critique, pour ne pas geler les gestes de l'interface.
   - Les doublons sont détectés par **empreinte SHA256** du contenu binaire.

2. **Détection heuristique de l'éditeur** :
   - Priorité : `<link href>` → `creator` → nom de track → signature XML → "Inconnu".
   - Éditeurs reconnus : Strava, Garmin Connect, OpenRunner, RideWithGPS.

3. **Store Frontend** (`src/stores/traces.ts`) :
   - Pattern Setup Store (comme `app.ts` et `settings.ts`).
   - Actions `loadTraces()` et `importerGpx()` passent par des commandes Tauri (le frontend ne connaît pas le mode actif).
   - **Cohérence du cache de géométrie** : `loadTraces()` compare l'empreinte SHA256 (`hash`) de chaque trace avec celle du chargement précédent et supprime du cache (`geometryCache`) toute trace dont le GPX a été réécrit (audit, lissage d'altitude des tunnels) **avant** de publier la nouvelle liste. La carte relit alors `trace.geojson` au lieu de resservir une LineString périmée ; une bascule favori/affichage ne change pas le `hash` et ne vide donc rien. Sans cette invalidation, la géométrie ne se rafraîchissait qu'en passant par une vue qui appelle `invalidateGeometry` (seule `Altimetrie.vue` le faisait).
   - Types `TraceMetadata`, `TraceStats`, `Point3D`, `TracePoint` en miroir exact des structs Rust.
   - Action `getTracePoints(traceId)` : appelle `get_trace_points` pour récupérer les points enrichis (altitude + distance cumulée 3D). Utilisé par la vue d'édition caméra.
   - Getter `sortedTracesByDistance` : trie les traces par distance Haversine croissante au centre courant de la carte (`mapCenter`).
   - Getter `visibleTracesByDistance` : filtre `sortedTracesByDistance` pour ne garder que les traces dont l'ID figure dans `visibleTraceIds`. Utilisé par `CircuitsDrawer.vue`.
   - État `visibleTraceIds` (réactif, `Set<string>`) : identifiants des traces visibles dans le viewport courant. Mis à jour par `Map.vue` via l'action `setVisibleTraceIds()`. État UI éphémère, non persisté.
   - Action `updateMapCenter(lat, lon)` : appelée par `Map.vue` sur `moveend` (debounce) pour synchroniser le tri.
   - Action `setVisibleTraceIds(ids)` : appelée par `Map.vue` après `queryRenderedFeatures` + `getClusterLeaves`.
   - État `traceToFrameId` : id de la trace à **cadrer** après un import — signal **one-shot** posé par `importerGpx` et consommé par `Map.vue` (cf. §5, « Cadrage à l'import »).
   - État `focusedTraceId` : id de la trace « focus » temporaire (clic Info dans `Circuit.vue`), observé par `Map.vue` pour isoler et cadrer la trace (cf. §5). État UI éphémère, non persisté, **libéré au démontage de `Map.vue`** en plus de la fermeture du focus.

4. **Composants Vue** :
   - `CircuitsDrawer.vue` : câblage du bouton `mdi-image-plus-outline` sur `importerGpx()`, liste pilotée par le store, filtrée par viewport (`visibleTracesByDistance`), plafonnée au paramètre `Accueil.nbrCircuits.list`.
   - `Circuit.vue` : affiche les statistiques calculées (distance, dénivelé) ; deux lignes d'icônes d'action masquées par opacité hors survol — ligne de titre (Éditer, Météo, Visualiser) et ligne Distance/Dénivelé (Anomalies de la source, Passages multiples, Terrain, Communes, Supprimer, Exporter, Info, Affichage, Favoris) ; extension `v-expand-transition` au clic Info (date d'import, source, lien, puis synthèse) ; déclenche le focus carte via `tracesStore.focusedTraceId`. **Icône Éditer** : `mdi-map-marker-path` **orange** tant que `audit_status !== 'clean'` (**barrière 1** — audit requis), `mdi-pencil` sinon. Le bouton **Éditer** appelle `editerCircuit()`, qui **enchaîne les deux barrières** : trace non « clean » → `/audit?traceId=…` (cf. § « Audit GPX » ci-dessous), passages multiples à valider → `/multiride?traceId=…` ; sinon `editionStore.selectTrace` puis vue `editionCamera`. **Indicateur d'avancement de l'édition** : au montage, `Circuit` charge le fichier keyframes du **viewport paramétré** (`Edition.Camera.viewportDefaut`) via `keyframesStore.loadKeyframes` et calcule le ratio de segments verrouillés ; l'icône Éditer est **colorée** selon ce ratio (vert 100 % / ambre > 50 % / orange ≥ 10 % / rouge sinon, mêmes seuils que la toolbar d'édition, qui emploie le jaune au palier > 50 %) et **forcée visible quand l'édition est incomplète** (non verte), même sans survol ; masquée uniquement si **verte et non survolée** ; visible au survol quelle que soit la couleur. **Actions de la seconde rangée** — principe : affichées et actives, ou **absentes** ; plus d'état grisé désactivé :
     - `mdi-map-marker-path` (consultation des anomalies) : rendue seulement si `audit_status === 'clean'` **et** `audit_archived` ; le clic ouvre `/audit?traceId=…` en **consultation** (lecture seule). Sans archive, le bouton est absent.
     - `mdi-repeat` : segments de la principale sans verdict → **orange foncé**, forcée visible (barrière 2) ; principale complète mais segments de l'alternative sans verdict → **orange clair**, forcée visible, le clic ouvre la source alternative ; les deux complètes → **verte** au survol ; `none` → **blanche** au survol, le clic affiche le message bleu « Aucun passage multiple détecté sur cette trace. » ; `null` → **absente**, la détection n'a jamais été jouée. La complétude par segment (`multiride_complete`, méta alternative comprise) fait foi, et la validation est automatique.
     - `mdi-terrain` : trace non nettoyée → grise, le clic affiche « L'altimétrie n'est disponible qu'après le nettoyage de la trace. » ; trace propre sans sauvegarde utilisateur → **jaune, forcée visible** (validation à mener) ; `altimetrie_validated` → **verte**, au survol ; **blanche** si l'analyse validée ne contient aucune montée (`altimetrie_climb_count = 0`). Le clic ouvre `/altimetrie`.
     - `mdi-city` : cinq états — grise (trace non nettoyée, le clic explique la condition d'accès), jaune (traitement de ce circuit), orange (en attente), verte (détection faite, consultation) et rouge (à lancer) ; seuls le rouge et le vert sont actionnables.
     **Volet Info** : à l'ouverture, `Circuit` appelle `useCircuitInfo().load(traceId)` → commande `get_trace_info`, qui agrège les artefacts sans transférer les archives complètes (profil réduit à ~120 points). Une ligne par catégorie, avec la date à droite : **aller-retours** puis **rond-points** (libellé rouge / jaune / vert selon l'avancement, compteurs traités en vert et non traités en rouge, date de l'archive sur la ligne des rond-points), **modifications manuelles** (icône crayon violette, résumé « N départs · N arrivées · N reroutages » ou « Aucune », hors compteurs AR/RP), **passages multiples** (libellé de la couleur de l'icône, compteurs colorés, date ; **ligne absente** si aucune description de détection n'existe, « Aucune détection » restant affiché quand la détection a été jouée sans portion répétée), **montées** (total global et nombre de fusionnées ; **toute la ligne passe en jaune** tant que l'analyse n'est pas validée, avec « Attente de validation » ; elle reprend sa couleur normale et affiche la date une fois validée). Le **profil d'altitude** n'est affiché que si des montées existent ; les **communes** viennent en dessous. Le **bloc d'audit est omis** pour une trace propre qui n'a jamais eu d'archive (trace `clean` d'origine, `audit.json` absent) : le repli « Audit : Aucune archive » n'apparaît que sur une trace encore à auditer. En **mode debug** (`appStore.isDebug`), l'identifiant de la trace est ajouté en pied avec une icône de copie dans le presse-papiers.
     Le bouton **Météo** de la ligne de titre ouvre la vue `/weather?traceId=…` ;
     la gestion des groupes de préparation se fait depuis cette vue.

5. **Carte Mapbox** (`src/components/Accueil/Map.vue`) :
   - Carte Mapbox GL (style `standard`, token depuis `Systeme.Key.mapBox`).
   - **Sources GeoJSON** : `traces` (clusterisée, points de départ, `cluster: true`, `clusterRadius: 50`, `clusterMaxZoom: 14`), `favorites` (LineString favoris), `displayed-traces` (LineString dégradé, `lineMetrics: true`), `focus-traces` (LineString isolée en mode focus).
   - **Couches** (du bas vers le haut) : `clusters` / `cluster-count` / `unclustered-point` (points de départ) ; `favorites-line` (couleur favori, épaisseur 6) ; `displayed-traces-line` (dégradé bleu→rouge, épaisseur 4) ; `focus-traces-line` (même dégradé, masquée par défaut).
   - **Synchronisation carte ↔ store** : `moveend` (debounce 150 ms) → `tracesStore.updateMapCenter()` → `scheduleVisibleRefresh()` → à l'état stable (`idle`) : `queryRenderedFeatures` sur les couches `unclustered-point` et `clusters`, `getClusterLeaves` pour extraire les feuilles, dédoublonnage → `tracesStore.setVisibleTraceIds()` → invalidation du getter `visibleTracesByDistance` → mise à jour de la liste. Pendant un focus, le calcul est court-circuité (stabilité du drawer).
   - **Vue mémorisée (centrage/zoom)** : le centre (`[2.0, 43.7]`) et le zoom (`5.15`) par défaut (France/Espagne) sont restaurés depuis les paramètres **cachés** `Carte.Vue.*` (centreLat/centreLng/zoom, floats — groupe non listé dans `_meta`, donc invisible du drawer). Au montage, `loadPersistedView()` lit ces valeurs et les passe à `initializeMap` (via le constructeur Mapbox). À chaque `moveend` (debounce 150 ms, **hors focus**), `persistMapView()` sauvegarde le centre/zoom courant via `updateSetting` — n'écrivant que ce qui a changé (`lastSavedView`). La vue est ainsi restituée au lancement **et** au retour sur la vue (la carte est remontée à chaque navigation, aucun KeepAlive).
   - **Interactions** : clic cluster → `easeTo` vers le centre au zoom d'expansion ; clic point → popup (nom, source, coordonnées) ; curseur `pointer` au survol.
   - **Focus carte** : `watch(tracesStore.focusedTraceId)` → sauvegarde de la vue, masquage des couches favoris/affichées, affichage isolé de la trace dans `focus-traces-line`, cadrage par `fitBounds`, retour par `flyTo` (durée `Carte.Traces.dureeFlyTo`). Le focus est **libéré au démontage du composant** (`onUnmounted`), avec le popup et la carte : il ne doit pas survivre à la carte qui le consomme.
   - **Cadrage à l'import** : `watch(tracesStore.traceToFrameId)` → `getTraceGeometry` puis `fitBounds` avec une marge de 10 % de chaque côté (la trace occupe au plus 80 % de la carte). Le signal est **one-shot**, et son contrat est tenu par le consommateur : tant que la carte n'est **pas prête** (`mapReady` faux) il **reste armé**, et le cadrage est repris par le handler `load` — le watch n'étant pas immédiat, un signal posé avant que la carte soit prête serait sinon perdu et resterait armé ; dès qu'un cadrage est **tenté**, en revanche, le signal est consommé, échec compris, ses causes étant durables (géométrie illisible, GPX disparu) et un second essai devant échouer à l'identique.
   - **Réactivité** : `watch(traces)` → `setData()` sur les sources + `scheduleVisibleRefresh()` pour recalculer les visibles ; `watch(settings)` → `setPaintProperty` pour le style ; événement `idle` → consomme `pendingVisibleRefresh` pour effectuer le calcul après stabilisation du rendu.

6. **Utilitaire géographique** (`src/utils/geo.ts`) :
   - Fonctions nommées exportées (pattern `format.ts`) : `toRadians()`, `haversineMeters()`.
   - R = 6 371 000 m (cohérent avec le backend Rust `import_gpx.rs`).

5. **Notifications** (`src/stores/ui.ts`) :
   - Store mutualisé pour les snackbars Vuetify (succès, erreur, avertissement, info).

## Audit GPX (`/audit`)

Une trace GPX n'est **valide** que si elle est auditée. Les fichiers GPX édités (OpenRunner,
etc.) contiennent souvent des anomalies de relevé : **aller-retours ponctuels** (AR — rebonds,
aiguilles de traceur) ou **boucles de giratoire** (RP — 270°, 360° et plus). Le module Audit
GPX **remplace** l'ancien module Nettoyage (pipeline de 3 étapes) : il détecte les deux
familles d'anomalies, propose des corrections (suppression de points, routage OpenRouteService,
faux positif) et réécrit le GPX après validation.

Les algorithmes sont des **portages fidèles** de l'application HTML de référence. Celle-ci et ses
spécifications (`ANALYSE.md` pour les détecteurs, `CORRECTIONS.md` pour le moteur de correction)
étaient regroupées dans `docs/audit/`, **supprimé le 2026-09-14** : la référence du module est
désormais le code (`src-tauri/src/gpx_audit/`), complété par la `documentation` de chaque
paramètre `Audit.*` de `settings.default.toml` — c'est là que sont décrits l'effet d'un seuil et
les risques de faux positifs ou de faux négatifs associés. Les scénarios GPX de régression, eux,
ont été rapatriés dans `src-tauri/src/gpx_audit/tests/fixtures/`, au contact des tests qui les
consomment.

### État d'audit (`audit_status`, `audit_archived`)

`TraceMetadata` porte deux champs (Rust + TS) :
- `audit_status` : `"clean" | "needs_review"`, défaut **`"needs_review"`**
  (`#[serde(default = "default_audit_status")]`) ;
- `audit_archived` : `bool`, défaut `false` (`#[serde(default)]`) — un audit **appliqué** a laissé
  une archive dans le dossier de la trace. C'est ce drapeau qui **rend** le bouton « Voir les
  anomalies de la source » de la carte du circuit (`Circuit.vue`) — il est **absent** tant qu'il est
  faux, sans lecture de fichier ni appel IPC supplémentaire au montage de l'accueil.

`audit_status` est posé **à l'import** : le backend exécute la détection complète (AR + RP) sur
les points du GPX avec les paramètres `Audit.*` → `"needs_review"` si au moins un finding,
`"clean"` sinon. La détection est protégée contre tout panic (un panic laisserait l'import sans
réponse) : en cas de défaillance, repli sur `"needs_review"`. `audit_archived` reste `false`
jusqu'à une validation.

**Blocage de l'édition caméra** (gate dur) : une trace non « clean » ne peut pas entrer dans la
vue d'édition caméra — le bouton Éditer de l'accueil (`Circuit.vue`) et le garde-fou
d'`EditionCamera.vue` redirigent tous deux vers `/audit?traceId=…`. Le `traceId` circule par la
**query de la route** (plus de store intermédiaire depuis la migration).

### Archive d'audit (avenant à la décision 6)

L'état de travail — trace de travail (`AuditPoint[]`), findings, corrections et enregistrements
d'annulation — est **créé dès l'import d'une trace non propre** (`write_import_audit_archive`,
avec le résultat de la détection qui a posé `needs_review`), puis écrit sur disque **au fil
des actions**, dans `traces/{trace_id}/audit.json` (commande `audit_save_state`, écriture
atomique). Il n'est donc **plus volatil** : la sortie de la vue, ou la fermeture de
l'application, ne perd plus le travail. L'écriture à l'import est **best-effort** : un échec
est loggé et la vue relancera la détection. Les **aperçus** (réglage des poignées de suppression
et de routage) n'écrivent jamais — seuls les traitements effectifs sont archivés.

L'archive porte la **trace de travail**, ce qui restitue la carte, la liste et les zones
d'anomalie telles qu'elles étaient, **sans réexécuter la détection** ; elle conserve en outre les
enregistrements d'annulation, seule source du « avant / après » (points supprimés, tracé ORS
remplaçant) lors d'une consultation. Elle est relue par `audit_load_archive`, avec un repli
**silencieux** sur la détection si elle est absente, illisible, d'une version de format inconnue
ou rattachée à une autre trace. Une validation **écrase** l'archive de la session, marquée
`validated`. Le fichier est décrit dans
[DATA_STORAGE.md](./DATA_STORAGE.md#traces-trace_idauditjson--archive-daudit).

Trois modes d'entrée en découlent, décidés par le statut de la trace :

| Statut | Archive | Mode de la vue |
|---|---|---|
| `needs_review` | absente | **détection** (cas résiduel : trace importée avant ce comportement, ou écriture d'import échouée), puis archivage |
| `needs_review` | présente | **reprise** — archive créée à l'import, ou session interrompue ; entièrement modifiable |
| `clean` | présente | **consultation** : audit appliqué restitué ; **lecture seule verrouillée** si l'édition 3D dépasse le seuil, sinon modifiable |

> Une trace `needs_review` importée dispose donc de son archive **avant** toute ouverture de
> la vue : le volet Info de la carte affiche immédiatement les compteurs AR/RP, et `/audit`
> s'ouvre directement en reprise, sans rejouer la détection.

### Verrou d'édition 3D et déverrouillage

Un audit appliqué protège l'édition caméra déjà réalisée : le taux de segments **verrouillés**
(maximum des deux ratios 16:9 et 4:3, calculé par `src/utils/editionProgress.ts` à partir des
fichiers keyframes) est comparé à `Audit.Application.seuilVerrouEdition` (20 % par défaut,
1–100 %). **Au-dessus du seuil**, la consultation est verrouillée : corriger, annuler, éditer ou
réappliquer est exclu (gardes du store `audit.ts` et interface sans action), et le pied de la liste
remplace les trois entrées de l'éditeur (déports, portion) par **« Déverrouiller »**. Le dialogue
rappelle le **x %** réalisé et la perte à venir ; confirmer lève le verrou pour la session
(`unlockEdition`), sans supprimer les keyframes — la **réécriture du GPX** les supprime (les deux
ratios), et l'édition est à refaire sur la trace corrigée. **Sous le seuil**, l'audit appliqué
s'ouvre modifiable, sans avertissement ; le dialogue d'application signale néanmoins la perte
quand un taux > 0 est connu.

Le déverrouillage ouvre la session complète : les corrections archivées redeviennent annulables —
leurs instantanés sont dans l'archive et les identifiants stables restent cohérents —, l'éditeur de
trace et « Appliquer » sont de nouveau disponibles.

Le booléen `dirty` du store suit les modifications en attente : faux à l'ouverture d'un audit
validé intact, vrai après toute mutation. Il conditionne « Appliquer » (`canApply`) et la
confirmation de sortie (`hasUnappliedWork`) : un audit déverrouillé mais non modifié sort sans
message et sans réécriture.

Dès que la dernière anomalie est traitée (transition `pending > 0 → 0`), un dialogue propose la
sauvegarde (**Plus tard** / **Appliquer**) ; la reprise d'une archive portant du travail non
appliqué (session `needs_review` traitée, audit déverrouillé modifié) la propose à l'ouverture, et
toute nouvelle modification d'un audit déjà appliqué (déport, portion, correction) la repropose
quand `dirty` repasse à vrai. Aucune
proposition pour un audit `clean` intact. Quand une édition 3D existe, la confirmation
d'application prend le relais pour en annoncer la perte. La barre d'outils ne porte ni l'action
d'application ni le compteur de progression : le dialogue de proposition et la confirmation de
sortie en sont les seuls déclencheurs.

### Identifiants stables et index

Chaque point porte un **id stable** (`AuditPoint.id`, alloué par `next_point_id` et jamais
réutilisé). Les index de `Finding` (`peak`, `pairs`, `parts`, `core_ids`, `zone_ids`) sont
exprimés **dans l'espace de la trace de travail courante** (invariant C4) et sont donc
resynchronisés à chaque édition par `sync_indexes` ; les `*_ids` (identifiants stables) sont ce
qui survit à une suppression. C'est ce qui permet à l'annulation (`audit_undo_correction`) et à
l'absorption des faux positifs imbriqués de rester cohérentes après plusieurs corrections.

### Étendue des corrections et poignées de borne

Une correction — suppression ou routage — ne se limite plus à l'emprise détectée : `parts[0]`
reste **l'emprise de la détection** et ne bouge jamais, mais l'opérateur peut étendre la plage
**avant le début** et **après la fin**, jusqu'aux anomalies voisines non corrigées, qu'il ne doit
pas mordre. Le domaine est calculé **une seule fois** par `src/utils/auditRanges.ts` (écart
jusqu'aux anomalies voisines `pending` ou `fp`, bornes de la trace), partagé par le panneau et la
carte ; la garde d'imbrication du backend le rejoue en défense en profondeur.

Deux **poignées** — verte pour le début, rouge pour la fin — sont posées sur la carte dès
l'ouverture de la vue de suppression ou de routage. Leur représentation est celle des bornes de
la vue Altimétrie : le **pin Material** partagé de `src/utils/mapPins.ts` (pointe sur la
coordonnée, 24×30 px), le même que celui des portails de tunnel et des bornes de montée. Elles
sont ancrées aux **points de la trace** (`algorithms/segmentBounds`, départage des passages
superposés par l'indice courant — même moteur que Multiride) ; le glissement publie la plage
dans le store (`deleteRange` / `routeRange`), l'aperçu est recalculé au **pas de point** et non
au pixel.

- **Suppression** : les deux curseurs **restent** dans la trace, pour l'aller-retour comme pour
  la boucle. Seule la plage strictement entre eux (`[début+1, fin−1]`) est supprimée ; le bouton
  est désactivé quand aucun point ne les sépare. L'aperçu colore les conservés en bleu, dessine
  en **gris** la partie de trace qui disparaît et en **jaune** le vecteur qui la relie de bout en
  bout.
- **Routage** : les deux poignées sont les **ancres conservées** ; les points strictement entre
  elles sont remplacés par le tracé OpenRouteService.
- Le panneau d'action ne porte plus de curseurs : il affiche les pastilles Début/Fin et renvoie
  à la carte pour le réglage.
- Les étiquettes de points ne sont saisissables que par leur libellé visible : la boîte du
  marqueur, centrée sur le point, ne capte plus le geste destiné à une poignée posée au même
  endroit.

### Architecture

1. **Module backend** (`src-tauri/src/gpx_audit/`) — 16 fichiers :

   | Fichier | Rôle |
   |---|---|
   | `types.rs` | Modèle de données : `AuditPoint`, `Finding` (`FindingKind`, `FindingStatus`, `FindingPair`, `FindingPart`, `FindingContext`), `AuditParams`, `AuditState`, `AuditDetectionResult`, `LatLon`, `UndoRecord`. |
   | `geometry.rs` | Projection équirectangulaire locale et construction de la géométrie métrique (ANALYSE §2.2 / §2.4). |
   | `consolidation.rs` | Consolidation préalable : suppression des points redondants à moins de σ du dernier point conservé (ANALYSE §2.3). |
   | `ar.rs` | Détecteur **AR** — aller-retours ponctuels (rebonds, aiguilles). |
   | `rp.rs` | Détecteur **RP** — boucles de giratoire (cumul d'angle, quantification, gardes anti-aiguille). |
   | `anchor.rs` | Ancres d'accès d'une boucle RP (`rpAnchorIndices`, ANALYSE §13) — calcul dérivé et lazy. |
   | `pipeline.rs` | Orchestration de la détection : chargement GPX → consolidation → géométrie → AR → RP → fusion et renumérotation des findings (pendant de `runAudit()`). |
   | `corrections.rs` | Moteur de correction : `sync_indexes`, `apply_delete`, `apply_route`, `mark_fp` / `unmark_fp`, `undo_correction`, garde d'imbrication, absorption des faux positifs (CORRECTIONS §3 à §9). |
   | `edit.rs` | **Éditions manuelles de la trace** : `apply_edit` (déport du départ/arrivée, portion), `reroute_segment` (profil ORS ou ligne brisée manuelle), `undo_edit`, `remove_edit` — plages, ids stables, ancres conservées, absorption des faux positifs, réalignement des findings. |
   | `preview.rs` | Aperçu **prospectif** d'une suppression : points conservés (bleu) / supprimés (gris), tronçons bleus des conservés, tracé gris et vecteur jaune de la plage supprimée. Les curseurs restent dans la trace ; la plage n'est bornée qu'à la trace. Recalculé à chaque pas de point. |
   | `overlay.rs` | Éléments de rendu : étiquettes des points et ancres de routage (IHM §5.1 / §5.4) — calculs métriques côté Rust, création des marqueurs côté front. |
   | `routing.rs` | Contrat d'échange avec OpenRouteService, partie algorithmique : test d'identité des deux tracés (longueurs à 2 %, Hausdorff ≤ 15 m). Le réseau vit côté front (`useAuditOrs.ts`). |
   | `export.rs` | Réécriture du GPX après audit (CORRECTIONS §5.4, IHM §20) : la trace de travail est écrite **telle quelle** (invariant C10), l'entête du source n'est pas reconstruite. |
   | `migration.rs` | **D1** (registre pré-audit ignoré) et **D2c** (purge des `cleaning.*.json` hérités) — câblés depuis `import_gpx.rs` (`load_registry` / `get_mode_dir`). |
   | `archive.rs` | **Archive d'audit** persistée (`traces/{trace_id}/audit.json`) : `AuditArchive`, `archive_path`, `build_archive`, `save_archive` (écriture atomique) et `load_archive` (lecture **tolérante** : archive absente, illisible, d'une version inconnue ou d'une autre trace → `None`). |
   | `commands.rs` | Les **16 commandes Tauri** publiques + leurs implémentations testables sans `AppHandle`. |

2. **Store Frontend** (`src/stores/audit.ts`) — Pattern Setup Store, état **archivé** au fil des actions :
   - Types miroir des structs Rust (`AuditParams`, `AuditPoint`, `Finding`, `FindingKind`, `FindingStatus`, `AuditState`, `AuditDetectionResult`, `AuditArchive`, `DeletePreview`, `FindingOverlay`).
   - Actions de détection (`runAudit`), de sélection (`selectFinding`), de correction (`applyDelete`, `applyRoute`, `markFp`, `unmarkFp`, `undoCorrection`), d'aperçu (`previewDelete`, `mapOverlay`) et **`validateAndRewrite`** (bouton « Appliquer » : refuse tant qu'un finding est `pending`, réécrit le GPX sans fermer la vue — les déports et portions restent possibles —, non annulable — décision 8).
   - **Persistance** : `persist` (interne) écrit l'archive après la détection et après **chaque** traitement ; un échec d'écriture est signalé par une notification sans interrompre le traitement. `restore(traceId, { clean, locked })` recharge l'état depuis l'archive **et positionne le mode** — même sans archive, une trace `clean` au-dessus du seuil d'édition 3D reste verrouillée ; `dirty` reflète les modifications en attente (`!archive.validated`). États `isConsultation`, `dirty` et `archivedAt` ; en consultation, `assertEditable()` refuse les actions et `canApply` est faux — ailleurs, il exige `dirty`, aucune anomalie `pending` et un traitement (ou une édition). `hasUnappliedWork` commande la confirmation de sortie. `unlockEdition()` lève le verrou pour la session. `validateAndRewrite` supprime les keyframes des deux ratios après la réécriture (l'édition 3D est invalidée), puis marque l'archive `validated`.
   - `reset()` : appelé à la sortie de la vue (décision 9) — il vide l'état en mémoire, **pas** l'archive.

3. **Vue** (`src/views/Audit.vue`, route `/audit`, lazy loading) :
   - Plein écran (style Accueil/EditionCamera) : toolbar + carte Mapbox + panneau des anomalies (drawer gauche, 340 px) + panneau d'action + drawer Paramètres. Le **panneau d'action** est ancré en **haut à gauche de la carte** (16 px), au contact de la liste des anomalies qu'il complète : choix d'ergonomie assumé, la spec IHM §6 de l'archive de conception prescrivant l'inverse (haut à droite).
   - **Mode d'entrée** : la vue charge le registre des traces, lit `audit_status` et, pour une trace `clean`, calcule le taux de segments verrouillés de l'édition caméra (maximum 16:9 / 4:3) avant de le comparer à `Audit.Application.seuilVerrouEdition` : `restore(traceId, { clean, locked })` ouvre alors la consultation verrouillée ou modifiable. Hors `clean`, elle reprend l'archive (ou lance `runAudit` en son absence) — une trace `clean` sans archive se contente d'un message d'information.
   - Garde-fou : sans `traceId` en query, retour à l'accueil avec notification.
   - `onBeforeRouteLeave` : en consultation verrouillée, sortie **silencieuse** ; sinon **confirmation** si un travail reste à appliquer (`hasUnappliedWork`), avec deux messages — anomalies encore à traiter, ou fichier GPX corrigé non créé alors que tout est traité. Un audit appliqué déverrouillé sans modification, ou rouvert sous le seuil, sort sans message. Puis `auditStore.reset()` (décision 9).
   - **Après application** : la vue reste ouverte (le store n'est pas réinitialisé) — les déports et portions restent accessibles ; `canApply` ne redevient vrai qu'après une nouvelle modification, alors proposée par `SaveProposalDialog` (à défaut, la confirmation de sortie), et la sortie sans nouvelle modification est silencieuse. La barre d'outils ne porte ni l'action d'application ni le compteur de progression.

4. **Composants** (`src/components/Audit/`) : `AuditToolbar.vue` (retour, titre, chip **Consultation** daté — l'action d'écriture du GPX vit dans `SaveProposalDialog` et la confirmation de sortie, pas dans la barre), `AuditFindingsPanel.vue` (cartes encadrées par anomalie et par modification, sparkline altimétrique **brute** de la trace de travail avec la plage dans la couleur d'état ; pied avec les boutons de déport et de portion, l'annulation de la dernière modification — remplacés par un unique bouton **« Déverrouiller »** en consultation verrouillée ; la synthèse a été retirée), `AuditActionPanel.vue` (prop `readonly` : descriptions conservées, actions masquées ; **sans curseurs** — les bornes se règlent par les poignées de la carte), `AuditEditPanel.vue` (panneau de l'éditeur de trace), `AuditEditSegmentMenu.vue` (Voiture/Vélo/Manuel, validation du tracé manuel), `AuditMap.vue` (3ᵉ instance Mapbox GL, avec `auditMapFeatures.ts` et `auditMapLayers.ts`), et `dialogs/` (`ConfirmExitDialog.vue` — deux messages, `ConfirmApplyDialog.vue` — avertit de la perte de l'édition 3D, `UnlockEditionDialog.vue` — x % réalisé et perte des keyframes, `SaveProposalDialog.vue` — proposition de sauvegarde).

   **Panneau de routage automatique** : dès qu'une anomalie `pending` est sélectionnée, le panneau s'ouvre sur le **routage** — les ancres verte (début) et rouge (fin) sont posées et la requête ORS part. Elle est relancée à chaque déplacement d'ancre sur un nouveau point (anti-rebond 300 ms) ; `requestRoutes` **remplace** la requête en vol (compteur de génération, annulation silencieuse), et l'aperçu est vidé pendant le calcul. Tracés identiques → un seul tracé **violet** à la largeur de la trace sur liseré blanc et bouton « Appliquer le routage » ; différents → voiture (violet clair, plus large) **sous** le vélo (violet foncé), le profil coché portant le liseré blanc, radios + « Appliquer ». Un séparateur ferme la section avec **Faux positif**, **Suppression de points** et **Fermer**. Les aperçus sont empilés **au-dessus** des traits d'anomalie ; le recadrage sur l'union a lieu une seule fois par anomalie, pas à chaque déplacement d'ancre.

   **Éditeur de trace** (`AuditEditPanel.vue`, `AuditEditSegmentMenu.vue`) : trois modes ouverts depuis le pied de `AuditFindingsPanel` — `start`, `end`, `portion` —, portés par le store (`editorMode`, `editorNodes`, `editorProfiles`, `editorCoords`, `editorStatus`). Déport : ancre de reprise/sortie accrochée à la trace, puis points libres ; si plusieurs passages sont proches, `editorAnchorCandidates` regroupe les index consécutifs et affiche des **étiquettes numérotées cliquables**. Portion : début sur la trace, points intermédiaires libres, fermeture par un clic sur la trace. Chaque segment est routé par `useAuditOrs` (un calcul à la fois) ou manuel ; les extrémités libres sont aimantées par `snapPoint` (commande `hermes_ors_snap`, repli HeiGIT), et l'altitude ORS (troisième coordonnée) est conservée jusqu'aux points insérés. « Terminer » construit la charge utile (`utils/auditEdit.ts`) et appelle `audit_apply_edit`. Après application, un clic sur un segment sélectionne `selectedEditSegment` et ouvre le menu (`audit_reroute_segment`) ; un segment manuel expose des poignées : **sommets déplaçables** et **point médian par sous-segment** (dépôt = nouveau sommet, subdivision récursive). La sélection cadre la modification ou le segment à **80 %** (`framePadding`, réserve du menu) ; l'ouverture d'un déport cadre la carte sur l'extrémité à **~2 km**. `audit_remove_edit` supprime une édition (restauration par ancres conservées), `audit_undo_edit` défait la dernière. `pruneEdits` élague les segments dont un point a disparu après une correction.

5. **Composable réseau** (`src/composables/useAuditOrs.ts`) : requêtes OpenRouteService (profils voiture et vélo, deux clés en bascule automatique sur quota épuisé — `Systeme.Key.openRouteServiceClePrimaire` / `Systeme.Key.openRouteServiceCleSecondaire`, chiffrées en AES-256-GCM). Chaque appel remplace le précédent ; un résultat périmé est ignoré sans notification.

6. **Carte** (`AuditMap.vue`) : 3ᵉ instance Mapbox GL, **distincte** de `Accueil/Map.vue` et de `Edition/EditionMap.vue`. Elle affiche la trace de travail (indigo), les zones d'anomalie (teal sans liseré hors sélection, couleur d'état épaissie et liserée pour la sélection), les aperçus (points restylés, tracé gris des points supprimés, vecteur jaune, routage violet) et les **poignées draggables** de suppression et de routage — pins vert/rouge partagés avec Multiride et Altimétrie. Elle porte en plus les segments d'édition (une famille de couches par nature : départ, portions, arrivée — largeurs décroissantes 10/8/6 px, départ dessous pour rester visible), les pins des extrémités (vert/rouge, darken-3 si déportées), les poignées médianes et les sommets des tracés manuels, les étiquettes numérotées des ancres candidates et l'aperçu du chemin en cours d'édition. Chaque vue monte et détruit sa propre instance (`onUnmounted` → `map.remove()`).

### Migration et purge (D1 / D2c)

- **D1 — registres pré-audit** : `load_registry` détecte la sous-chaîne quoteé `"cleaning_status"`
  dans `traces.json` et retourne alors une liste **vide**, **sans jamais réécrire le fichier**.
  Les traces importées avant la migration disparaissent de l'interface ; leurs fichiers GPX
  restent intacts sur disque. Le registre est réécrit au prochain import, au nouveau format.
- **D2c — artefacts hérités** : `get_mode_dir` (point de passage unique de toutes les commandes)
  appelle `cleanup_obsolete_cleaning_files`, qui supprime les fichiers `cleaning.*.json`
  résiduels de tous les dossiers de traces. **Idempotent** et **silencieux** (D3b — aucun log,
  aucune erreur remontée). Le dossier hérité `cleaning/` de l'ancien agencement plat est par
  ailleurs supprimé par `migrate_mode_storage`.
- **Surcharges orphelines** : d'éventuelles surcharges `Nettoyage.*` dans `config.toml` /
  `config-dev.toml` sont sans effet (le namespace n'existe plus) et peuvent être supprimées
  manuellement — voir [DATA_STORAGE.md](./DATA_STORAGE.md).

### Commandes Tauri du module Audit

| Commande | Description |
|----------|-------------|
| `audit_run_detection(trace_id, params)` | Charge le GPX, consolide, détecte AR + RP et retourne la trace de travail, les findings et la distance totale. Aucune persistance. Seule commande à lire le GPX. |
| `audit_map_overlay(points, findings, close_m)` | Éléments de rendu : ancres de routage des boucles RP et étiquettes des points (lazy, recalculé à chaque rendu). |
| `audit_delete_preview(points, finding, start, end, close_m)` | Aperçu **prospectif** d'une suppression — la trace de travail n'est pas modifiée. |
| `audit_routes_identical(car, car_distance, bike, bike_distance)` | Test d'identité des deux tracés ORS (2 %, Hausdorff ≤ 15 m dans les deux sens). |
| `audit_apply_delete(trace_id, …, ds, de, next_point_id)` | Applique la suppression `[ds, de]`, resynchronise les index, absorbe les faux positifs imbriqués, enregistre l'undo. |
| `audit_apply_route(trace_id, …, coords, profile, next_point_id)` | Remplace le segment par le tracé OpenRouteService (profil `car` / `bike`) ; `coords` est un `RoutePoint[]` qui porte l'altitude ORS. |
| `audit_mark_fp(findings, finding_id)` / `audit_unmark_fp(findings, finding_id)` | Marque / démarque une anomalie en faux positif. |
| `audit_undo_correction(trace_id, points, findings, finding_id)` | Annule la correction d'une anomalie (restaure les points, retire les points insérés, réintègre les faux positifs absorbés). |
| `audit_validate(trace_id, points, findings)` | **Point de non-retour.** Refuse tant qu'un finding est `pending`. Réécrit le GPX (backup `.orig` une seule fois), régénère geojson/stats/hash et pose `audit_status = "clean"` **et** `audit_archived = true`. Écrit le GPX **avant** `traces.json`. |
| `audit_apply_edit(trace_id, points, findings, edits, payload)` | Applique une édition de trace (déport du départ/arrivée ou portion) : remplace la plage, insère le bloc aux ids stables, crée le `TraceEdit` (segments, ancres, undo), refuse un recouvrement d'anomalie à traiter et absorbe les faux positifs recouverts. Retourne `{ points, findings, edits }`. |
| `audit_reroute_segment(trace_id, points, findings, edits, edit_id, segment_index, profile, coords)` | Remplace les points internes d'un segment : ORS (voiture/vélo, avec altitude) ou ligne brisée manuelle (sommets). Met à jour le profil, les ids insérés et le compteur de ré-routages (ORS uniquement). |
| `audit_undo_edit(trace_id, points, findings, edits)` | Défait la dernière édition : retire ses points insérés, restaure les points remplacés à hauteur de ses ancres, restitue les faux positifs absorbés. |
| `audit_remove_edit(trace_id, points, findings, edits, edit_id)` | Supprime une édition appliquée, même non dernière : restauration par ancres conservées ; refusée si une autre édition s'appuie sur ses points. |
| `audit_save_state(trace_id, params, total_distance_m, points, findings, edits, validated)` | Écrit l'**archive d'audit** (`audit.json`, écriture atomique) et retourne son horodatage. Appelée après la détection puis après **chaque** traitement ou édition ; `validated = true` après une validation réussie. Jamais appelée par les aperçus. |
| `audit_load_archive(trace_id)` | Relit l'archive d'une trace (`None` si absente, illisible, d'une version inconnue ou d'une autre trace) — reprise d'une session interrompue et consultation d'un audit appliqué. |

> Référence complète des **131 commandes** Tauri dans [COMMANDS.md](./COMMANDS.md).

### Paramètres (`Audit.*`)

Le namespace `Audit.*` de `settings.default.toml` expose 4 catégories dans le drawer de la vue
`/audit` :

| Catégorie | Paramètres |
|---|---|
| `Audit.Consolidation` | `seuil` (0,5 m) — seuil de fusion des points consécutifs avant analyse. |
| `Audit.AR` | `toleranceDeg` (20°), `seuilPaireM` (50 m), `maxPaires` (5), `branchesMaxM` (200 m). |
| `Audit.RP` | `seuilFermetureM` (15 m), `angleMinDeg` (270°). |
| `Audit.Application` | `nom` — type `string` (type ajouté au système de paramètres pour ce besoin), nom inséré dans le bloc d'audit du GPX exporté ; `seuilVerrouEdition` — type `int` 1–100 %, défaut 20 %, au-delà duquel un audit appliqué s'ouvre verrouillé (taux d'édition 3D = maximum des ratios 16:9 / 4:3 ; comparé strictement, donc 100 % ne verrouille jamais). |

Les paramètres sont assemblés en `AuditParams` par la vue (`buildParams()`) et transmis à
`audit_run_detection`. Les **clés de licence Mapbox et OpenRouteService** ne sont pas dans ce
namespace : elles sont regroupées dans le groupe **système** `Systeme.Key`
(`mapBox`, `openRouteServiceClePrimaire`, `openRouteServiceCleSecondaire`), donc saisies depuis le
drawer de la vue Accueil et lues **par chemin** partout ailleurs (`useAuditOrs.ts` pour le routage,
`Map.vue` / `AuditMap.vue` / `EditionMap.vue` pour le token Mapbox). La vue `/audit` masque les
sections système (`show-system=false`) : elle consomme les clés sans les exposer.

## Passage multiples (`/multiride`)

Une trace **valide** (auditée) peut contenir des portions **parcourues plusieurs
fois** : aller-retour sur un tronçon, reconnaissance repassant sur une section,
boucle locale reprenant un chemin. Le module Multiride les détecte, les qualifie
par un sens et les fait valider — c'est la **seconde barrière** du parcours,
entre l'audit et l'édition caméra.

Portage de la spécification « Multi-Sens » : le pipeline rééchantillonne la trace
à pas quasi constant, apparie les points spatialement superposés, les chaîne en
*runs*, assemble les runs en segments — en préservant les frontières
aller/retour — et qualifie le sens de chaque emprunt. Les algorithmes sont des
**portages** : les documents de référence décrivent la version d'origine, cette
implémentation fait foi.

### État, barrière et fichier

Deux artefacts, comme pour l'audit — un **fichier de description** dans le
dossier de la trace (`multiride.json`) et un **statut** dans le registre
(`multiride_status`) :

| `multiride_status` | Signification | Édition caméra |
|---|---|---|
| `null` | Détection jamais jouée (registres antérieurs au module) | **accessible** (permissif) |
| `"none"` | Détection jouée, aucune portion répétée | accessible |
| `"pending"` | Au moins un passage reste à valider | **fermée** — redirection vers `/multiride` |
| `"validated"` | Passages validés par l'utilisateur | accessible |

**Complétude** (`multiride_complete`) : `true` quand **chaque segment** a reçu un
verdict — approuvé ou écarté. Distinct du statut : une validation globale peut
être posée alors que des segments restent à examiner. Ce drapeau colore l'icône
`mdi-repeat` de la carte (verte seulement si la validation est globale **et**
complète, jaune sinon) et il est rattrapé par `get_traces` sur les registres
antérieurs — une fois calculé, il est persisté.

Le statut vit dans le registre — et non dans le fichier — pour la même raison que
`audit_archived` : la carte du circuit doit connaître la barrière **sans lire de
fichier ni appeler l'IPC** au montage de l'accueil. Le fichier, lui, est le
**contrat de sortie** du module : il sera consommé par la Visualisation, et sert
en même temps d'état de travail à la vue. Sa description est dans
[DATA_STORAGE.md](./DATA_STORAGE.md#traces-trace_idmultiridejson--description-des-passages-multiples).

**Point de contrat** : les bornes `point_entree` / `point_sortie` du fichier sont
des numéros de points du **GPX d'origine** (1-based), et non des indices de la
trace nettoyée — un point écarté au dédoublonnage ne décale donc pas la
correspondance, et la jointure avec le GPX tombe juste (annexe 13.6 de la
spécification). C'est la raison d'être de la table de provenance conservée par la
géométrie (`projection::MultirideGeom::raw_index`).

### Déclenchement de la détection

La détection est **automatique**, jamais déclenchée par la seule ouverture de la
vue :

- à l'**import**, lorsque la détection d'anomalies conclut `"clean"` — la trace
  entre directement dans le parcours, la détection est jouée dans la foulée ;
- par **`audit_validate`**, sur le GPX **corrigé** et dans la commande qui le
  réécrit — ce qui garantit qu'il n'existe aucun état où le GPX est corrigé mais
  le statut périmé ;
- à l'**enregistrement d'un paramètre** de détection, depuis la vue : la
  détection affichée n'est plus celle que les réglages décrivent, elle est donc
  rejouée sans geste supplémentaire — le bouton de relance a été retiré. Le
  déclencheur est l'enregistrement, jamais la frappe, et une détection restituée
  n'est pas relancée à l'ouverture.

Dans les deux cas la détection est **best-effort** : un échec (y compris un
panic, l'algorithme manipulant des indices calculés) laisse la trace non
détectée — donc permissive — plutôt que de faire échouer l'import ou l'audit. La
détection lancée depuis la vue, elle, remonte ses erreurs à l'utilisateur.

### Architecture

1. **Module backend** (`src-tauri/src/gpx_multiride/`) :

   | Fichier | Rôle |
   |---|---|
   | `types.rs` | Contrat de données : `MultirideParams`, `MultiridePassage`, `MultirideArchive`, `MultirideSens`, et la dérivation du statut. |
   | `projection.rs` | Projection équirectangulaire locale, dédoublonnage à 5 cm, provenance (`raw_index`). |
   | `resample.rs` | Rééchantillonnage à pas quasi constant, curseur de provenance, plafond de 120 000 points. |
   | `runs.rs` | Appariement des points superposés (index spatial en grille, trois filtres) et chaînage en runs maximaux. |
   | `segments.rs` | Assemblage : phases A/B/C itérées, préservation des frontières aller/retour, Passe D de fusion intra-segment. |
   | `direction.rs` | Qualification du sens d'un emprunt, par score cumulé de `cos(Δcap)`. |
   | `adjustments.rs` | Gestes manuels, fonctions pures : approbation d'un segment, fusion avec le précédent, marquage faux positif, entrée de l'édition des bornes dans la chaîne d'annulation. |
   | `editing.rs` | Édition des bornes d'un emprunt, fonctions pures : déplacement, instantané d'avant la première édition, restauration. |
   | `file.rs` | Écriture atomique et lecture tolérante du fichier de description, à la nomenclature de la spécification. |
   | `detection.rs` | Orchestration du pipeline et projection du résultat sur le contrat. |
   | `commands.rs` | Les **9 commandes** Tauri et leurs implémentations testables sans `AppHandle`. |

2. **Store Frontend** (`src/stores/multiride.ts`) — Pattern Setup Store :
   - Types miroir des structs Rust (`MultirideParams`, `MultiridePassage`,
     `MultirideBornesAvant`, `MultirideArchive`, `MultirideDetectionResult`).
   - État `currentTraceId`, `archive`, `selectedSegment`, `analysisDurationMs`,
     `loading` ; getters `passages`, `segmentNumbers`, `segmentCount`, `status`,
     `needsValidation`, `repeatedKm`, **`hasAdjustments`** (les
     gestes qui changent le résultat — écarté, fusionné, bornes éditées —, et
     donc le verrouillage des paramètres), **`treatedSegmentCount`** (les verdicts
     — approuvé, écarté —, le `x` du compteur), `falsePositiveSegmentCount` et
     `pendingSegmentCount`.
   - Actions `runDetection`, `restore`, **`validateSegment`**,
     **`setPassageBounds`**, `mergeSegment`, `toggleFp`, **`undoSegment`**,
     `validate`, `reset` ; helpers `segmentPassages`, `referenceOf`,
     `previousSegmentPassages`.
   - Le store ne fait **aucun calcul métier** : tout le travail lourd est délégué
     aux commandes.

3. **Vue** (`src/views/Multiride.vue`, route `/multiride`, lazy loading) :
   - Plein écran : toolbar + carte Mapbox + panneau latéral des segments + drawer
     Paramètres. Le `traceId` circule par la **query** de la route.
   - **Mode d'entrée** : la vue restitue la description écrite (`multiride_load`)
     et ne relance la détection que si elle est absente ou inexploitable. Une
     détection restituée n'est **pas** relancée, même si ses paramètres diffèrent
     des réglages courants : ouvrir la vue ne doit pas écraser des gestes.
   - **Relance automatique** : enregistrer un paramètre rejoue la détection. Les
     réglages du drawer n'alimentent qu'un brouillon local tant qu'ils ne sont
     pas enregistrés, si bien que comparer les valeurs suffit — sans
     temporisation. Les paramètres sont inaccessibles dès qu'un geste change le
     résultat ou qu'une analyse est en cours : le bouton est grisé et le drawer
     se referme, une relance écrasant les gestes et un second enregistrement
     pendant l'analyse restant sans effet.
   - **Édition des bornes** : à la sélection d'un segment **sans verdict** (ni
     approuvé, ni écarté), la fenêtre d'action ouvre directement le **sélecteur
     d'emprunt** sur la **référence** ; un segment approuvé ou écarté garde ses
     gestes. L'utilisateur choisit un **emprunt** — les lignes sont teintées par
     sens : référence verdâtre, retour rougeâtre, aller jaunâtre — et déplace ses
     deux extrémités, accrochées aux points de la trace, sur la carte. L'état
     d'édition (`editing`, `boundsDraft`) est **local à la vue** — c'est un mode
     d'interface, pas une donnée du fichier ; la commande
     `multiride_set_passage_bounds` recalcule kilomètres et coordonnées depuis le
     GPX et écrit le fichier à chaque relâchement. Les enregistrements sont
     sérialisés : deux gestes rapprochés ne peuvent pas croiser leurs écritures.
     Refusée sur un segment approuvé ou écarté. La fenêtre est **unique** : la
     liste des emprunts et les gestes y cohabitent, et l'emprunt sélectionné
     prend une teinte plus soutenue de sa couleur de sens avec un liseré de la
     couleur pure. Le texte des poignées reprend celui de l'audit : « Déplacez
     les poignées verte (début) et rouge (fin) : l'itinéraire est recalculé
     automatiquement. » L'en-tête est le résumé du segment, sans titre « Bornes
     du segment ». Le pied réunit **Valider** — remplacé par **Annuler la
     validation** quand le segment est approuvé —, **Fusionner** — avec
     **Annuler la fusion** juste dessous quand la fusion est le prochain geste à
     défaire —, **Faux positif** — remplacé par **Annuler le faux positif** quand
     le segment est écarté —, **Annuler l'édition des bornes** quand les bornes
     sont le prochain geste à défaire, puis **Fermer**. L'ordre d'annulation du
     store (verdict, bornes, fusion) décide du bouton proposé ; Valider et Faux
     positif referment l'édition des bornes pour montrer le verdict.
   - **Sortie** : sans validation, la **proposition de sauvegarde** s'ouvre dans
     son contexte de sortie — la même modale qu'à la fin de l'examen, avec le
     nombre de segments encore à examiner. **Rester** referme la proposition et
     garde la vue ouverte sans rien enregistrer ; **Quitter** sort sans valider
     (l'archive conserve la détection et ses ajustements) ; **Sauvegarder**
     valide puis revient à l'accueil. Une détection validée sort silencieusement. Le
     store est réinitialisé, le fichier survit.
   - **Proposition de validation** : quand le dernier segment reçoit son verdict
     (transition `pending > 0 → 0`), un dialogue propose la validation —
     **Plus tard** / **Sauvegarder** —, avec l'action principale pleine (même
     `variant` que la confirmation de sortie, couleur de validation). La reprise
     d'une détection restituée déjà entièrement examinée la propose également à
     l'ouverture. Aucune proposition pour une détection sans passage ou déjà
     validée.
   - **Validation** : elle lève la barrière et **revient à l'accueil** ;
     l'édition caméra s'ouvre depuis la carte du circuit, plus depuis cette vue.
     Elle est proposée par la modale de sauvegarde (fin d'examen ou sortie),
     pas par un bouton de la barre.

4. **Composants** (`src/components/Multiride/`) :
   - `MultirideToolbar.vue` : retour, titre, chip d'état (« Validé », daté, ou
     « Aucun passage multiple » — rien tant que les passages restent à valider)
     et panneau Paramètres. Ni compteur d'avancement, ni bouton de validation :
     la modale de sauvegarde les porte. Ni relance manuelle — elle est
     automatique —, ni accès à l'édition caméra.
   - `MultirideSegmentsPanel.vue` : un bloc par segment — en-tête (longueur et
     début de l'emprunt de **référence**), **indicateur vert de verdict** (un
     segment approuvé ou écarté affiche le même check) et **icône de fusion**
     alignés à droite, **profil altimétrique lissé** (composant partagé
     `ProfileSparkline.vue`, alimenté par `altimetrie.json`, replié sur les
     altitudes brutes à défaut) avec une bande par emprunt dans la couleur de son
     sens, et emprunts (référence, retours, allers) dont le libellé de sens est
     en couleur vive et les mesures — début et longueur — en blanc, à la
     typographie des cartes d'audit (libellé discret, valeur plus grande). La
     carte ne porte **aucune action** — ni validation, ni poubelle de faux
     positif : les gestes appartiennent à la fenêtre d'action.
   - `MultirideActionPanel.vue` : la **fenêtre d'action** du segment sélectionné,
     ouverte par le clic sur la ligne ou sur un emprunt de la carte. C'est une
     **fenêtre unique** : la liste des emprunts teintée par sens — l'emprunt
     sélectionné prend sa couleur plus soutenue et un liseré pur — et le pied
     portant **Valider / Annuler la validation**, **Fusionner / Annuler la
     fusion** (le second sous le premier), **Faux positif / Annuler le faux
     positif**, **Annuler l'édition des bornes** quand elle est le prochain geste
     et **Fermer**. L'en-tête est le résumé du segment ; les gestes impossibles
     sont grisés, leur info-bulle en donne le motif. L'édition des bornes est
     refusée sur un segment approuvé ou écarté, dont la liste reste consultable.
   - `MultirideSynthesis.vue` : la synthèse, qui ferme le panneau sous la liste
     des segments et reste repliée tant qu'on ne la demande pas. Les paramètres
     actifs s'y lisent un par ligne.
   - `multirideFormat.ts` : les libellés partagés par le panneau et la fenêtre
     d'action — kilomètres à la française, en-tête de segment, plage de points —
     et les types de l'édition (`MultirideBoundsDraft`, `MultirideEditTarget`).
   - `MultirideMap.vue` : **4ᵉ instance Mapbox GL**, distincte des autres. Trace de
     fond (bleu, épaisseur 4), emprunts en trois couches (une par sens, pour que la
     référence — la plus épaisse — reste **sous** celles qui la recouvrent), bornes
     de la trace, popups, survol et cadrage. Chaque vue monte et détruit sa propre
     instance. La couche des bornes porte un **filtre explicite sur `kind`**
     (`start` / `end`) : Mapbox pose sinon un cercle à **chaque sommet** de la
     trace, la source mêlant la LineString et ses deux Point. En édition, deux
     **poignées** `Marker` draggables — les **pins** vert (début) et rouge (fin)
     de `utils/mapPins`, communs aux trois vues cartographiques — s'accrochent aux
     points de la trace via `algorithms/segmentBounds` ; le glissement publie un
     brouillon, redessine le trait de l'emprunt et coupe le panoramique de la
     carte.
   - `multirideMapLayers.ts` / `multirideMapFeatures.ts` : contrat de rendu
     (palette, épaisseurs, libellés) et construction des features — la portion
     complète d'un emprunt est découpée dans les points de la trace, le fichier ne
     portant que ses bornes. La palette est **partagée avec le panneau des
     segments** (ruban et libellés de sens) : trace de fond bleue, **référence
     verte**, **aller vert-lime**, **retour rouge**.
   - `dialogs/ConfirmExitDialog.vue` : confirmation de sortie avec la barrière
     encore levée.

5. **Gestes manuels** (`adjustments.rs`) — fonctions **pures**, l'écriture
   appartenant aux commandes. **Deux ordres de gestes, et deux règles** :
   - un **verdict** — approuver, écarter — porte sur le segment dans son état
     courant, et les deux verdicts s'excluent : un segment exclu de l'export ne
     s'approuve pas, et écarter un segment approuvé **efface** l'approbation, qui
     ne conserve aucune donnée ;
   - une **fusion** réorganise la détection sans la juger : emprunts repris dans
     l'ordre de la trace, fusionnés deux à deux **de même sens** et séparés d'au
     plus **1 km** (`MERGE_MANUAL_TOL_KM`, indépendant du réglage de fusion de la
     détection) ; le premier emprunt devient la référence, les anciennes
     références non-tête basculent en « aller ». Refusée quand un des deux camps
     est écarté, elle laisse le segment fusionné **approuvable** — le résultat est
     un segment **neuf**, qui perd les approbations de ses deux camps ;
   - l'**annulation** défait un geste par segment, le verdict **avant** la fusion,
     et la **réinitialisation** rejoue la détection avec les paramètres
     enregistrés — elle est déterministe — plutôt que d'en conserver une copie.
     Cette dernière — la commande `multiride_reset` — n'a plus de bouton dans la
     vue : elle reste au catalogue, en attendant que le besoin se représente.

   Une fusion enregistre les emprunts d'avant (`avant_fusion`) : elle est
   destructive et ne se recalcule pas. Cet instantané portant l'état complet des
   emprunts — enregistrements et approbations compris —, une **chaîne de fusions**
   (un segment absorbe son précédent puis le suivant) s'annule pas à pas, de la
   plus récente à la plus ancienne.

   **Tout geste invalide la validation de la détection** : elle portait sur un
   état qui n'est plus celui-ci. Les commandes **reposent le statut** dans le
   registre dans la même passe — c'est lui que lisent la carte du circuit et le
   garde-fou de l'édition caméra, et la barrière se referme sans attendre un
   rechargement. Une **relance**, elle, repasse le statut à `pending` par
   construction : le résultat produit est neuf, l'utilisateur ne l'a pas vu.

### Commandes Tauri du module Multiride

| Commande | Description |
|----------|-------------|
| `multiride_detect(trace_id, params)` | Relit le GPX, rééchantillonne, apparie, assemble et qualifie les emprunts ; écrit `multiride.json` et pose le statut (`none` / `pending`). |
| `multiride_load(trace_id)` | Relit la description d'une trace (`null` si absente, illisible, d'une version inconnue ou rattachée à une autre trace). |
| `multiride_validate_segment(trace_id, archive, segment)` | **Approuve** un segment dans son état courant — un vrai passage multiple, rien à changer — et réécrit la description. Refusé sur un segment écarté ; ouvert sur un segment fusionné. Si ce geste laisse **tous** les segments jugés, la détection passe automatiquement à `validated`. |
| `multiride_merge_segment(trace_id, archive, segment)` | Fusionne un segment avec le précédent, enregistre les emprunts d'avant (`avant_fusion`) et réécrit la description. Refusé quand un des deux camps est écarté. |
| `multiride_toggle_fp(trace_id, archive, segment)` | Marque ou démarque un segment en faux positif, et réécrit la description. Refusé sur un segment fusionné. |
| `multiride_undo_segment(trace_id, archive, segment)` | Annule un geste : retire le verdict — approbation, marqueur —, ou réinstalle les emprunts d'avant une fusion. |
| `multiride_reset(trace_id, archive)` | Rejoue la détection avec les paramètres enregistrés ; la validation tombe, comme pour tout autre geste. |
| `multiride_validate(trace_id, archive)` | **Point de sortie explicite** : marque l'état `valide` et pose `multiride_status = "validated"`, ce qui lève la barrière. La vue ne l'appelle plus : la validation est automatique quand tous les segments ont un verdict. |

Chacune des commandes de geste réécrit la description **et repose le statut** :
un geste invalide la validation de la détection, et la barrière de l'édition
caméra doit se refermer dans la même passe. Ce sont aussi les seules commandes
du module qui exigent l'entrée du registre, après la détection et la validation.

### Paramètres (`Multiride.*`)

Le namespace expose une catégorie dans le drawer de la vue `/multiride` :

| Catégorie | Paramètres |
|---|---|
| `Multiride.Detection` | `tolerance` (10 m), `longueurMin` (100 m), `pasEchantillonnage` (4 m), `fusionReferences` (100 m). |

Les quatre paramètres portent l'essentiel du réglage de la détection : `tolerance`
décide que deux points sont « au même endroit », `longueurMin` filtre les
micro-répétitions, `pasEchantillonnage` règle la granularité de l'analyse, et
`fusionReferences` recoud les fentes courtes — sans jamais franchir une frontière
entre deux sens, qui est tranchée par la géométrie et non par ce seuil.

## Détection des communes (module Communes)

La fonctionnalité détermine les **communes traversées** par une trace nettoyée
et, pour chaque passage, les kilomètres d'entrée et de sortie. Elle se déclenche
**seule** — à l'import d'une trace déjà propre, à la validation d'un audit — ou à
la demande, depuis la carte du circuit.

### Découpage front / backend

Le **moteur nominal est le serveur hermes** : le backend envoie les **points** de
la trace à `POST /communes/detect` et ne transmet que les deux réglages qui
gardent un sens côté client (`adminLevel`, `minSegmentKm`). Le réseau vit en Rust
(`hermes/client`), comme pour le reste du client ; le frontend ne fait aucun
`fetch`. La trace n'est jamais mise en ligne : la commande relit `trace.geojson`
(régénéré depuis le GPX au besoin).

Le module `src-tauri/src/gpx_communes/` garde trois responsabilités :

| Module | Rôle |
|---|---|
| `hermes` | conversion de la réponse `camelCase` au format du fichier (arrondi au mètre, invariant `longueur = sortie − entrée`), **lissage** des passages courts (`minKeepKm`), **contrôle de couverture** (anneaux des secteurs ou contours de régions, test point-dans-polygone) |
| `file` | chemin et écriture atomique de `communes.json` |
| `commands` | `communes_detect_hermes` (nominal), `communes_load`, `communes_reset`, et le moteur Overpass historique `communes_detect` |

Le moteur **Overpass** historique reste enregistré mais n'est plus appelé par
l'interface ; son portage du prototype validé (`osm`, `geometry`, `pipeline`) est
dormant jusqu'au nettoyage prévu. `geometry` sert encore au calcul de surface des
secteurs hermes.

### Lissage des passages courts

hermes rend la segmentation **brute** : chaque oscillation de la trace sur une
frontière produit un passage de quelques dizaines de mètres (quatre passages
Nice ↔ Villefranche en 285 m sur une trace réelle). `smooth_short_passages`
applique la règle du moteur historique — un passage plus court que
`Communes.Detection.minKeepKm` (0,5 km) est absorbé par son **voisin le plus
long**, jusqu'à stabilité, puis les passages adjacents de même commune sont
recollés et renumérotés. Les mètres absorbés sont réattribués au voisin : la
couverture et la longueur totale sont conservées. Deux garde-fous : jamais
d'absorption par-dessus un trou de couverture (voisin non accolé), et jamais sur
un passage `ambiguous`. `minKeepKm = 0` conserve la sortie brute du serveur.

### Orchestration : file d'attente et tâche de fond

Le store `src/stores/communes.ts` porte la **file d'attente** (une analyse à la
fois, une écriture de registre à la fois) et vérifie la préparation du serveur
**une fois par lot** (`hermesStore.ensureReady('communes')` : ping, dataset
servi, artefacts). Deux points d'entrée :

- `request(traceId, { force? })` — un circuit précis (import d'une trace propre,
  validation d'un audit, clic sur la carte du circuit) : la trace passe **en tête**
  de file. `force` sert au **recalcul** demandé depuis la fenêtre de consultation
  et court-circuite `communes_completed` sans supprimer le fichier avant le
  succès ;
- `startCatchUp()` — au lancement (fenêtre principale **uniquement** : la fenêtre
  secondaire monte aussi l'accueil le temps d'une frame) **et au retour du service
  hermes** (`watch` sur `apiOnline` dans `App.vue`, le serveur dormant au
  démarrage) : toutes les traces déjà nettoyées dont la détection n'a pas abouti ;
  rien à faire → aucune tâche ne démarre.

Si le service n'est pas prêt, la file est vidée — les icônes repassent au rouge —
et les traces restent éligibles (aucun drapeau posé). Un clic parle (notification) ;
le rattrapage se tait, sauf cause durable (dataset absent, artefacts non préparés).
L'éligibilité — trace nettoyée sans détection aboutie — est revérifiée avant
chaque trace, registre relu à la source. Un échec laisse la détection à faire :
elle est retentée au lancement suivant ou au clic, jamais en boucle dans la même
session.

### Couverture et résultat vide

`POST /communes/detect` renvoie `passages: []` sans erreur quand la trace sort du
dataset. La commande compare alors les points de la trace aux **polygones** du
dataset (secteurs assemblés, ou contours GeoJSON des régions, repli bbox) : si
aucun point n'est couvert, `outsideCoverage` remonte au front, qui affiche une
alerte dédiée. Le fichier reste un tableau vide. Un recalcul hors couverture sur
une trace déjà décrite est **refusé** : la description existante est conservée
plutôt qu'écrasée par un faux négatif.

Le **garde-fou partiel** est calculé par le backend à chaque détection
(`coverage_is_partial`, tolérance **5 %**) : une part significative de la trace
hors de toute commune pose `communes_status = "partial"`, l'icône passe au jaune
et la fenêtre affiche l'alerte — trace partiellement hors couverture, ou artefact
`communes.geojson` incomplet (des communes absentes de l'artefact produisent
exactement ce symptôme : des trous silencieux sur la carte, sans aucune erreur).
Le résumé de la fenêtre montre aussi le ratio `km couverts / longueur de trace`.

### État et restitution

- `communes_status` (registre `traces.json`) porte l'état, en **tri-état** :
  `"none"` (aucune description), `"partial"` (description écrite, mais plus de
  5 % de la trace hors de toute commune) et `"complete"`. Le booléen hérité
  `communes_completed` n'est `true` que pour `"complete"` ; un registre
  antérieur au tri-état est migré **en mémoire** au chargement
  (`normalize_communes_status`). `audit_validate` repose l'état à `"none"` et
  supprime la description : le GPX réécrit a changé la géométrie de la trace.
- Le statut est calculé par le backend à chaque détection :
  `coverage_is_partial(trace_length_km, passages)` — tolérance de **5 %**,
  partagée par les deux moteurs. Une trace partielle n'est pas reprise
  automatiquement : elle reste à l'opérateur de relancer.
- L'icône `mdi-city` de la carte du circuit matérialise cet état par sa couleur :
  **grise** (trace non nettoyée), **bleue** (**ce circuit** est en cours
  d'analyse, quelle que soit l'origine de la demande), **orange** (en attente —
  circuit dans la file, ou tâche de fond occupée ailleurs), **jaune** (détection
  **partielle**), **verte** (détection complète) et **rouge** (aucune détection).
  Jaune et rouge sont **forcés visibles** hors survol : une action reste à mener.
  L'ordre d'évaluation fait qu'un circuit déjà détecté garde son statut pendant
  qu'une tâche de fond traite d'autres circuits.
- **Trois** états sont actionnables : le **rouge**, où le clic lance la détection
  pour ce seul circuit ; le **vert** et le **jaune**, où il ouvre la **fenêtre de
  consultation** (`src/components/Communes/CommunesDialog.vue`, montée une fois
  sur l'accueil et pilotée par `appStore.communesTraceId`) — la jaune pour y
  relancer le calcul (`request(traceId, { force: true })`). La fenêtre restitue
  `communes.json` : résumé (passages, communes distinctes, kilomètres couverts
  **sur la longueur de la trace**), tableau chronologique
  `km entrée / commune / km sortie / longueur`, badges de passage multiple et de
  frontière incertaine, alerte de couverture partielle. L'icône n'est **jamais
  `disabled`** — un bouton désactivé masque son infobulle et éteint la couleur
  de l'état — c'est le garde du clic qui rend gris, bleu et orange inertes.
- En **mode debug** (`appStore.isDebug`), la fenêtre expose la **suppression de la
  détection** (`communes_reset` : fichier supprimé, statut reposé) après
  confirmation : l'outil de rejeu d'une détection.

### Paramètres (`Communes.*`)

Le namespace expose deux catégories dans le drawer de la vue **Accueil** — la
détection se déclenche depuis la carte d'un circuit, elle n'a pas de vue dédiée :

| Catégorie | Paramètres |
|---|---|
| `Communes.Detection` | `adminLevel` (8), `bboxBufferDeg` (0.01°), `simplifyTolerance` (0.00005°), `targetSamples` (2000), `minSampleStepKm` (0.1 km), `maxAreaRatio` (10×), `minSegmentKm` (0.015 km), `minKeepKm` (0.5 km). |
| `Communes.Overpass` | `delaiSec` (60 s, bornes 30 à 300). |

Les huit seuils de détection reprennent ceux du prototype validé : la
`documentation` de chaque paramètre décrit son effet et les faux positifs qu'il
expose. `delaiSec` règle le **délai d'attente par miroir** — le client patiente
5 s de plus, pour que ce soit l'erreur du serveur qui clôt la tentative — une
détection pouvant donc coûter jusqu'à quatre fois ce délai.

## Altimétrie (`/altimetrie`)

L'analyse altimétrique est une **vue de consultation et d'édition** d'une trace
**propre** (`audit_status = "clean"`). Elle est **indépendante de Multiride** :
l'icône `mdi-terrain` de la carte d'un circuit propre ouvre
`/altimetrie?traceId=…`. La vue est chargée en lazy loading (Mapbox GL).

L'analyse est produite par le module Rust `gpx_altimetrie` et stockée dans
**un seul fichier** `traces/{trace_id}/altimetrie.json`, qui porte à la fois
l'état éditable et le résultat :

- `params` : les **14 réglages de traitement** `Altimetrie.*` ayant produit le fichier ;
- `profile` : le profil affiché — altitude lissée dont seules les extrémités
  de la trace sont ancrées — échantillonné au pas
  `pasEchantillonnage`, avec `d` (mètres) et `lat`/`lon` interpolés ;
- `segments` : la segmentation par catégorie de pente (8 catégories `dh3`…`up4`),
  couvrant la trace sans trou ;
- `climbs` : les montées triées avec leurs métriques ; un groupe **séparé** est
  stocké **membre par membre** avec un `groupId` commun, une montée fusionnée
  non séparée porte `mergedParts` — c'est ce qui rend le fichier restaurable.
  Chaque montée porte aussi `valide`, son **marqueur d'examen** (indépendant de
  la validation globale du registre) ;
- `legend` : la note et les bornes des catégories.

Les **2 réglages de visualisation** (`Altimetrie.Visualisation`) sont des
paramètres applicatifs : ils ne sont pas enregistrés dans ce fichier et
s'appliquent en direct à la carte. Le quatrième — le pas de déplacement des
bornes, en pixels — a disparu avec le glissement en pixels : la carte projette
désormais le curseur sur la trace.

### Génération automatique

Le fichier est généré **après un import de trace déjà propre** (`import_gpx_file`
si `audit_status == "clean"`) et **après une validation d'audit** (`audit_validate`
sur le GPX réécrit), par `generate_status(...)`. La chaîne est **best-effort** :
un échec (analyse ou écriture) est journalisé et ne bloque ni l'import ni l'audit.
Le fichier périmé est supprimé avant la tentative ; un échec laisse le fichier
absent, jamais périmé. La vue relance la détection à l'ouverture si le fichier
manque (`loadOrDetect`).

### Pipeline Rust

`src-tauri/src/gpx_altimetrie/pipeline.rs` porte le pipeline du prototype :

- distances **2D** Haversine (R = 6 371 000 m), indépendantes de la distance 3D
  de `TraceStats` ;
- correction des plateaux, rééchantillonnage uniforme par moyenne, anti-pic de
  Hampel ;
- lissage Savitzky-Golay (ordre 2), gaussien, médian optionnel et ancrage des
  extrémités de la trace (avec lissage renforcé optionnel) ; les bornes des
  montées ne sont pas ancrées sur l'altitude brute, pour éviter les pics ou
  creux d'un point ;
- calcul de pente sur fenêtre, écrêtage ±25 %, 8 catégories et fusion des
  micro-segments ;
- détection des montées par hystérésis, meilleur sous-segment valide,
  raffinement des extrema, fusion des montées proches, validation avec repli ;
- `rebuild` : tri, contraintes (bornes dans la trace, 1 m entre montées, 100 m
  minimum après résolution), profil lissé (extrémités ancrées), segments,
  métriques, normalisation des groupes. Les **bornes demandées** sont
  conservées telles quelles — elles peuvent tomber entre deux échantillons,
  puisque le front les accroche aux points de la trace ; seules les métriques
  se lisent sur les échantillons encadrants. La moyenne de pente utilise la
  longueur demandée. Pour une **montée fusionnée**, `rebuild` rogne les
  sous-montées sur l'enveloppe : celles qui en sortent sont écartées, les deux
  parties extrêmes reprennent les bornes de l'enveloppe — l'union des parties
  vaut donc exactement `startKm..endKm` —, et une fusion qui n'en garde qu'une
  cesse d'être fusionnée (`isMerged = false`). C'est ce qui rend la séparation
  puis la refusion idempotentes (mêmes bornes au retour).

Les arrondis sont fixés (km 4 décimales, progression 5, D+ entier, pente 2,
altitude 1, lat/lon 6). Les tests couvrent le profil plat, une montée unique,
les fusions, les groupes séparés, le repli, le fichier et les commandes.

### Architecture

1. **Commandes** (`commands.rs`) :

   | Commande | Rôle |
   |---|---|
   | `altimetrie_load` | Relit le fichier ; `null` si absent, illisible, version inconnue ou autre trace. |
   | `altimetrie_detect` | Relit le GPX, exécute le pipeline avec les paramètres courants et réécrit le fichier. |
   | `altimetrie_preview` | Reconstruit avec les montées éditées, en reprenant les paramètres et l'horodatage **du fichier**, sans écrire. |
   | `altimetrie_save` | Même reconstruction, puis écriture atomique et nouvel `updatedAt`. |

   `detect` est utilisé à l'ouverture quand le fichier manque et par
   « Recalculer » ; `preview`/`save` ne prennent jamais les paramètres courants,
   pour éviter une dérive silencieuse.

2. **Store** (`src/stores/altimetrie.ts`) : `file`, `loading`, `saving`, `dirty`,
   `selectedClimbId`, **`traceDistances`** (grille d'accrochage : distances
   cumulées des points de la trace, fournies par la vue) ; `displayFile`
   projetant le brouillon de borne en cours de glissement ; `climbs`,
   `selectedClimb`, **`validatedClimbCount`** ; actions de chargement/détection,
   aperçu, édition de borne (qui **accroche la borne aux points de la trace** et
   **refuse une montée validée**), sauvegarde, création, suppression, séparation,
   fusion, sélection, **`toggleClimbValidated`** et réinitialisation. `preview`
   remplace le fichier affiché et marque `dirty` ; en cas d'échec, l'état
   précédent est restauré.

3. **Vue** (`src/views/Altimetrie.vue`) : squelette commun aux vues de travail
   (toolbar, panneau latéral, carte, `SettingsDrawer` limité à la vue, garde de
   sortie). Elle charge les réglages, la trace et `trace.geojson`, puis
   `loadOrDetect`. La sortie est bloquée si `dirty` ou si une création est en
   cours ; « Recalculer » demande confirmation si des éditions sont en cours.

4. **Panneau** (`AltimetrieClimbsPanel.vue`, `AltimetrieClimbCard.vue`) : liste
   défilante des montées, mini-profil de la trace avec la montée surlignée,
   vallée, longueur, D+, pente moyenne et **pente maximale** (maximum des pentes
   des segments minimaux entre points consécutifs du profil), actions
   supprimer/séparer/fusionner, **bascule de validation** (`mdi-check-circle`,
   verte une fois validée, qui fige les bornes) et bouton « Créer une montée ».
   La sélection provenant du graphe, de la carte ou de la liste révèle
   automatiquement la carte concernée. Les cartes de tunnel portent la même
   bascule, au niveau du groupe.

5. **Carte** (`AltimetrieMap.vue`, `altimetrieMapLayers.ts`) : 5ᵉ instance
   Mapbox GL, style `standard-satellite`, relief `terrain-rgb` et pitch 60. Les
   segments de pente sont découpés sur la **géométrie d'origine** de
   `trace.geojson` (distances 2D recalculées côté front, repli sur le profil) ;
   les **montées non sélectionnées** sont en teal sans liseré, la montée
   sélectionnée est redessinée **au-dessus à la largeur de la trace**, sur un
   liseré blanc, et ses bornes
   vallée/sommet sont des **pins** Material vert/rouge (`utils/mapPins`, les
   mêmes qu'en Multiride et Audit ; simples cercles de 4 px hors sélection). Le
   **glissement** n'est plus un pas
   horizontal en pixels : les points de la trace sont projetés une fois au début
   du geste, puis le curseur est projeté sur le tracé — une montée s'accroche au
   point le plus proche, un tunnel se place entre deux points. Le panoramique
   est coupé pendant le geste, et les bornes d'un élément **validé** ne sont pas
   saisissables (`draggable` porte sélection et gel). La largeur de la trace et
   la coloration par les pentes viennent d'`Altimetrie.Visualisation` ; elles
   s'appliquent en direct, sans recalcul. Les tunnels non sélectionnés sont en
   teal, le groupe sélectionné en violet sur liseré blanc.

6. **Widget de profil** (`AltimetrieProfileWidget.vue`) : canvas 2D flottant.
   Colonne des altitudes et bande des distances **fixes**, profil défilant
   horizontalement (et verticalement à 2,5 m/px) ; clic sur la colonne = échelle
   Y (10/5/2,5 m/px), clic sur la bande = échelle X (50/12,5 m/px), touches X/Y.
   L'échelle Y peut aussi être forcée entre 0 et 3000 m par
   `Altimetrie.Visualisation.{echelleY,altitudeMin,altitudeMax}`.
   Le profil est coloré par segment, les triangles vallée/sommet sont
   déplaçables, les barres de montée sélectionnent la montée, un clic sur le
   profil recentre la carte et affiche pendant 5 s un tooltip (distance, pente
   et altitude du segment minimal). Le widget transmet une distance **continue**
   — l'accrochage appartient au store — et les **portails d'un tunnel** sont
   ceux de son **enveloppe** : pour un groupe fusionné, l'entrée est le début du
   premier tronçon, la sortie la fin du dernier. Les poignées d'un élément validé
   ne sont ni dessinées ni saisissables. La création manuelle se fait en deux
   clics (vallée puis sommet), avec Échap pour annuler.

### Paramètres (`Altimetrie.*`)

5 groupes, 16 paramètres :

- `Altimetrie.Preparation` : `pasEchantillonnage`, `correctionPlateaux`,
  `fenetreAntiPic`, `seuilAntiPic` ;
- `Altimetrie.Lissage` : `fenetreAltitude`, `fenetrePente`, `sigmaGaussien`,
  `fenetreMediane`, `lissageRenforce` ;
- `Altimetrie.Detection` : `seuilMontee`, `ecartFusion`, `rechercheExtrema` ;
- `Altimetrie.Segments` : `fenetreCalcul`, `longueurMin` ;
- `Altimetrie.Visualisation` : `largeurTrace` (5 px), `colorerPentes` (vrai).

Les 14 premiers sont les **paramètres de traitement** enregistrés dans
`altimetrie.json` ; ils exigent un recalcul explicite. Les 2 derniers sont des
réglages d'affichage appliqués en direct : `colorerPentes` bascule la trace
entre les catégories de pente et l'aplat indigo, la montée sélectionnée gardant
ses pentes (ou prenant le violet d'édition en mode uni) sur son liseré blanc. Le
diagnostic de cohérence (`altimetrieDiagnostics.ts`) colore l'icône de paramètres
(vert/orange/rouge) et liste les causes dans la toolbar.

### Flux de données

```text
Import propre / validation d'audit
  → generate_status (best-effort)
  → traces/{trace_id}/altimetrie.json
  → ouverture /altimetrie : loadOrDetect (load, sinon detect)
  → édition : preview (sans écriture) → dirty
  → Sauvegarder : altimetrie_save (écriture atomique)
```

Les paramètres `preview`/`save` sont ceux du fichier, jamais ceux du drawer :
un changement de réglage ne s'applique qu'après « Recalculer ».

## Trace alternative (`gpx_alternative/`)

Une **trace alternative** est une variante d'une trace principale `clean`,
construite depuis la vue Audit par des **déports de départ/arrivée** et des
**portions remplacées** (même machinerie d'édition que l'audit, mêmes types
`AuditPoint` et `TraceEdit`). Elle ne possède **pas d'entrée de registre
propre** : elle est un artefact de la trace principale, rattachée par la méta
`alternative` du registre (`AlternativeMeta`).

### Stockage

```text
traces/{trace_id}/
└── alternative/
    ├── alternative.json   # état éditable : points, éditions, baseHash,
    │                      # publishedAt, publishedStateHash (empreinte
    │                      # points+éditions au moment de publier)
    ├── alternative.gpx    # GPX publié (entête du GPX principal, marqueur
    │                      # <alternative>, pas de .orig)
    ├── trace.geojson
    ├── altimetrie.json | tunnels.json | communes.json | multiride.json
    ├── keyframes_169.json
    └── keyframes_43.json
```

La suppression de la trace principale supprime le dossier, donc l'alternative.
`gpx_alternative::state::reconcile`, appelé par `get_traces`, répare une méta
absente alors que le dossier existe (ou l'inverse) et réaligne `publishedAt`,
`gpxHash` et la distance.

### Module Rust

- `types.rs` : `AlternativeState`, `AlternativeStateView`, `AlternativeWriteResult`,
  `SharedElements`.
- `state.rs` : `open` (état existant, sinon base construite depuis le GPX
  principal sur disque), `save` atomique, `measure` (distance 3D, D+ brut),
  `state_hash` (empreinte points+éditions → `needsPublish`), `mark_published`,
  `remove_all`, `reconcile`.
- `export.rs` : sérialisation du GPX alternatif, GeoJSON, stats, hash, méta du
  registre ; suppression des **analyses et keyframes alternatifs** à chaque
  publication, puis régénération best-effort de l'altimétrie et du multiride
  depuis le GPX alternatif.
- `shared.rs` : montées et groupes de tunnels de l'alternative dont les **deux
  extrémités coïncident à 1 m près** avec ceux de la principale, en coordonnées
  résolues sur les traces (jamais en kilomètres). Ces éléments sont verrouillés
  dans la vue Altimétrie de l'alternative : validation héritée de la principale.
- `commands.rs` : `alternative_open`, `alternative_save_state`,
  `alternative_write_gpx`, `alternative_delete`, `alternative_shared_elements`.

### Paramètre `variant`

Toutes les commandes qui lisent ou écrivent un artefact de trace acceptent un
dernier argument `variant: Option<String>` : absent = trace principale,
`Some("alternative")` = sous-dossier alternatif, toute autre valeur = erreur
(`import_gpx::validate_variant`). Les helpers `alternative_dir`, `variant_dir`,
`variant_gpx_path`, `variant_gpx_hash` centralisent les chemins ; chaque module
expose son `file_path_variant`. Commandes concernées : points et géométrie,
keyframes, altimétrie, tunnels (y compris le lissage d'altitude sur le GPX
alternatif), communes, multiride. Les statuts de validation et les compteurs de
l'alternative sont écrits dans `AlternativeMeta`, jamais dans les champs de la
trace principale.

### Cycle de vie

- **Publication** : le front persiste l'état (`alternative_save_state`) puis
  publie (`alternative_write_gpx`). La commande refuse une alternative sans
  modification, écrit GPX/GeoJSON/stats/hash, **efface analyses et keyframes
  alternatifs**, pose `publishedAt`/`publishedStateHash` et la méta, puis
  régénère altimétrie et multiride. Le front demande ensuite les communes et
  tunnels par les files existantes (clé de tâche `traceId:alternative`).
- **Zéro modification** : supprimer la dernière modification d'une alternative
  publiée exige la suppression du GPX et de ses analyses (dialogue dédié) ;
  sans GPX publié, l'état est effacé et le mode quitté.
- **Réécriture principale** : `audit_validate` et `audit_revert` suppriment le
  dossier alternatif et la méta. Le lissage des tunnels principaux, qui ne
  change pas les coordonnées, ne supprime pas l'alternative.
- Les keyframes alternatifs sont invalidés à chaque publication (géométrie
  potentiellement changée) ; le lissage des tunnels alternatifs les conserve.

### Synchronisation principale → alternative

La principale est la référence : `gpx_alternative/sync.rs` recopie ses
validations, bornes, suppressions et structures sur les éléments équivalents de
l'alternative.

- **Identité** : clés d'origine `cl:`/`clm:[…]` (montées), `tn:` (tunnels),
  `mp:` (emprunts) et `mr:`/`mrm:` (segments Multiride), calculées à la
  détection et conservées par les éditions. Les fichiers antérieurs retombent
  sur l'appariement des extrémités à 1 m.
- **Tombstones** : `deletedOriginKeys` (altimétrie, tunnels) mémorise les clés
  supprimées dans la principale ; la génération de l'alternative les retire.
- **Bornes** : projetées par coordonnées sur le GPX cible (segment le plus
  proche, tolérance 5 m), jamais recopiées en kilomètres.
- **Structures** : fusions et séparations propagées quand les composants
  existent ; un élément dont la clé a disparu sans suppression est détaché
  (clé vide) et redevient éditable.
- **Tunnels** : la synchronisation rejoue le lissage d'altitude sur le GPX
  alternatif, régénère l'altimétrie alternative et réapplique ensuite les
  montées héritées.
- **Multiride** : verdicts de segment, bornes, fusions et annulations ; la
  validation globale reste propre à chaque source.
- **Déclencheurs** : après chaque écriture de la principale, après la
  publication (pull initial), après la détection des tunnels alternatifs, et
  via `alternative_sync` à l'ouverture des vues de l'alternative.

### Héritage des keyframes (alignement)

Les keyframes de l'alternative sont une génération **indépendante** : même sur
une portion de géométrie strictement identique, l'algorithme frustum (global)
peut placer ses points ailleurs. `gpx_alternative/keyframes.rs` aligne donc
les keyframes de l'alternative sur ceux de la principale sur les **parties
communes**, et hérite de leurs verrous de validation.

- **Appariement** : chaque segment entre deux keyframes principales est
  échantillonné (25 m) et projeté en **coordonnées** sur le GPX alternatif
  (`nearest_km`, tolérance 1 m). La projection suit la **progression locale**
  attendue, pour ne pas choisir une occurrence antérieure dans un amas de points
  quasi dupliqués (arrêt, gigue GPS). Un segment commun **en partie** conserve
  son préfixe commun : les keyframes avant la divergence restent héritables.
  Les segments communs contigus forment des plages.
- **Zone de raccord** (`Edition.Alternative.raccordM`, défaut 1000 m) : rognée
  à chaque extrémité **intérieure** d'une plage. Dans cette zone, les keyframes
  propres à l'alternative sont conservés et restent à valider : la caméra de la
  principale y a été pensée pour une autre suite (cap, espacement).
- **Copie** : hors zone, les keyframes principaux sont recopiés aux distances
  cumulées de l'alternative (le suffixe est décalé par le bloc édité), caméra
  comprise — le point projeté est celui de l'axe principal **à la distance du
  keyframe**, même si son `traceur` stocké est hors trace ; le verrou n'est
  recopié que si le segment sortant est entièrement retenu.
  `inherited`/`inheritedFromDistance` portent la provenance ; les `marks`
  restent locales.
- **Autorité de la principale** : sur une partie commune, un verrou local posé
  sur un keyframe propre de l'alternative est remplacé par le keyframe et le
  verrou de la principale. Seul `localOverride` survit.
- **Réversibilité** : les keyframes propres remplacés sont conservés dans
  `displacedKeyframes` ; changer `raccordM` les restaure hors des plages.
- **Détachement** : `localOverride` sur un keyframe détaché par confirmation ;
  il n'est plus réécrit et crée un trou d'héritage sur son segment.
- **Déclenchement** : à l'ouverture de l'édition caméra de l'alternative, au
  changement de ratio ViewPort et après une régénération (terrain, algorithme,
  gap). Les deux ratios sont indépendants. Les verrous hérités comptent dans
  l'avancement.
- **Ajout d'un keyframe** : l'insertion prélève la **position sur la trace
  réelle** (caméra et traceur) à la distance du curseur, et n'interpole que
  l'orientation/zoom/pitch — un keyframe ajouté au milieu d'un long segment ne
  part plus sur la corde entre ses voisins.


### Flux frontend

- **Audit** : onglets **Principale / Alternative** en tête de colonne sur une
  trace propre. Le mode alternative met la session principale de côté
  (`mainSnapshot`) et bascule `working`/`edits` sur l'état alternatif. La carte
  superpose la trace principale en bleu et les modifications de l'alternative
  (portions en bleu ciel, déports du départ en vert clair et de l'arrivée en
  rouge clair) ; les pins des extrémités alternatives prennent ces teintes
  claires. La carte de tête résume distance et D+ estimé ; « Créer / Recréer le
  GPX » (vert dès qu'une publication est nécessaire) est son seul bouton, la
  sortie passant par l'onglet Principale. À sa gauche : « Modifications non
  publiées » en rouge, ou la date de publication en vert sur deux lignes.
  Quitter la vue avec des modifications non publiées ouvre une modale
  (Rester / Quitter sans publier).
- **Altimétrie / Multiride** : onglets de source dans le panneau gauche ; la
  query `?variant=alternative` pilote le chargement de la variante.
  `alternative_shared_elements` fournit les éléments hérités : cartes verrouillées
  avec validation en lecture seule côté Altimétrie ; segments Multiride
  verrouillés (verdicts, bornes, fusion), comptés comme traités dans la
  proposition. La commande `alternative_sync` est appelée à l'ouverture des vues
  en mode alternative.
- **Communes** : sélecteur de source dans la fenêtre de consultation ; résumé et
  ratio calculés sur `AlternativeMeta.distance_m`.
- **Circuit** : icône d'accès Audit `mdi-source-branch` quand l'alternative est
  publiée ; le bouton Éditer ouvre la source dont l'édition caméra reste à faire
  (principale d'abord, puis alternative publiée incomplète), sans menu de choix ;
  volet Info avec la ligne « Trace alternative » (distance, D+ lissé).
- **Édition caméra** : `editionStore.selectedVariant` sélectionne la géométrie,
  les points et les fichiers `alternative/keyframes_{ratio}.json`. La toolbar
  rappelle la source (Trace principale / Trace alternative) et porte un switch
  Alternative qui recharge la vue sur l'autre source. La vue vérifie la
  publication et la propreté de la principale, applique la barrière Multiride
  de l'alternative (`/multiride?…&variant=alternative`), sans barrière d'audit
  ni d'altimétrie.

## Harmonisation des cartes (Audit, Multiride, Altimétrie)

Les trois cartes d'analyse partagent une **charte de rendu**, un **style** et un
**cadrage** communs. L'Accueil et l'édition caméra gardent leurs cartes propres.

### Charte de rendu

| Élément | Couleur | Épaisseur | Liseré |
|---|---|---|---|
| Trace GPX de fond | indigo `#3F51B5` | 5 px | aucun |
| Portion en examen non sélectionnée | teal `#009688` | selon l'objet, jamais au-delà de la trace en Multiride | aucun |
| Portion en édition | couleur d'édition (vert/jaune/rouge Multiride, pente ou violet Altimétrie, état Audit) | + 4 px | blanc, + 4 px |

Couleurs d'édition : Multiride référence `#4CAF50`, aller `#F9A825`, retour
`#F44336` ; Altimétrie tunnel `#9C27B0` (en mode « trace unie », la montée
sélectionnée prend aussi ce violet) ; Audit, la couleur d'état de l'anomalie
(rouge `#DD3327`, faux positif `#6EA8FF`, corrigée grise `#8A919C`) et les
violets de routage (`#9C27B0` commun, `#BA68C8` voiture, `#7B1FA2` vélo).

`src/utils/mapTheme.ts` porte la palette, les épaisseurs, `selectionWidth` /
`casingWidth`, `framePadding` et `applyMapRelief`. Les cartes Audit, Multiride et
Altimétrie y puisent toutes leurs constantes.

### Ordre d'empilement et visibilité

Chaque module déclare ses couches dans l'ordre d'ajout Mapbox (bas → haut) et le
documente en tête de fichier. Règles transverses : la trace de fond est toujours
en bas ; les portions d'examen passent au-dessus ; la **sélection** (aperçu de
routage, segment en édition) est la plus haute, avec son liseré ; les points,
pins et étiquettes restent au-dessus des traits. En Multiride, aucune portion
non sélectionnée ne dépasse la largeur de la trace ; le liseré blanc n'apparaît
que pendant l'édition des bornes d'un emprunt. L'aperçu de routage est empilé
au-dessus des traits d'anomalie, sinon le tracé commun (largeur de la trace)
serait masqué.

### Style de carte, relief et boussole

- `src/utils/mapStyles.ts` : six fonds (`outdoors`, `streets`, `satellite`,
  `standard`, `light`, `dark`) ; la valeur persistée est l'identifiant court.
- Trois jeux de réglages, **un par vue** : `Carte.Style.<vue>.style` et
  `.mode3D` (Audit/Multiride en extérieur 2D, Altimétrie en satellite 3D).
- Le widget `components/map/MapStyleWidget.vue` est posé à **gauche de la
  boussole** ; il lit et écrit lui-même les réglages de la vue (aucun emit) et
  porte la bascule « Colorer les pentes » en Altimétrie.
- `NavigationControl({ showCompass: true, visualizePitch: true })` en haut à
  droite sur les trois cartes.
- Changement de style : `setStyle(url, { diff: false })` puis reconstruction sur
  `style.load` (le premier précède `load`) — sources et couches recréées, relief
  réappliqué, données rejouées sans recadrer. Les écouteurs Mapbox indexés par
  couche survivent au changement : ils ne sont pas réattachés. Le relief vient
  d'`applyMapRelief` (source raster-dem `map-terrain`, pitch 60).

### Cadrage 80 %

`framePadding(conteneur, réserves)` calcule `réserve + 10 % de l'espace utile`
par côté : une sélection occupe 80 % de la zone visible, sans plafond de zoom.
Réserves : panneau d'action 336 px à gauche (Audit, Multiride), widget de profil
320 px en bas (Altimétrie). Le cadrage initial sur la trace entière passe par la
même aide, sans réserve.

### Profils altimétriques des cartes

`src/utils/altitudeProfile.ts` et `components/ProfileSparkline.vue` produisent la
même sparkline que les cartes Montée/Tunnel : trace sous-échantillonnée, plages
colorées, plage courte en trait pointillé. Multiride utilise le profil **lissé**
d'`altimetrie.json` (repli sur les altitudes brutes), avec une bande par emprunt
dans sa couleur de sens ; Audit utilise le profil **brut** de la trace de
travail, la plage de l'anomalie prenant sa couleur d'état (ou celle de l'aperçu
de routage en cours).

### Cartes de liste

Les cartes de montée, de tunnel, de segment Multiride et d'anomalie Audit
partagent le même cadre : liseré clair par défaut, **violet `#9C27B0`** et fond
teinté à la sélection.

## Tunnels et gestion des données OSM

### Module Tunnels (`gpx_tunnels/`)

Depuis l'intégration de hermes, la détection **nominale** ne lit plus les PBF :
la commande `tunnels_detect_hermes` relit `trace.geojson`, résout le dataset
servi (`GET /serving`), puis appelle `POST /tunnels/detect` avec les points de
la trace et `minLengthM` (timeout de 150 s, indépendant de
`Hermes.Connexion.delaiSec`). Le serveur apparie les points au réseau
(`map_matching_2`) et renvoie des tunnels logiques (`id`, `groupId`, `name`,
`startKm`, `endKm`, `lengthM`, `wayIds`) :

1. `hermes::build_detection_request` compose la requête (points 2D, contrôle
   altimétrique désactivé) ;
2. `hermes::tunnels_from_hermes` convertit la réponse : bornes arrondies au
   mètre, longueur recalculée, identifiants uniques, `groupId` serveur **ignoré**
   (il identifie le tunnel physique et se répète à chaque passage), `wayId` =
   première way, `wayIds` complet ;
3. `hermes::commit_hermes_detection` applique la garde d'empreinte, écrit
   `traces/{trace_id}/tunnels.json` et pose le statut du registre.

- **Statuts** : `waiting_validate` (tunnels détectés), `success` (validation
  opérateur ou résultat vide **dans** la couverture), `outside_coverage`
  (résultat vide hors du dataset servi), `error`, `not_configured`,
  `missing_pbf` (les deux derniers sont hérités du moteur local).
- **Couverture** : contrôlée uniquement si la réponse est vide (un résultat non
  vide prouve la présence dans le dataset). Un vide hors couverture n'écrase
  jamais un fichier existant ; sur une première détection, il écrit un fichier
  vide et pose `outside_coverage`. Ce statut n'est pas repris automatiquement,
  la relance reste manuelle depuis l'onglet Tunnels.
- **Édition** : `tunnels_save` valide les bornes, la longueur minimale
  structurelle (10 m), les chevauchements, les groupes (≥ 2) et les identifiants ;
  il recalcule les longueurs. La sauvegarde vaut validation.
- **Bornes et groupes fusionnés** : un tunnel s'édite aux extrémités, et la
  contrainte (1 m entre voisins, 10 m de longueur) protège les tronçons. Un
  **groupe fusionné** s'édite par son **enveloppe** — l'entrée déplace le début
  du premier tronçon, la sortie la fin du dernier ; les tronçons internes et
  l'écart restent en place, séparer n'est plus un prérequis. Les verrous
  historiques (`groupId` dans le store, `draggable: !merged`, poignées réservées
  à un tunnel isolé) ont été levés.
- **Validation par élément** : `valide`, porté par tous les tronçons d'un groupe,
  est un marqueur d'examen indépendant de `tunnels_status`. Il alimente le
  compteur d'avancement et fige les bornes ; une fusion ou une séparation le
  remet à `false`.
- **Lissage de l'altitude** (`elevation.rs`) : valider un groupe réécrit les
  `<ele>` du GPX sous son **enveloppe** par une rampe linéaire entre l'altitude
  du point d'entrée et celle du point de sortie. Les ancres (dernier point avant
  l'entrée, premier après la sortie) sont hors de l'ouvrage et restent intactes.
  Le module suit trois règles :
  1. **Axe unique** — les bornes kilométriques et les distances cumulées
     partagent la Haversine 2D de `geometry::cumulative_distances`, calculée sur
     les mêmes points du GPX (`gpx_audit::pipeline::load_gpx_points`, qui
     préserve l'ordre et les points sans `<ele>`) ;
  2. **Réversibilité** — les altitudes d'origine sont relevées à la racine de
     `tunnels.json` (`elevation_backups`), avec une empreinte d'indice (nombre de
     points, coordonnées des bornes de plage). Décocher, supprimer, fusionner ou
     séparer rétablit les valeurs ; une empreinte qui ne correspond plus fait
     échouer la sauvegarde plutôt que de corrompre une autre trace ;
  3. **Réécriture ciblée** — seul le contenu des `<ele>` visés change :
     l'entête, `<metadata>`, le bloc d'audit et les extensions sont copiés octet
     pour octet (le `.gpx.orig` n'est jamais touché). Écriture atomique `.tmp`
     puis `rename`.
  Un commit est idempotent : il rétablit tous les relevés puis re-lisse les
  groupes validés. Quand le GPX change, `compute_stats` et `compute_file_hash`
  sont rejoués (D+, D−, min/max et empreinte en dérivent) et
  `gpx_altimetrie::commands::generate_status` régénère l'analyse altimétrique
  (`altimetrie_validated` reposé). `trace.geojson` est inchangé (coordonnées
  identiques) ; les keyframes sont conservés.
  `tunnels_detect_hermes`, `tunnels_prepare` et `tunnels_detect` commencent par
  rétablir un lissage appliqué (`discard_elevation_smoothing`) : une nouvelle
  détection défait la correction, comme les fusions et les tunnels manuels.
- **Frontend** : `src/stores/tunnels.ts` porte le fichier, l'édition, la file
  d'attente hermes et le contrôle de disponibilité (`ensureReady('tunnels')` :
  artefacts `tunnels-logiques.json` et `mm/` à l'état `ready`). Il expose
  `validatedGroupCount`, `toggleGroupValidated` (qui **commite** immédiatement),
  `commit` et `save`. Quand `elevationBackups` change, le store recharge
  l'analyse altimétrique (`useAltimetrieStore().reload`) pour que le profil suive
  la correction. L'onglet Tunnels de `/altimetrie` liste les groupes et alerte
  sur les erreurs ou les traces hors couverture ; `AltimetrieMap` affiche les
  portails (cercles blanc/noir, pins vert/rouge pour la sélection) et
  `AltimetrieProfileWidget` gère la sélection, la création en deux clics, le
  glissement des bornes — projection du curseur sur la trace — et la
  fusion/séparation. Le panneau « Données OSM » a été retiré : l'onglet ne dépend
  plus de la clé USB.

#### Moteur local dormant

Le pipeline historique reste compilé mais n'est plus appelé par l'IHM :

1. lecture du GPX et distances cumulées (`pipeline::load_points`) ;
2. R-tree des segments OSM (`rstar`) et cap de la trace sur fenêtre glissante ;
3. appariement distance + écart de cap, runs contigus par `way_id` ;
4. filtres `minRunLength` / `minLength` ;
5. écriture de `tunnels.json` et du registre.

- `pbf.rs` lit les PBF avec `osmpbfreader` ; `regions.rs` transforme l'index
  Geofabrik ; `download.rs` télécharge les PBF manquants ; `merge_ways`
  déduplique les ways entre PBF régionaux.
- `tunnels_prepare` / `tunnels_detect` restent enregistrés, avec
  `PREPARE_LOCK`, l'événement `tunnels-progress` et la garde d'empreinte. Les
  seuils `Tunnels.Detection.*` autres que `minLength` ne pilotent que ce moteur.
- Nettoyage prévu avec `osm/` et les composants `Osm/*` dans une étape dédiée.

### Gestion OSM partagée (`osm/`)

Le module `osm` est la couche de gestion des fichiers utilisée par la fenêtre
« Données OSM » de l'Accueil et par les **moteurs locaux dormants** (Tunnels,
Communes) :

| Fichier | Rôle |
|---|---|
| `types.rs` | Contrats IPC (`OsmSupportOverview`, `OsmFileStatus`, `OsmRegionCatalog`, `OsmRegionGeometry`, `OsmPresentRegionGeometry`, `OsmProgress`…). |
| `params.rs` | Lecture de `Osm.Fichiers.*` et `Osm.Validite.*`, avec repli historique. |
| `inventory.rs` | Listing des PBF visibles, dates, états, espace disque, tri continent/pays, lecture de l'en-tête PBF. |
| `commands.rs` | Commandes `osm_*`, verrous, téléchargements, suppression, catalogue, géométries. |

- **Paramètres** : `Osm.Fichiers.dossierPbf` (dossier du support),
  `Osm.Fichiers.tailleMaxPbf` (0 = illimité), `Osm.Validite.dureeMaxMois`
  (6–36, défaut 12), `Osm.Validite.renouvellementSemaines` (4–52, défaut 8).
  `Tunnels.Support.actif` reste propre aux tunnels.
- **Migration** : au démarrage, `init_settings_state` déplace les surcharges
  historiques `Tunnels.Support.dossierPbf` / `tailleMaxPbf` vers
  `Osm.Fichiers.*` et élague les tables vides. Le lecteur
  `gpx_tunnels::params::support_from_settings` conserve un repli pour les
  configurations non encore migrées.
- **Fichiers du support** : `regions.json` (catalogue allégé, 554 régions),
  `regions-geometry.json` (géométries GeoJSON de l'index, ~2,8 Mo) et les
  `.osm.pbf`. Les fichiers AppleDouble `._*.pbf` et tout nom commençant par `.`
  sont ignorés. `regions.json` et `regions-geometry.json` sont générés ensemble
  par `ensure_regions_json` lors d'une mise à jour du catalogue (index Geofabrik
  ~3,6 Mo) ou d'un premier téléchargement manuel.
- **Date de génération** : `inventory::pbf_generation_date` lit le premier bloc
  `OSMHeader` (brut ou zlib) et extrait `osmosis_replication_timestamp` ; à
  défaut, la date de création puis de modification du fichier est utilisée.
  Cette date pilote l'âge, les jours restants/dépassés, les états
  `green`/`yellow`/`orange` et la couleur de l'icône.
- **États** : vert si l'âge est inférieur au renouvellement ; jaune dès qu'il
  l'atteint ; orange à partir de 90 % de la durée de validité (ou date inconnue).
  L'état global d'un fichier prime dans l'ordre orange > jaune > vert ; aucun
  fichier donne `empty`.
- **Téléchargements** : la taille distante est lue en HEAD ; elle est
  obligatoire pour un téléchargement manuel. Le plafond
  `Osm.Fichiers.tailleMaxPbf` peut être franchi avec « Télécharger quand même » ;
  l'espace libre (`fs4::available_space`) est toujours vérifié et bloque le
  téléchargement s'il est insuffisant. `download_to_file` écrit un `.part` puis
  renomme atomiquement, vérifie la troncature (`done != total`) et est sérialisé
  par `DOWNLOAD_LOCK` (partagé avec le moteur local dormant des tunnels).
  `OSM_LOCK` sérialise les opérations manuelles (téléchargement, suppression,
  rafraîchissement du catalogue).
- **Catalogue et géométries** : `transform_all` parse l'index une seule fois,
  écrit `regions.json` et `regions-geometry.json`. Les polygones de l'index
  (≤ 2 016 points par région) sont conservés en entier ; à défaut de fichier de
  géométries, `bbox_geometry` fournit un rectangle et la commande renvoie
  `approximate = true`.
- **Interface** : `OsmStatusButton.vue` affiche `mdi-usb` rouge (support absent
  ou non configuré) ou `mdi-map-legend` vert/jaune/orange, avec une infobulle
  détaillée. `OsmFilesDialog.vue` (translucide à 50 %, sans scrim) contient les
  fichiers présents et le panneau de téléchargement. `OsmFileRow.vue` affiche la
  date de génération, les jours restants et les actions ; `OsmRegionDownloadPanel`
  propose une arborescence Continent / pays / région avec recherche, taille HEAD,
  plafond et espace libre ; `OsmFlag.vue` affiche les drapeaux (`flag-icons`,
  repli `mdi-flag`) ; `OsmDeleteDialog.vue` confirme la suppression.
- **Carte** : `Accueil/Map.vue` ajoute deux sources/layers au-dessus des traces :
  `osm-present-regions` (remplissage vert `#4CAF50`, jaune `#FFC107` ou orange
  `#FF9800` à 50 %) et `osm-region-preview` (bleu `#2196F3` à 50 % pour la région
  sélectionnée). La carte se cadre sur l'ensemble des régions présentes à
  l'ouverture, puis sur la région sélectionnée ; la région sélectionnée est
  retirée de la couche des présentes.
- **Commandes** : `osm_support_overview`, `osm_region_catalog`,
  `osm_region_size`, `osm_region_geometry`, `osm_present_region_geometries`,
  `osm_download`, `osm_delete`, `osm_catalog_refresh`. L'événement
  `osm-progress` (`stage`, `regionId`, `regionName`, `filename`, octets,
  pourcentage) suit le catalogue et les téléchargements.
- **Dépendances ajoutées** : `fs4` pour l'espace libre du support, `flate2` et
  `protobuf` pour lire l'en-tête PBF (`osmosis_replication_timestamp`), et
  `flag-icons` côté frontend pour les drapeaux (repli `mdi-flag`).

## Météo (`/weather`)

La vue `/weather?traceId=…` prépare la météo d'une trace à partir d'un cache
quotidien Open-Meteo. Elle s'appuie sur `src/views/Weather.vue`, le store
`src/stores/weather.ts`, les composants `src/components/Weather/` et les
helpers `src/utils/weather*.ts` ; les réglages des courbes sont lus par
`src/composables/useWeatherChartSettings.ts`.

**Stockage et backend** :
- Les groupes sont stockés dans `traces/{trace_id}/groupes.json`, les prévisions
  dans `weather_YYYYMMDD.json` (deux sources possibles) et la liste des
  capitaines dans le paramètre global `Weather.Groupes.Capitaines`
  (`string_list`). Le détail est dans [DATA_STORAGE.md](./DATA_STORAGE.md).
- Le module `src-tauri/src/weather/` regroupe les commandes, le cache, le
  client Open-Meteo, l'échantillonnage (500 m + sommets), le profil de passage
  et le chargement altimétrique. Les références de commandes sont dans
  [COMMANDS.md](./COMMANDS.md).
- `weather_fetch_day` interroge toujours la source principale puis, si son GPX
  existe, la source alternative — indépendamment des groupes sélectionnés ou
  existants. Les appels réseau sont terminés avant les écritures.
- `weather_profile` recalcule un profil sans réseau ; la popup charge tous les
  profils de la journée pour partager les échelles Y entre groupes.

**Interface** :
- La toolbar météo affiche la date sélectionnée au format `sam. 19 déc.` avec la
  couleur de fraîcheur, le nombre de groupes (orange si aucun) et le libellé
  orange `Trace alternative` lorsqu'un groupe de cette source est sélectionné.
  La bascule Principale/Alternative a été retirée.
- La colonne gauche présente les groupes sur une ligne (`G1`, prénom, heure,
  vitesse), avec fond bleu ciel pour la sélection et numéro orange pour la
  trace alternative. Les cartes de courbes sont cliquables et affichent leurs
  extrema ; la légende de précipitations affiche `Aucune` sans précipitation.
- La carte colore la trace selon la palette vent (direction relative et force),
  expose les mini-widgets `complet`/`vent`/`aucun` et une légende adaptée au
  thème clair/sombre.
- La popup des courbes affiche la date avec la couleur météo, le groupe en bleu
  (principale) ou orange (alternative), le curseur d'échelle X centré et les
  légendes dans l'en-tête de chaque graphe. Les axes Y restent fixes pendant le
  défilement horizontal synchronisé des courbes.

**Courbes et interactions** :
- Température : dégradé continu entre les huit seuils de 5 à 40 °C, repères et
  lignes pointillées tous les 5 °C, bornes automatiques multiples de 5.
- Vent : repères et lignes tous les 10 km/h, bornes multiples de 10 ; les
  rafales ont une opacité et un type de trait configurables.
- Précipitations : aire remplie depuis l'axe X avec opacité réglable, lignes
  tous les 0,2 mm/h, sans barres. L'axe d'altitude à droite porte les lignes
  tous les 500 m.
- Les échelles Y sont mutualisées entre tous les groupes ; la largeur X suit le
  profil affiché et l'axe d'altitude reste collé à la fin de la courbe.
- Un glisser sélectionne la même distance sur les trois courbes. Les infobulles
  suivent le pointeur, disparaissent au relâchement et s'aimantent à moins de
  500 m d'un repère de 5 km ou d'un sommet. Leur cadre est blanc/noir pour un
  repère, bleu pour un sommet et gris pour un point interpolé.
- Après une récupération ou un enregistrement de groupes, la popup relance le
  calcul de tous les profils nécessaires à ses échelles partagées.

**Réglages** : `Weather.Visualisation.*` couvre l'axe X et le pas km/px, les
échelles manuelles, les huit couleurs de température, les couleurs du vent,
`Rafales` (opacité et type de trait), `CouleursPrecipitations` (couleur et
opacité), le profil altimétrique et les mini-widgets de carte ;
`Weather.Groupes.Capitaines` est la liste globale des prénoms.

## Vue d'édition caméra (`/edition-camera`)

La vue d'édition caméra (Phase 2 de la spec « Visualisation GPX sur MapBox ») est l'interface de réglage de la caméra qui suit une trace. Elle dispose d'un **playback fonctionnel** avec : génération de keyframes, boucle d'animation `requestAnimationFrame`, contrôles de lecture (Composant A), **graphe SVG d'avancement (§4.6)** et HUD de télémétrie (Composant C). S'y ajoutent le **Composant B** (édition fine des keyframes via `CameraEditor`) et l'**algorithme intelligent de frustum** (spec §3.3) — le tout décrit ci-dessous.

### Architecture

1. **Génération des keyframes** (`src/algorithms/keyframeGenerator.ts`) :
   - Module isolé **sans dépendance UI** (spec §3.2) — ne dépend que de `utils/geo`. Remplaçable sans impacter le reste de l'application.
   - Définit les types du format JSON figé (spec §3.4) : `CamState`, `TraceurPoint`, `Keyframe`, `KeyframeSet`.
   - `generateKeyframes(traceId, feature, sampleStepM = 250, tracePoints?, algorithm = 'frustum', minKeyframeGapM = 1000, terrainSampler?, viewport?)` — deux algorithmes au même format de sortie :
     - **`'simple'` (MVP)** : construit la polyligne indexée par distance cumulée (Haversine), échantillonne un keyframe tous les `KEYFRAME_STEP_M`, interpole la position exacte sur la polyligne à la distance cible, et oriente chaque caméra vers le keyframe suivant (`bearing()`). `time_ms = distance × MS_PER_METER` (vitesse défaut 4000 ms/km). La caméra suit fidèlement la trace.
     - **`'frustum'` (spec §3.3)** : délègue à `src/algorithms/frustum.ts` (placement récursif par visibilité, cf. ci-dessous).
   - **Viewport par ratio d'écran** : `ViewportAspect = '16:9' | '4:3'` et `VIEWPORTS_BY_ASPECT` (1920×1080 / 1440×1080 — même hauteur, le FOV horizontal seul diffère). Le viewport est transmis à l'algorithme et stocké dans le champ `viewport` du JSON. Un jeu de keyframes est **distinct par ratio** (`{trace_id}_169.json` / `{trace_id}_43.json`).
   - Helpers purs d'interpolation (consommés par la boucle de lecture) : `findSegment` (dichotomie O(log n)), `interpolateCam` (bearing interpolé **sur le cercle** — `lerpAngle`, chemin le plus court — pour un **lissage fluide** du cap d'un point de RdV au suivant, sans à-coup ni rotation 360°), `blendCam` (interpolation générique entre deux `CamState` — transitions d'entrée/sortie des pauses), `interpolateTraceur`.
   - **Polyligne indexée par distance** : `buildTracePolyline(feature)` (fallback GeoJSON 2D) et `buildTracePolylineFromPoints(points)` (depuis `TracePoint[]` backend, distances Haversine 2D recalculées + altitude) construisent un tableau de `PolyVertex { lng, lat, d, altitude }` indexé par distance cumulée. `samplePolylineAt(poly, distanceM)` retourne `{ lng, lat, altitude }` (interpolation linéaire de l'altitude entre sommets encadrants). Le curseur les utilise pour avancer **le long de la trace réelle** (et non entre les keyframes échantillonnés), de sorte qu'il épouse les virages au lieu de tirer des cordes droites.

1-bis. **Algorithme de frustum** (`src/algorithms/frustum.ts`, spec §3.3) — placement récursif par visibilité, module pur sans Mapbox :
   - **Principe** : départ avec les keyframes A (départ) et Z (arrivée) ; pour chaque segment, la caméra vole la **corde A→Z** (position interpolée le long de la ligne directe), le traceur suit la trace courbe. Chaque point GPX intermédiaire est testé : projection **frustum perspective complète** (`isInFrustum`, base orthonormée avant/droite/haut + focale en pixels, FOV vertical ~36,87°, **marge `FOV_MARGIN = 0.85`** pour que le curseur reste confortablement dans le cadre) **et** ligne de visée contre le relief (`losOccluded`).
   - **Occlusion par le relief** : `losOccludedByTerrain` échantillonne l'altitude DEM le long de la LOS caméra→point (pas de 50 m), tracée depuis la **position au sol de la caméra** (déduite via `mercatorToLngLat` de sa position 3D — et non du centre de la corde, qui est ~2,4 km en avant). Le module reste indépendant de Mapbox via le type `TerrainSampler = (lng, lat) => number | null` fourni par l'appelant. Sans DEM, fallback sur les points de trace intermédiaires.
   - **Réorientation oblique** : si un point est masqué par le relief, on tente une réorientation du bearing **face au versant** en oblique (30°/45°/60° des deux côtés de la trace, jamais à 90°) ; on garde le candidat qui rend le plus de points visibles.
   - **Insertion récursive** : si l'échec persiste (hors champ latéral/vertical), on insère un keyframe N au point de **moindre courbure** (`bestInsertionPoint`, courbure **moyenne** sur une fenêtre ±3 points — la moyenne évite de pénaliser les bords où la fenêtre est tronquée) et on réitère sur [A,N] et [N,Z]. Anti-surabondance : découpage limité par `minKeyframeGapM` (et `gap/2` en affinage).
   - **Affinage à deux passes** : après résolution, chaque segment est re-validé avec le bearing **interpolé** réel de la lecture (`lerpAngle` entre les caps des deux keyframes) — la résolution par cap constant peut laisser des points sortir du cadre quand la caméra tourne — et re-découpé si besoin.
   - **Modèle d'altitude exagéré** : la caméra est à `terrain(centre) × 1.5 + dist × cos(pitch)` et le traceur à `terrain(traceur) × 1.5` quand le DEM est disponible — cohérent avec le rendu `setTerrain({ exaggeration: 1.5 })` (les altitudes GPX de la route, non exagérées, créaient des fausses occlusions).

2. **Store édition** (`src/stores/edition.ts`) — Pattern Setup Store, état UI éphémère non persisté :
   - **Sélection / cadre** : `selectedTraceId`, `showViewportFrame` (défaut **affiché**) ; **ratio d'écran** `viewportAspect` (`'16:9'` défaut | `'4:3'`) + action `setViewportAspect(aspect)` (affiche le cadre, remet à zéro la sélection keyframe — EditionMap rechargera le fichier du ratio choisi) ; actions `selectTrace`, `clearSelection`, `toggleViewportFrame`.
   - **Algorithme de génération** : `keyframeAlgorithm` (`'frustum'` défaut | `'simple'`), `minKeyframeGapM` (défaut 1000, bornes 200–5000, pas 50) ; actions `setKeyframeAlgorithm`, `setMinKeyframeGapM` qui **forcent la régénération** (EditionMap écoute le changement) et remettent à zéro la sélection du keyframe en cours.
   - **Lecture** : `keyframeSet`, `isPlaying`, `speed` (0.5/1/2/4), `currentTimeMs`.
   - **Getters** : `hasKeyframes`, `totalDistanceM/Km`, `totalDurationMs`, `currentDistanceM/Km`, `progressRatio`, `currentSegment`, `interpolatedCam` (interpolation entre keyframes), `interpolatedTraceur` (échantillonné **le long de la polyligne réelle** à la distance courante — suit les virages, inclut `altitude` interpolée), `markerDistanceM` (haversine cam↔traceur), `markerRelativeBearing` (cap relatif normalisé [-180,180]), `altitudeAtDistance(m)` (closure capturant la polyligne réactive — retourne l'altitude interpolée à une distance donnée, utilisée par le tooltip du ProgressGraph), `currentKeyframe` (keyframe situé à la position courante, tolérance 1 m — pilote le mode du CameraEditor), `canGoNextRdv`/`canGoPrevRdv`.
   - **Actions édition keyframes (Composant B)** : `updateKeyframe(distanceM, updates)` (mute le `cam` d'un keyframe, **sans sauvegarde automatique**), `addKeyframe(distanceM, cam?, traceur?)` (insère un keyframe — interpolation depuis les voisins si non fourni), `removeKeyframe(distanceM)` (supprime — le **km 0 est intouchable**, min 2 conservés), `saveKeyframes()` (sauvegarde **explicite** sur disque), `selectKeyframe(distanceM)`.
   - **Actions lecture** : `setKeyframeSet(set, feature, tracePoints?)` (reset temps + pause, construit la polyligne depuis les `tracePoints` backend si fournis, sinon depuis la feature GeoJSON), `play`/`pause`/`togglePlay`, `setSpeed`, `seekToDistance`, `tick(deltaMs)` (avance le temps de `delta × speed`, **pause auto en fin de course**), `goToNextRdv`/`goToPrevRdv` (**pause auto** si lecture + seek + sélection du keyframe).
   - **Pauses caméra / lecture** : `pauseMode` (exclusif avec `validationMode`), `activePauses`/`currentPause` (tolérance 1 m), `nextPause`/`prevPause`, `canGoNextPause`/`canGoPrevPause`, `goToNextPause`/`goToPrevPause`. Une pause franchie par `tick` déclenche `idle → entering → holding → leaving` : la distance et le temps de parcours sont **gelés**, la caméra rejoint la vue de la pause puis revient à celle de la trace (`blendCam`, easing cubique, durée `Edition.Camera.dureeFlyTo`). `duration_s = 0` = pause infinie (arrêt en fin d'entrée, `play()` déclenche la sortie) ; transitions et maintien sont accélérés par la vitesse de prévisualisation ; un seek, un changement de jeu de keyframes/trace annule la phase. `interpolatedCam` renvoie la caméra de la pause en édition (mode pauses) ou le blend/la caméra de pause en lecture.
   - **Étiquettes** : `labelMode` (exclusif avec `validationMode` et `pauseMode`), `activeLabels` (jeu de la trace courante), `visibleLabels` (fenêtre pré/post autour de la distance courante), `currentLabel` (ancre sous le curseur, tolérance 1 m — pilote le widget et la sélection), `nextLabel`/`prevLabel`, `canGoNextLabel`/`canGoPrevLabel`, `goToNextLabel`/`goToPrevLabel` (pause + seek), `positionAtDistance(m)` (closure sur la polyligne, pour placer les marqueurs), défauts `labelDefaultOrientation`/`labelDefaultPreM`/`labelDefaultPostM`/`labelDefaultZoomPct` lus dans `Edition.Etiquettes.*`, et configurations des sets automatiques `labelAutoStart`/`labelAutoDistance`/`labelAutoEnd` (relues à chaque `applySettings`). Les étiquettes ne modifient pas la caméra.
   - **Changements de cap (analyse)** : `headingChanges` (tous les virages entre keyframes consécutifs via `computeHeadingChanges` — module pur `algorithms/headingChanges.ts`), `brutalHeadingChanges` (filtrés par taux ≥ seuil), `headingChangeThresholdDegPerKm` (défaut 45, bornes 10–1000, pas 5) + `setHeadingChangeThreshold` (**simple filtre d'affichage**, aucune régénération), `showHeadingChangesPanel` + `toggleHeadingChangesPanel` (panneau tableau). Critère « brutal » : taux = `|Δcap| / Δdist` en °/km ; sens de rotation = signe de `bearingDelta` (≥ 0 → **horaire**, < 0 → **anti-horaire**).
   - **Verrous de segments (mode validation)** : `validationMode` + `toggleValidationMode()` (bouton `mdi-camera-lock`), `lockedSegmentFromDistances` (Set des distances de départ des segments verrouillés, dérivé des flags `locked` portés par les keyframes), `currentSegmentFromDistance`, `isSegmentLocked(fromDistanceM)` / `isKeyframeLocked(distanceM)` (un keyframe borde un segment verrouillé — entrant ou sortant) et `isKeyframeCamLocked(distanceM)` (seul le segment **sortant** compte : la caméra reste modifiable pour corriger le segment suivant même si le précédent est validé ; un keyframe hérité reste figé). **Traits bleus persistés** dans `Keyframe.marks` (distances du curseur à chaque pose — plusieurs par segment, écrits par `markValidationClick`, supprimés par `lockSegment`, relecture depuis le JSON keyframes). Actions `markValidationClick()` (clic carte ou Entrée → pose un trait bleu persisté + segment déverrouillé pendant **ce parcours**), `lockSegment` / `unlockSegment` / `toggleSegmentLock` (bascule par **double-clic** sur le segment de la timeline), persistance via `saveKeyframes()`. Un `watch(currentSegmentFromDistance)` verrouille le segment **précédent** quand le curseur le quitte **sans marque posée pendant ce parcours** (verrouille + efface ses traits persistés) ; une marque posée pendant le parcours le protège uniquement pour ce parcours, puis est **consommée** à la sortie — un re-parcours sans Entrée le reverrouillera (aucune purge globale au retour km0, une vérification peut se faire segment par segment). Les **seeks manuels** (clic timeline, navigation RdV, km0, animation fly-to — signal `suppressAutoLock`) sont **neutres** : ni verrouillage, ni consommation de marque ; seule la progression naturelle de la lecture (`tick`) traverse et verrouille. **Gardes** : `updateKeyframe` bloqué si la caméra du keyframe est figée (`isKeyframeCamLocked` : segment sortant verrouillé ou keyframe hérité), `removeKeyframe` bloqué si le keyframe borde un segment verrouillé (entrant ou sortant), `addKeyframe` bloqué dans un segment verrouillé. Verrouillage monotone (le clic ne déverrouille jamais) ; verrous et marques réinitialisés à la régénération des keyframes. **Héritage** : `isSegmentInherited(fromDistanceM)` lit le flag `inherited` du keyframe ; `markValidationClick`/`unlockSegment` refusent un segment hérité ; `overrideInheritedSegment(fromDistanceM)` le détache après confirmation (`localOverride`, verrou levé, sauvegarde immédiate). Les verrous hérités comptent dans l'avancement.

2-bis. **Store keyframes** (`src/stores/keyframes.ts`) — Pattern Setup Store, persistance des keyframes sur disque :
   - Actions `loadKeyframes(traceId, viewportAspect)` : charge les keyframes du ratio depuis `keyframes/{trace_id}_169.json` / `{trace_id}_43.json` via `get_keyframes`. Retourne `null` si absent ou invalide (validation minimale : `trace_id` + `keyframes` non vide).
   - Actions `saveKeyframes(set)` : sauvegarde un `KeyframeSet` via `save_keyframes` (écriture atomique côté Rust). Le ratio (et donc le fichier cible) est **dérivé du champ `viewport`** du jeu — jamais de désynchronisation possible.
   - Actions `clearKeyframes(traceId, viewportAspect)` : supprime le fichier via `delete_keyframes` (tolérant si absent).
   - Utilisé par `EditionMap.vue` : charge les keyframes persistés en priorité, sinon génère et sauvegarde (best-effort).

2-ter. **Store pauses** (`src/stores/pauses.ts`) — persistance de `traces/{trace_id}/pauses.json` (ou `alternative/pauses.json`), **indépendant du ratio** :
   - `pauseSet`, `variant`, getter `pauses` trié ; `loadPauses(traceId, variant)`/`setPauseSet`/`clearPauseSet`/`clearPauses`.
   - Les **réglages** `updatePauseCam`/`setPauseDuration` sont **staged en mémoire** ; `saveNow()` écrit le jeu (bouton « Modifier la pause » de l'éditeur). `addPause`/`removePause` persistent automatiquement (debounce 300 ms, variante figée) ; `flushPendingSave` solde une écriture d'ajout/suppression avant un changement de source. L'éditeur capture une **baseline** à l'arrivée sur une pause ; « Annuler » la restaure, quitter la pause/le mode annule les réglages non enregistrés.

2-quater. **Store étiquettes** (`src/stores/labels.ts`) — catalogue fusionné et persistance de `traces/{trace_id}/labels.json` (ou `alternative/labels.json`), **indépendant du ratio** :
   - **Catalogue** : `loadCatalog()` appelle `get_etiquettes_catalog` (fusion récursive du bundle `{resource_dir}/etiquettes/` et du dossier utilisateur `…/com.jean-marc.baubet.visugps2/etiquettes/`, **utilisateur prioritaire**, toutes les bases `*__center.svg`, **y compris `km-*`**) ; `loadEtiquetteSvg(folder, base, orientation)` met en cache le contenu d'une variante (`get_etiquette_svg`, repli `center`) ; `entriesInFolder(folder)` filtre le dossier courant **et exclut les `km-*`** (sélecteur manuel). Le cache `svgCache` est exposé : il déclenche le rendu des marqueurs et la couleur des rectangles de timeline.
   - **Jeu** : `labelSet`, `variant`, getter `labels` trié ; `loadLabels`/`setLabelSet`/`clearLabelSet`/`clearLabels`. `addLabel(distance, source, defaults, anchor?)`, `removeLabel` et `moveLabel` (timeline : distance changée, coordonnées effacées) sont **auto-persistés** (debounce 300 ms, variante figée) ; `setLabelCoordinates` (glisser carte) n'écrit que `lng`/`lat` — la distance et la fenêtre pré/post ne bougent pas ; `updateLabel` (source SVG, orientation, pré/post, zoom) est **staged**, `saveNow()` enregistre (« Valider »).
   - **Étiquettes automatiques** : `autoLabels(kind)` / `hasAuto(kind)` filtrent par `TraceLabel.auto` (`start`/`end`/`distance`) ; `generateAutoLabels(kind, specs, positionAt)` **remplace** le set (identifiants, coordonnées de la trace, sauvegarde debounce) ; `removeAutoLabels(kind)` le supprime. La génération est construite par `algorithms/autoLabels.ts` (module pur) : `deriveDistanceBase` remplace le préfixe `km-<n>` ; `buildAutoLabelSpecs(kind, settings, totalDistanceM)` produit le départ (0 m, `pre_m = 0`), l'arrivée (distance totale, `post_m = 0`) et les paliers tous les 10 km **strictement avant l'arrivée** (marge 50 m). Base vide = set inactif.

3. **Vue** (`src/views/EditionCamera.vue`) :
   - `v-main` en **colonne flex** : un wrapper carte (`position: relative`, `flex: 1`) contenant `EditionMap` + overlays `ViewportFrame`, `TelemetryHud` et `DistanceHud`, puis `PlaybackControls` en bandeau bas fixe.
   - Au montage : précharge `appStore`, `settingsStore`, `tracesStore`. **Garde-fou** : si `selectedTraceId` est `null` (rechargement direct), `router.replace({ name: 'accueil' })` ; si la trace sélectionnée n'est pas « clean » (`audit_status !== 'clean'`), `router.replace({ name: 'audit', query: { traceId: trace.id } })` (une trace doit être auditée avant l'édition caméra, cf. § « Audit GPX »).

4. **Carte + lecture** (`src/components/Edition/EditionMap.vue`) :
   - Carte Mapbox GL **dédiée** (distincte de `Accueil/Map.vue`). Style `standard-satellite` ; **terrain/élévation** via source `raster-dem` (`mapbox-terrain-rgb`) + `setTerrain({ exaggeration: 1.5 })` ; pitch 60° par défaut (spec §7).
   - **Grille terrain fine pour l'occlusion** (`buildTerrainGrid`) : `queryTerrainElevation` ne lit que les tuiles DEM chargées pour la caméra courante (zoom ~10 = ~60 m/px au moment de la génération, trop grossier pour les buttes côtières). On télécharge donc les tuiles **`mapbox.terrain-rgb` à zoom 13 (~7 m/px)** sur l'emprise de la trace (pad ~2,5 km pour couvrir la LOS), on décode l'altitude RGB→m (`-10000 + ((R·256² + G·256 + B) × 0.1)`) dans un canvas, et on construit une grille ~100 m (`TERRAIN_GRID_STEP_DEG = 0.001`) exagérée ×1,5. `sampleTerrain(lng, lat)` sert de `TerrainSampler` à l'algorithme frustum ; la **régénération est déclenchée** dès que la grille est prête si la génération initiale n'a pas pu en bénéficier (`scheduleTerrainRegeneration`).
   - Charge la géométrie via `tracesStore.getTraceGeometry` (LineString **rouge paramétrable** `Edition.Couleurs.trace`, épaisseur paramétrable `Edition.Couleurs.epaisseurTrace`), les points riches via `tracesStore.getTracePoints` (altitude + distance), pose le **curseur bordé de blanc** (CircleLayer WebGL `edition-marker-dot`, couleur paramétrable `Edition.Couleurs.curseur`, source GeoJSON point mise à jour via `source.setData()`), **positionne directement la caméra au départ (km 0)** — pas de vue globale (`fitBounds` d'emprise supprimé), **puis charge les keyframes persistés du ratio actif** via `ensureAspectKeyframes(aspect, { active })`. Si absents ou invalides, les génère et les sauvegarde (best-effort) via `keyframesStore.saveKeyframes` avant de les pousser dans `editionStore` avec les `tracePoints` (polyligne enrichie altitude). Avant la génération, le composant charge et applique les **paramètres d'édition** (`settingsStore.loadSettings()` + `editionStore.applySettings(true)`) : algorithme, gap min, zoom/pitch par défaut (`defaultZoom`/`defaultPitch` transmis à `generateKeyframes`) et viewport initial. Les **pauses** de la source sont chargées avec la trace (`pausesStore.loadPauses`) et remplacées à chaque bascule de variante ; les écritures en attente sont soldées avant le rechargement et au démontage. Les **étiquettes** sont chargées de la même façon (`labelsStore.loadLabels`/`setLabelSet`) et le **catalogue** est chargé une fois ; des **marqueurs DOM** (`mapboxgl.Marker` ancré `bottom`, élément SVG redimensionné vectoriellement, offset de pointe du PRD) sont synchronisés par identifiant sur les étiquettes dont la fenêtre pré/post contient la distance courante, interactifs et **draggables en mode étiquettes seulement** (les étiquettes **automatiques** ne le sont jamais : leur position découle du paramétrage). Un glisser passe la carte en **vue 2D** (pitch/cap 0), enregistre la coordonnée déposée (`setLabelCoordinates`, possiblement **hors trace**) sans toucher à la distance, puis restaure la caméra 3D. Les couleurs/épaisseur de la trace et la couleur du curseur sont **réactives** (`watch` → `map.setPaintProperty`). **Écran vierge au lancement** : la carte est montée masquée (`.map-loading` : `opacity: 0`) tant que `editionStore.editionViewReady` est `false` ; la vue (carte + overlays + bandeau) n'est révélée qu'au premier événement Mapbox **`idle`** (toutes les tuiles visibles chargées) — `revealView` positionne la caméra au km 0 puis **force le recalcul de l'altitude caméra** (`repositionCameraForTerrain` : le setter `center` de Mapbox v3 ne recalcule que si le centre change, d'où un double saut sub-pixel ; le relief chargé relève le terrain, sans ce recalcul le curseur serait décalé vers le bas) — avec un **`v-progress-circular` centré** pendant le chargement.
   - **Deux fichiers par trace (un par ratio)** : `ensureAspectKeyframes(aspect, { active, force? })` charge le fichier persisté du ratio sinon le génère (`generateKeyframesFor`, viewport par ratio) ; ne pousse dans le store que le **ratio actif**. À l'ouverture, le ratio actif (16:9 par défaut) est chargé/généré puis **l'autre ratio est garanti en arrière-plan**. Le changement de ratio (watcher `viewportAspect`) re-charge/génère les deux ; un changement d'**algorithme/gap régénère les deux fichiers** (`force`). Les ratios générés avant la grille fine du relief sont mémorisés (`aspectsPendingTerrain`) et **régénérés** dès que la grille est prête. En **variante alternative**, les deux ratios sont attendus, puis `alternative_sync_keyframes` est appelée (ouverture, changement de ratio, après une régénération) et le ratio actif est rechargé si le fichier a changé — l'héritage de la principale est ainsi réappliqué.
   - **Boucle d'animation** pilotée par `editionStore.isPlaying` : une `requestAnimationFrame` calcule le delta réel (`performance.now()`), déclenche `tick(delta)`, puis applique l'état interpolé (`map.jumpTo` pour la caméra, `source.setData()` pour le curseur). En pause, un `watch(currentTimeMs)` **anime** le déplacement vers la nouvelle position (clic timeline, navigation RdV…) sur la durée paramétrable `Edition.Camera.dureeFlyTo` (100–1000 ms, défaut 250) : `startSeekAnimation` pose `currentTimeMs` frame par frame avec un easing cubique (caméra + marqueur + curseur timeline glissent ensemble), en court-circuitant le watcher (`suppressSeekWatch`). La boucle de lecture annule toute animation de seek en cours. Arrêt propre du rAF au démontage.
   - **Mode validation** : un handler `map.on('click')` (le premier clic de la carte édition) appelle `editionStore.markValidationClick()` — en validation, un clic sur la carte signale un « problème » sur le segment courant (il reste déverrouillé). Sur un segment **hérité** de la principale, le clic émet une demande de détachement (confirmation) au lieu de le déverrouiller.
   - **CircleLayer vs Marker DOM** : le curseur utilise une CircleLayer (pipeline WebGL) au lieu d'un `mapboxgl.Marker` (élément DOM). Cela garantit une synchronisation parfaite avec le terrain 3D pendant les mouvements rapides de caméra (virages serrés, lacets), là où un Marker DOM se désynchronise de la projection WebGL.

5. **Composants** (`src/components/Edition/`) :
   - `EditionToolbar.vue` : `v-app-bar` semi-transparente. Titre de la trace, **bouton ViewPort** (**flip-flop** 16:9 / 4:3 — icône `mdi-monitor` en 16:9 / `mdi-monitor-small` en 4:3, chaque ratio exploite son propre fichier keyframes et son cadre ; **couleur** = avancement du verrouillage : vert 100 %, jaune > 50 %, orange ≥ 10 %, rouge sinon), bouton **Mode validation** (`mdi-camera-lock`, surligné quand actif, arme le verrouillage automatique des segments pendant la lecture), bouton **Mode pauses** (`mdi-panorama-outline`, orange quand actif, exclusif des modes validation et étiquettes), bouton **Mode étiquettes** (`mdi-label`, bleu `#2196F3` quand actif, exclusif des modes validation et pauses), bouton **Paramètres** (`mdi-cog-outline` → émet `open-settings` ; **flip-flop** : ouvre/ferme le panneau, surligné `primary` quand actif — comme sur l'Accueil) et bouton **Quitter** (`mdi-location-exit`, retour à l'accueil). Algorithme / Gap min / zoom/pitch / viewport / couleurs sont gérés dans le **panneau Paramètres** (cf. `SettingsDrawer`), plus dans la barre.
   - `ViewportFrame.vue` : overlay CSS pur (z-index 5, `pointer-events: none`). Rectangle **au ratio sélectionné (16:9 ou 4:3)** centré (plus grand possible, mesuré au `ResizeObserver`), masque sombre ~70 % via `box-shadow` gigantesque, trait blanc 2 px, libellé « ViewPort · 16:9 · 1920×1080 » (ou 4:3 · 1440×1080). **En mode validation**, le cadre et son libellé prennent la couleur de la source éditée : **vert** `#4CAF50` pour la trace principale, **violet** `#BA68C8` pour l'alternative (style inline, plus de classe `.mode-validation`). **En mode pauses**, cadre et libellé passent en **orange** `#FF9800` (modes exclusifs). **En mode étiquettes**, ils passent en **bleu** `#2196F3`. Purement informatif.
   - `PlaybackControls.vue` (Composant A, spec §4.3) : bandeau bas compact (~82 px), en **layout horizontal** — le graphe SVG d'avancement à gauche + une colonne de boutons à droite (2 rangées alignées sur les zones du graphe : RdV précédent/suivant en **vert** (comme les ticks RdV) au-dessus, km0 / Play-Pause / **lecture accélérée** (double chevron `mdi-chevron-double-right`, ×`acceleration`) / dernier point en dessous), **regroupés du même côté que les widgets d'édition**. **Vitesse normale 1×** ; le bouton double chevron bascule la lecture accélérée au facteur paramétrable `Edition.Playback.acceleration` (1.5–8, défaut 2). La navigation entre RdV délègue au store (`goToNextRdv`/`goToPrevRdv`). En **mode pauses**, les chevrons de la rangée 1 passent en **orange** et naviguent entre les pauses (`goToNextPause`/`goToPrevPause`) ; en **mode étiquettes**, ils passent en **bleu** et naviguent entre les ancres (`goToNextLabel`/`goToPrevLabel`).
   - `ProgressGraph.vue` (spec §4.6) : graphe SVG d'avancement inséré dans `PlaybackControls`. Timeline horizontale **proportionnelle à la trace** (3 px / 100 m), **alignée à droite quand elle est plus courte que le viewport** (ResizeObserver + `margin-left: auto`). Trois zones de haut en bas : **Points de RdV** (ticks cliquables, keyframes, hauteur limitée et centrés, rendus **au-dessus** du curseur ; chaque tick est **scindé en deux zones verticales** — zone supérieure = **ZOOM** (rouge `#F44336` si ≠ `zoomDefaut`), zone inférieure = **PITCH** (orange `#FF9800` si ≠ `pitchDefaut`), vert `#4CAF50` sinon — pour identifier les RdV au cap modifié vs tilt/zoom ; **trait rouge** en haut de zone pour chaque segment **non verrouillé** (disparaît à la validation), **trait cyan** au même endroit pour un segment **hérité** de la principale (tooltip « Validé sur la trace principale — hérité ») ; entre deux ticks consécutifs, une **bande colorée** pour **chaque** changement de cap, **sous** le curseur orange — couleur = sens (teal **horaire** / deep-purple **anti-horaire**), **épaisseur** = intensité du taux : trait 2 px sous le seuil puis +2 px par bande de 30 °/km (45, 75, 105, 135…), tooltip SVG « Δcap · distance · taux » ; **double-clic** sur un segment → **bascule du verrou** (Verrouiller / Déverrouiller selon l'état, `toggleSegmentLock`) — sur un segment **hérité**, ouvre la confirmation de détachement), **Avancement** (piste + jauge jaune + repères 10 km cliquables + curseur 3 px **étendu verticalement** sur toute la hauteur des zones RdV — couleur pilotée par le paramètre `Edition.Couleurs.curseur` — + avancement), **Graduation** (libellés « X km » — premier/dernier alignés sur les bords pour rester visibles, dernière dizaine masquée si le total est à < 2,5 km d'un multiple de 10 — + tooltip de survol blanc, distance + altitude via `altitudeAtDistance`). Clic → `seekToDistance` + `selectKeyframe` (sélection pour l'éditeur). **Scroll DOM natif** (viewport `overflow-x: auto`, scrollbar masquée en CSS) pour un rendu fiable sur les traces longues (contrairement à une translation SVG, cullée par le moteur de rendu). **Auto-scroll** centré sur le curseur (~30 % du viewport) pendant la lecture : boucle `requestAnimationFrame` dédiée, détection du scroll utilisateur par **comparaison de valeur** (`lastProgrammaticScrollLeft`) et non par un flag booléen (les events `scroll` sont asynchrones — un flag levé autour de `scrollLeft` serait déjà réinitialisé quand l'event se déclenche). Suspendu 1,5 s après un scroll manuel (molette ou drag). **Mode pauses** : les calques keyframes (ticks, verrous, hérités, caps, marques) sont masqués et seuls les **traits orange des pauses** (clic = seek exact, zone de clic élargie) restent ; hors mode pauses, les pauses ne sont pas affichées sur la timeline des keyframes. **Mode étiquettes** : mêmes masquages ; la zone RdV affiche des **rectangles** couvrant la fenêtre pré/post de chaque étiquette, **fond à la couleur de l'étiquette** (dégradé du SVG), répartis sur des **pistes verticales** (8 px, 3 max) pour les fenêtres qui se chevauchent et surmontés d'un tick d'ancre blanc ; clic = seek sur l'ancre, glisser = déplacement de l'ancre ; l'étiquette sous le curseur est entourée de blanc.
   - `TelemetryHud.vue` (Composant C, spec §4.5) : overlay coin supérieur droit, fond semi-transparent sombre, texte blanc. Paramètres caméra (Zoom/Pitch/Bearing/Lng/Lat) + section Traceur (Altitude interpolée depuis la polyligne) + relation caméra↔curseur (Distance/Cap). **Masqué par défaut** : visible uniquement si le paramètre `Edition.Camera.afficherTelemetrie` (bool) est actif et si des keyframes sont chargés ; bouton **Fermer** en en-tête (comme le panneau des caps brutaux, `pointer-events: auto`) — la fermeture **vaut pour la session** (la sauvegarde d'un autre paramètre ne réaffiche pas le HUD ; seul un changement du paramètre lui-même le réaffiche). **Lignes Zoom et Pitch colorées** comme les ticks RdV de la timeline : **vert** quand la valeur est celle par défaut (`zoomDefaut`/`pitchDefaut`), **orange** (pitch ≠ défaut) / **rouge** (zoom ≠ défaut) sinon — comparaison avec **tolérance** (moitié du pas de réglage) pour absorber la dérive de l'interpolation en lecture.
   - `DistanceHud.vue` : overlay **barre du bas** (à gauche des boutons d'action), fond semi-transparent sombre, affiche `X.XX / Y.YY km` (distance parcourue en **orange** `#FF9800`, distance totale en blanc atténué). **En mode validation**, le fond prend la couleur de la source éditée : **vert** `rgba(76,175,80,.85)` pour la principale, **violet** `rgba(186,104,200,.85)` pour l'alternative (style inline). Intégré dans `CameraEditor`. Masqué sans keyframes.
   - `HeadingChangesPanel.vue` : overlay **tableau** (haut-gauche, `pointer-events: auto`), affiché par `showHeadingChangesPanel` — **affichage par défaut paramétrable** (`Edition.Camera.afficherCapBrutaux`, comme le HUD de télémétrie), fermé par son bouton Fermer. Liste les changements de cap **brutaux** (`brutalHeadingChanges`) : `Départ km`, `Arrivée km`, `Δ dist km` (2 décimales), `Δ cap` (signé), `Taux °/km` — **code couleur par colonne** : Départ/Arrivée **jaune** pour le segment sous le **curseur d'avance** (auto-scroll centré), **Δ dist/Δ cap** colorés par le **sens** (teal horaire / deep-purple anti-horaire), **Taux °/km** coloré **jaune → rouge** par bande de taux (45, 75, 105, 135… via `headingRateColor`). Clic sur une ligne → `seekToDistance` + `selectKeyframe` (début du virage). Légende (teinte sens + code couleur taux) + **champ seuil °/km** (10–1000, pas 5 — filtre du tableau). `v-table` compact, fond sombre translucide, scroll interne si trop de lignes.
   - `CameraEditor.vue` (Composant B, spec « Interface de contrôle MapBox ») : widgets de manipulation directe superposés sur la carte, **pilotés par la position de lecture** (`currentKeyframe`). **Hors RdV** → bouton « Ajouter un point de RdV » (sous le compas). **Sur un RdV** → widgets : **switch Cible** (pitch à 0° + croix bleue + drag sur carte pour viser, sauvegarde `cam.lng/lat`), **sliders Pitch/Zoom customs** (drag vertical + molette ±1 pas, double-clic ou clic sur valeur orange pour remettre les **valeurs par défaut des paramètres** `Edition.Camera.pitchDefaut`/`zoomDefaut`, **vert** sur la valeur par défaut sinon **bleu**), **CompassBandeau** (bandeau ±90°, défilement **infini** sur 3 copies -360°…720°, drag + molette ±1°, repère rouge fixe). **Barre d'actions** en bas : Undo (restaure la baseline), Supprimer (grisé sur le km 0), Sauvegarder (**grisé tant que non modifié** — sauvegarde explicite). **Verrouillage carte** : sur un RdV, toutes les interactions Mapbox sont désactivées tant que le mode Cible est inactif. **Keyframes verrouillés** : si la caméra du keyframe courant est figée — segment **sortant** verrouillé (mode validation) ou keyframe **hérité** — un badge cadenas s'affiche et les widgets (sliders, compas, Cible, Undo) sont **désactivés** ; l'état du segment **précédent** n'entre pas en compte, pour pouvoir corriger un segment invalide sans dévalider son voisin. La suppression reste bloquée dès qu'un segment voisin est verrouillé (supprimer le keyframe effacerait la validation de ce segment). La protection réelle est portée par les gardes du store. Le badge prend l'icône `mdi-source-branch` quand le segment est **hérité** de la principale (détachement par confirmation). **Mode pauses** : la cible est la **pause** sous le curseur (jamais un keyframe) — mêmes widgets (switch Cible, Pitch, Zoom, Cap) plus un curseur **Timer 0–60 s** (0 = ∞) ; « Ajouter une pause » **arrête la lecture** ; les réglages sont staged, puis enregistrés par « Modifier la pause » (orange) ou annulés par « Annuler » (bleu), avant retour à « Supprimer la pause ». Quitter la pause ou le mode annule les réglages non enregistrés. Raccourcis : Espace Play/Pause, flèches ←/→ navigation RdV (ou pauses en mode pauses, étiquettes en mode étiquettes).
   - `LabelEditor.vue` (mode étiquettes) : remplace `CameraEditor` quand `labelMode` est actif. Deux panneaux empilés en bas à droite pour limiter la surface : **sélecteur** étroit (fil d'Ariane, dossier parent, sous-dossiers, liste défilante verticale des `*__center.svg` affichés à **100 %**, nom en infobulle) et **réglages** (aperçu redimensionné à l'échelle du zoom, orientation Gauche/Centre/Droite, zoom 50–250 %, mini-timeline pré/post à deux curseurs, libellés Zoom/Pré/Post cliquables pour remettre les défauts, boutons Annuler/Valider — sur la même ligne — ou Supprimer/Ajouter une étiquette, HUD distance). Un **double-clic** dans le sélecteur remplace le SVG de l'étiquette éditée (brouillon). Les réglages sont staged jusqu'à « Valider » ; le déplacement carte (possiblement hors trace) conserve la distance et la fenêtre pré/post. **Étiquettes automatiques** : trois cases à cocher (Départ, Distance, Arrivée) au-dessus du bouton d'ajout ; leur état reflète la présence du set, cocher génère, décocher supprime, et toute modification des paramètres régénère les sets présents. Une étiquette automatique est **en lecture seule** (contrôles désactivés, mention dédiée) et supprimable individuellement.

6. **Déclencheur** (`src/components/Accueil/Circuit.vue`) :
   - Le bouton **Éditer** appelle `editerCircuit()`, qui **enchaîne les deux barrières** : trace à auditer (`audit_status !== 'clean'`) → `router.push({ name: 'audit', query: { traceId: trace.id } })` ; passages multiples à valider (`multiride_status === 'pending'`) → `router.push({ name: 'multiride', query: { traceId: trace.id } })` ; sinon → édition caméra. Son icône porte l'état : `mdi-map-marker-path` **orange** (à auditer) ou `mdi-pencil` (libre — la couleur traduit l'avancement du verrouillage), **forcée visible** hors survol tant qu'une barrière subsiste ou que l'édition est incomplète. La trace est désignée par la **query** de la route.
   - Les **actions de consultation** vivent sur la **seconde rangée** : `mdi-map-marker-path` **vert** (seulement si `audit_archived`, ouvre `/audit` en consultation), `mdi-repeat` (jaune / verte / blanche selon l'état, ouvre `/multiride`), `mdi-terrain` (altimétrie, jaune tant que l'analyse n'est pas validée, verte ensuite, blanche si validée sans montée) et `mdi-city` (communes). Le volet **Info** (icône `mdi-information-outline`) porte la synthèse décrite au §5.
   - Un **geste** dans `/multiride` invalide la validation — la trace repasse à valider, et l'icône `mdi-repeat` repasse au jaune jusqu'à une nouvelle validation.

### Carte satellite + terrain (vs. Accueil/Map.vue)

| Aspect | `Accueil/Map.vue` | `Edition/EditionMap.vue` |
|---|---|---|
| Rôle | Navigation, clustering, favoris | Rendu « cinematic » + lecture d'une trace |
| Style | `mapbox://styles/mapbox/standard` | `mapbox://styles/mapbox/standard-satellite` |
| Terrain | Non | `raster-dem` `mapbox-terrain-rgb`, exaggeration 1.5 |
| Pitch | 0 (défaut) | 60° (défaut, spec §7) |
| Sources | `traces` (clusters), `favorites`, `displayed-traces`, `focus-traces` | `edition-trace` (LineString), `edition-terrain` (DEM) |
| Marker | Aucun | CircleLayer WebGL jaune (`edition-marker-dot`), mis à jour via `source.setData()` |
| Animation | Aucune | Boucle `requestAnimationFrame` pilotée par `editionStore` |

### Stockage par mode d'exécution

```
{app_data_dir}/
├── .env                     # Mode actif (APP_ENV_DEV / APP_ENV_PROD)
├── ModeExe.toml             # Définition des modes
└── {active_mode}/           # Ex : OPE, EVAL_essai
    ├── traces.json          # Registre des traces importées (Vec<TraceMetadata>)
    ├── traces/              # Un dossier par trace (le dossier est le discriminant)
    │   └── {trace_id}/      #   gpx, .gpx.orig, audit.json, multiride.json,
    │                        #   communes.json, altimetrie.json, trace.geojson,
    │                        #   keyframes_169|_43, pauses.json, labels.json
    ├── config-dev.toml      # Surcharges de paramètres (dev)
    └── config.toml          # Surcharges de paramètres (prod)
```

### Commandes Tauri du module GPX

| Commande | Description |
|----------|-------------|
| `import_gpx_file` | Ouvre le sélecteur natif, parse le GPX, copie le fichier, met à jour le registre. Retourne `TraceMetadata`. |
| `get_traces` | Retourne `Vec<TraceMetadata>` pour le mode d'exécution actif. |
| `delete_trace` | Supprime le **dossier entier** `traces/{trace_id}/` (GPX, backup `.orig`, GeoJSON, keyframes) + l'entrée du registre (écriture atomique). |
| `update_trace` | Mise à jour partielle (PATCH) d'une trace : `favorite` et/ou `is_displayed` (persistés). |
| `get_trace_geometry` | Retourne la géométrie GeoJSON d'une trace (cache, ou régénéré depuis le GPX). |
| `get_trace_points` | Retourne les points d'une trace avec altitude et distance cumulée 3D (re-parse le GPX). |
| `save_keyframes` | Sauvegarde un jeu de keyframes dans `keyframes_{ratio}.json` (écriture atomique). |
| `get_keyframes` | Charge les keyframes persistés d'une trace pour un ratio (`None` si absent). |
| `delete_keyframes` | Supprime le fichier keyframes d'un ratio (tolérant si absent). |
| `save_pauses` | Sauvegarde `pauses.json` de la source demandée (écriture atomique) ; pour l'alternative, exige un GPX publié. |
| `get_pauses` | Charge les pauses d'une source (`None` si absent). |
| `delete_pauses` | Supprime `pauses.json` de la source (tolérant si absent). |
| `save_labels` | Sauvegarde `labels.json` de la source demandée (écriture atomique) ; pour l'alternative, exige un GPX publié. |
| `get_labels` | Charge les étiquettes d'une source (`None` si absent). |
| `delete_labels` | Supprime `labels.json` de la source (tolérant si absent). |
| `get_etiquettes_catalog` | Catalogue fusionné (bundle + dossier utilisateur) : dossiers et étiquettes `*__center.svg` hors `km*`. |
| `get_etiquette_svg` | Contenu SVG d'une variante (`center`/`left`/`right`), utilisateur prioritaire, repli `center`. |

> Référence complète des 131 commandes Tauri dans [COMMANDS.md](./COMMANDS.md).

---

**Note** : Cette architecture est conçue pour être simple et extensible. Suivez ces patterns pour maintenir la cohérence du projet.

**Dernière mise à jour** : 2026-12-19
