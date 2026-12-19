# Contexte du Projet - VisuGPS2

> **Documentation destinée à Claude Code et aux développeurs**
> Ce fichier fournit le contexte complet du projet pour faciliter le développement assisté par IA.

## Vue d'ensemble

VisuGPS2 est une **application desktop multiplateformes** basée sur Tauri + Vue 3 + Vuetify, conçue pour fonctionner en dual-screen avec communication inter-fenêtres et synchronisation de thème.

Le **workflow principal** de l'application est : **import GPX → audit (si anomalies) → passages multiples (si portions répétées) → édition caméra**. Une trace n'est **valide** que si elle est auditée ; les traces importées présentant des anomalies (aller-retours ponctuels, boucles de giratoire) doivent être auditées via la vue `/audit` avant de pouvoir entrer en édition caméra, et les portions parcourues plusieurs fois détectées par le module Multiride doivent être **validées** via la vue `/multiride`. Les deux barrières s'enchaînent : l'audit d'abord, les passages multiples ensuite. Une fois la trace **propre**, l'**analyse altimétrique** est disponible via l'icône `mdi-terrain` de son circuit, **indépendamment de Multiride**. Cette analyse n'est qu'une proposition tant que l'opérateur ne l'a pas **validée** depuis la vue `/altimetrie` : l'icône reste jaune tant qu'aucune sauvegarde utilisateur n'a eu lieu, puis passe au vert.

### Objectifs du projet
- Créer une application desktop native multi-fenêtres
- Détecter automatiquement la configuration multi-écran
- Ouvrir une fenêtre secondaire sur l'écran opposé
- Synchroniser l'interface et l'état entre fenêtres
- Gérer les affichages (resolution, position, scale factor)

### Caractéristiques principales
1. **Dual-screen support** : Détection automatique et placement sur écrans différents
2. **Synchronisation inter-fenêtres** : Thème dark/light et communication d'événements
3. **Modularité Rust** : Code organisé en modules (display.rs, lib.rs)
4. **Multi-plateforme** : macOS (NSScreen) et Windows (Tauri API, Win32)
5. **Architecture clean** : Séparation claire des responsabilités

## Stack technique

### Frontend
- **Vue 3.4+** avec Composition API et `<script setup>`
- **TypeScript** pour le typage statique
- **Vuetify 3.5+** pour les composants UI Material Design
- **Pinia** pour la gestion d'état (setup stores pattern)
- **Vue Router 4.2+** pour la navigation
- **Vite** comme build tool

### Backend/Desktop
- **Tauri 2.x** pour l'application desktop native
- **Rust** pour le backend Tauri (code modulaire)
- **objc2** + **objc2-app-kit** : Détection NSScreen sur macOS
- **windows crate** : Win32 API pour Windows

### Outils
- **npm** comme gestionnaire de packages
- **Sass** pour les styles (via Vuetify)
- **vite-plugin-vuetify** pour l'auto-import des composants
- **cargo** comme gestionnaire de dépendances Rust

## Architecture du projet

### Structure des fichiers

```
VisuGPS2/
├── src/                       # Code source frontend (Vue 3 + TypeScript)
│   ├── router/
│   │   └── index.ts          # Routes (Accueil, Visualisation, EditionCamera, Audit, Multiride, Altimétrie, Météo, ScreenBis)
│   ├── stores/
│   │   ├── index.ts          # Configuration Pinia
│   │   ├── app.ts            # Store applicatif (thème, displays, modes d'exécution)
│   │   ├── settings.ts       # Store des paramètres de configuration
│   │   ├── tailscale.ts      # Store du pilotage Tailscale (statut, démarrage, sortie)
│   │   ├── traces.ts         # Store des traces GPX importées
│   │   ├── keyframes.ts      # Store de persistance des keyframes (loadKeyframes, saveKeyframes, clearKeyframes)
│   │   ├── edition.ts        # Store de la vue d'édition caméra (trace, lecture, keyframes)
│   │   ├── audit.ts          # Store du module Audit GPX (détection AR/RP, archive, corrections)
│   │   ├── multiride.ts      # Store du module Multiride (détection, ajustements, validation)
│   │   ├── communes.ts       # Store des communes traversées (file d'attente, consultation)
│   │   ├── altimetrie.ts     # Store Altimétrie (analyse, montées, édition, sauvegarde)
│   │   ├── tunnels.ts        # Store Tunnels (fichier, édition, file d'attente hermes)
│   │   ├── osm.ts            # Store gestion OSM (inventaire, catalogue, aperçu carte)
│   │   ├── weather.ts        # Store Météo (groupes, cache par date, profils, source active)
│   │   └── ui.ts             # Store des notifications (snackbar)
│   ├── algorithms/           # Logique métier isolée, sans dépendance UI
│   │   ├── keyframeGenerator.ts  # Génération + interpolation des keyframes caméra
│   │   └── segmentBounds.ts      # Bornes de segment le long d'une trace (accrochage point / sur trace, km)
│   ├── utils/
│   │   ├── format.ts         # Helpers de formatage (distance, élévation, durée, tailles, dates)
│   │   ├── geo.ts            # Utilitaires géographiques (Haversine, tri par distance)
│   │   ├── auditRanges.ts    # Domaine des plages de correction (voisines, écart minimal)
│   │   ├── mapPins.ts        # Pins de borne (vert début / rouge fin) partagés par les cartes
│   │   ├── mapStyles.ts      # Catalogue des styles de carte (identifiant → URL Mapbox)
│   │   ├── mapTheme.ts       # Charte des cartes : palette, sélection, cadrage 80 %, relief 3D
│   │   ├── altitudeProfile.ts # Profils d'altitude bruts/lissés des sparklines
│   │   ├── auditEdit.ts      # Charges utiles de l'éditeur de trace (déports, portion)
│   │   ├── editionProgress.ts # Taux de segments verrouillés des keyframes (max 16:9 / 4:3)
│   │   ├── altimetrieCategories.ts # Catégories et couleurs de pente
│   │   ├── altimetrieClimbs.ts     # Contraintes de bornes, pentes minimales, projections
│   │   ├── altimetrieDiagnostics.ts # Diagnostic de cohérence des paramètres
│   │   ├── altimetrieTunnels.ts     # Contraintes, groupes et libellés des tunnels
│   │   ├── altimetrieMapPick.ts     # Sélection d'un passage proche sur la carte
│   │   ├── weatherChart.ts   # Helpers purs des courbes et axes météo
│   │   ├── weatherCodes.ts   # Libellé et icône des codes météo Open-Meteo
│   │   ├── weatherDates.ts   # Dates locales et libellés météo
│   │   ├── weatherFreshness.ts # Fraîcheur des prévisions et couleur associée
│   │   ├── weatherTrace.ts   # Coloration de la trace par vent et gradient Mapbox
│   │   └── osmFiles.ts       # États, libellés et infobulle de l'icône OSM
│   ├── plugins/
│   │   └── vuetify.ts        # Configuration Vuetify
│   ├── views/                # Pages de l'application
│   │   ├── Accueil.vue       # Fenêtre principale avec comm. inter-fenêtres
│   │   ├── ScreenBis.vue     # Fenêtre secondaire
│   │   ├── EditionCamera.vue # Édition caméra (carte satellite+terrain, cadre ViewPort)
│   │   ├── Audit.vue         # Audit GPX (carte, panneau des anomalies, panneau d'action)
│   │   ├── Multiride.vue     # Passages multiples (carte, panneau des segments, validation)
│   │   ├── Altimetrie.vue    # Altimétrie (liste des montées, carte 3D, widget de profil)
│   │   ├── Weather.vue       # Météo (groupes, courbes, carte colorée, récupération par date)
│   │   └── Visualisation.vue # Page visualisation
│   ├── components/           # Composants réutilisables
│   │   ├── ProfileSparkline.vue # Mini-profil altimétrique partagé (Multiride, Audit)
│   │   ├── map/              # Composants partagés par les cartes d'analyse
│   │   │   └── MapStyleWidget.vue # Style de carte, relief 3D, coloration des pentes
│   │   ├── Accueil/          # Composants de la page d'accueil (dont CircuitAltitudeProfile.vue)
│   │   ├── Edition/          # Composants de la vue d'édition caméra (carte, toolbar, cadre, lecture, HUD télémétrie/distance, graphe)
│   │   ├── Audit/            # Composants de la vue d'audit (toolbar, carte, anomalies, action, éditeur de trace, dialogues)
│   │   ├── Multiride/        # Composants de la vue des passages multiples (toolbar, carte, segments, fenêtre d'action, synthèse, dialogues)
│   │   ├── Altimetrie/       # Composants de la vue altimétrie (toolbar, panneau, cartes de montée, carte 3D, widget de profil, dialogues)
│   │   ├── Weather/          # Composants météo (toolbar, groupes, courbes, popup, carte, dialogues)
│   │   ├── Osm/              # Fenêtre de gestion OSM (fichiers, régions, drapeaux, suppression)
│   │   ├── Tailscale/        # Modales du pilotage Tailscale (lancement, arrêt à la sortie)
│   │   └── parameters/       # Composants d'édition des paramètres
│   ├── assets/               # Images, styles
│   ├── App.vue              # Layout racine (détection multi-fenêtres)
│   └── main.ts              # Point d'entrée
│
├── src-tauri/                # Code Rust (Tauri 2.x)
│   ├── src/
│   │   ├── lib.rs            # Point d'entrée, orchestration, run()
│   │   ├── display.rs        # Détection écrans (MonitorInfo, get_displays)
│   │   ├── gestionMode.rs   # Gestion modes d'exécution (CRUD, .env)
│   │   ├── settings.rs       # Paramètres de configuration (TOML, secrets)
│   │   ├── import_gpx.rs     # Import de fichiers GPX (parsing, stats, registre)
│   │   ├── gpx_audit/        # Module Audit GPX (détecteurs AR/RP, corrections, export, archive, commandes)
│   │   ├── gpx_multiride/    # Module Multiride (portions répétées, ajustements, fichier de description)
│   │   ├── gpx_communes/     # Module Communes (détection hermes, lissage client, fichier de description)
│   │   ├── gpx_altimetrie/   # Module Altimétrie (profil, segments de pente, montées)
│   │   ├── gpx_tunnels/      # Module Tunnels (détection hermes, moteur PBF local dormant, portails, lissage d'altitude)
│   │   ├── osm/              # Gestion partagée des données OSM (inventaire, dates, catalogue)
│   │   ├── weather/          # Module Météo (cache par date, groupes, profils, Open-Meteo, altimétrie)
│   │   ├── tailscale/        # Pilotage du client Tailscale (statut, up, down)
│   │   ├── trace_info.rs     # Synthèse en lecture seule pour le volet Info d'un circuit
│   │   └── main.rs           # Auto-généré (délègue à lib.rs)
│   ├── capabilities/
│   │   └── default.json      # Permissions fenêtres (main, screen-bis)
│   ├── settings.default.toml # Paramètres par défaut (embarqué)
│   ├── icons/                # Icônes application
│   ├── Cargo.toml            # Dépendances Rust
│   └── tauri.conf.json       # Config Tauri (windows, build, security)
│
├── docs/                     # Documentation
│   ├── CONTEXT.md           # Ce fichier
│   ├── ARCHITECTURE.md       # Architecture détaillée
│   ├── EXTENDING.md         # Guide d'extension
│   ├── SPEC_IMPORT_GPX.md   # Spécification module import GPX
│   ├── SPEC_AFFICHAGE_TRACES.md # Spécification favoris & affichage carte (à implémenter)
│   └── …
│
├── Configuration
│   ├── vite.config.ts       # Configuration Vite (allowedHosts)
│   ├── tsconfig.json        # Configuration TypeScript
│   ├── package.json         # Dépendances npm
│   ├── .gitignore
│   └── .env.example
│
└── Documentation utilisateur
    ├── README.md
    └── QUICKSTART.md
```

## Conventions de code

### Vue/TypeScript

1. **Composition API uniquement** avec `<script setup lang="ts">`
2. **Imports explicites** : toujours importer ce qui est utilisé
3. **Typage fort** : utiliser TypeScript partout
4. **Pas de Options API** : tout en Composition API

### Stores Pinia

- **Setup Stores pattern** (fonction avec `ref` et `computed`)
- Pas de syntaxe `defineStore({ state, actions, getters })`
- Un store = un fichier dans `src/stores/`

Exemple :
```typescript
export const useMyStore = defineStore('mystore', () => {
  const data = ref<string>('')
  const computed = computed(() => data.value.toUpperCase())

  function action() {
    data.value = 'new value'
  }

  return { data, computed, action }
})
```

### Composants Vue

- **Single File Components** (.vue)
- Template, script, style dans cet ordre
- Pas de scoped styles sauf cas particulier (Vuetify gère les styles)

Exemple :
```vue
<template>
  <v-card>
    <v-card-title>{{ title }}</v-card-title>
  </v-card>
</template>

<script setup lang="ts">
import { ref } from 'vue'

const title = ref('Mon titre')
</script>

<style>
/* Styles globaux si nécessaire */
</style>
```

### Vuetify

- **Auto-import activé** via vite-plugin-vuetify
- Pas besoin d'importer les composants `v-*`
- Utiliser la syntaxe v3 (pas de `v-slot:prepend` mais `<template v-slot:prepend>`)
- Icônes MDI : `mdi-icon-name`

### Router

- **Routes déclarées dans** `src/router/index.ts`
- Lazy loading pour les routes non critiques : `component: () => import('../views/Page.vue')`
- Navigation avec `useRouter()` et `router.push()`

## Patterns et bonnes pratiques

### 1. Séparation des responsabilités

- **Views** : Pages complètes avec layout
- **Components** : Composants réutilisables sans logique métier
- **Stores** : Logique métier et état partagé
- **Router** : Configuration des routes uniquement

### 2. Gestion d'état

- État local : `ref()` dans le composant
- État partagé : Store Pinia
- Props pour la communication parent → enfant
- Emits pour enfant → parent

### 3. Styling

- Utiliser les composants Vuetify autant que possible
- Pas de CSS custom sauf nécessaire
- Classes utilitaires Vuetify pour spacing : `ma-4`, `pa-2`, etc.

### 4. Communication Tauri

**Invoquer une commande Rust** :
```typescript
import { invoke } from '@tauri-apps/api/core'

// Appeler get_displays pour détecter les écrans
const displays = await invoke<MonitorInfo[]>('get_displays')

// Appeler open_second_window pour ouvrir ScreenBis
await invoke('open_second_window')
```

**Commandes disponibles** (voir [COMMANDS.md](./COMMANDS.md) pour la référence complète avec signatures) :

**Application & affichage** :
- `exit_app()` : Quitte proprement l'application depuis le backend Rust
- `get_displays()` : Retourne la liste des écrans (MonitorInfo[])
- `open_second_window()` : Ouvre la fenêtre ScreenBis sur l'écran secondaire
- `close_second_window()` : Ferme la fenêtre ScreenBis

**Modes d'exécution** :
- `get_execution_env()` : Retourne les infos d'environnement (is_dev, active_mode_dev, active_mode_prod)
- `get_modes()` : Retourne la liste des modes d'exécution (ModeInfo[])
- `create_mode(nom, descrition)` : Crée un nouveau mode d'exécution
- `update_mode(old_nom, new_nom, descrition)` : Modifie un mode existant
- `delete_mode(nom)` : Supprime un mode d'exécution
- `select_mode(nom)` : Change le mode actif (redémarre l'app)

**Paramètres** :
- `get_settings()` : Retourne les paramètres fusionnés (défaut + surcharges, secrets masqués)
- `get_settings_meta()` : Retourne l'organisation du drawer (table `[_meta]` : vues, groupes système, actions, handlers, libellés/icônes)
- `update_setting(path, value)` : Met à jour un paramètre (chiffre les secrets)
- `reset_setting(path)` : Rétablit un paramètre à sa valeur par défaut
- `get_setting_value(path)` : Retourne la valeur effective d'un paramètre (déchiffrée pour les secrets)

**Traces GPX** :
- `import_gpx_file()` : Importe un fichier GPX via le sélecteur natif (retourne TraceMetadata)
- `get_traces()` : Retourne la liste des traces importées pour le mode actif
- `delete_trace(traceId)` : Supprime une trace (fichier GPX + entrée du registre)
- `update_trace(traceId, favorite?, isDisplayed?)` : Met à jour partiellement une trace (PATCH)
- `get_trace_geometry(traceId)` : Retourne la géométrie GeoJSON d'une trace (cache, ou régénéré depuis le GPX)
- `get_trace_points(traceId)` : Retourne les points d'une trace avec altitude et distance cumulée 3D (re-parse le GPX)
- `save_keyframes(traceId, keyframesJson)` : Sauvegarde un jeu de keyframes dans `keyframes/{trace_id}.json` (écriture atomique)
- `get_keyframes(traceId)` : Charge les keyframes persistés d'une trace (`null` si absent)
- `delete_keyframes(traceId)` : Supprime le fichier keyframes d'une trace (tolérant si absent)
- `get_trace_info(traceId)` : Synthèse **en lecture seule** pour le volet Info d'un circuit — compteurs d'AR et de **rond-points** traités / non traités, segments de passages multiples traités / non traités, montées (total et fusionnées) avec l'état de validation de l'altimétrie, profil d'altitude sous-échantillonné et nombre de communes distinctes, avec la date du dernier traitement de chaque artefact.

**Audit GPX** (détection AR + RP, corrections, réécriture GPX ; l'état de travail est **archivé** dans `traces/{trace_id}/audit.json`) :
- `audit_run_detection(traceId, params)` : Charge le GPX, consolide, détecte les **aller-retours** (AR) et les **boucles giratoires** (RP), retourne la trace de travail + les findings + la distance totale
- `audit_map_overlay(points, findings, closeM)` : Éléments de rendu (ancres de routage RP, étiquettes des points)
- `audit_delete_preview(points, finding, start, end, closeM)` : Aperçu prospectif d'une suppression (sans effet sur la trace de travail)
- `audit_routes_identical(car, carDistance, bike, bikeDistance)` : Test d'identité des deux tracés OpenRouteService (2 %, Hausdorff ≤ 15 m)
- `audit_apply_delete(traceId, points, findings, findingId, ds, de, nextPointId)` : Applique la suppression, resynchronise les index, absorbe les faux positifs imbriqués
- `audit_apply_route(traceId, points, findings, findingId, start, end, coords, profile, nextPointId)` : Remplace le segment par le tracé ORS (profil `car` / `bike`)
- `audit_mark_fp(findings, findingId)` / `audit_unmark_fp(findings, findingId)` : Marque / démarque un faux positif
- `audit_undo_correction(traceId, points, findings, findingId)` : Annule la correction d'une anomalie
- `audit_validate(traceId, points, findings)` : **Point de non-retour** — refuse tant qu'un finding est `pending`, réécrit le GPX (backup `{filename}.gpx.orig` une seule fois), régénère geojson/stats/hash et pose `audit_status = "clean"` **et** `audit_archived = true`
- `audit_save_state(traceId, params, totalDistanceM, points, findings, validated)` : Écrit l'**archive d'audit** (`traces/{trace_id}/audit.json`, écriture atomique) et retourne son horodatage — après la détection puis après **chaque** traitement, jamais depuis les aperçus
- `audit_load_archive(traceId)` : Relit l'archive d'une trace (`null` si absente ou inexploitable) — reprise d'une session interrompue, consultation d'un audit appliqué

**Passages multiples (module Multiride ; l'état est écrit dans `traces/{trace_id}/multiride.json`, le statut dans le registre)** :
- `multiride_detect(traceId, params)` : Relit le GPX, rééchantillonne, apparie, assemble et qualifie les portions répétées ; écrit la description et pose `multiride_status` (`none` / `pending`)
- `multiride_load(traceId)` : Relit la description d'une trace (`null` si absente ou inexploitable)
- `multiride_validate_segment(traceId, archive, segment)` : Approuve un segment dans son état courant — un vrai passage multiple, rien à changer — et réécrit la description (refusé sur un segment écarté)
- `multiride_set_passage_bounds(traceId, archive, segment, passage, startPoint, endPoint)` : Déplace les bornes d'**un** emprunt, accrochées à des numéros de points du GPX ; les kilomètres et coordonnées sont recalculés depuis la trace, les bornes d'avant enregistrées (`bornes_avant`) ; refusé sur un segment approuvé ou écarté
- `multiride_merge_segment(traceId, archive, segment)` : Fusionne un segment avec le précédent (même sens, écart ≤ 1 km), enregistre les emprunts d'avant (`avant_fusion`) et réécrit la description (refusé si un des deux camps est écarté)
- `multiride_toggle_fp(traceId, archive, segment)` : Marque ou démarque un segment en faux positif (refusé sur un segment fusionné)
- `multiride_undo_segment(traceId, archive, segment)` : Annule un geste — retire le verdict, rétablit les bornes d'avant édition, ou réinstalle les emprunts d'avant une fusion — et réécrit la description
- `multiride_reset(traceId, archive)` : Rejoue la détection avec les paramètres enregistrés ; **sans bouton dans la vue** (elle reste au catalogue comme recours, notamment pour une fusion enregistrée avant le champ d'annulation)
- `multiride_validate(traceId, archive)` : **Point de sortie** — marque l'état validé et lève la barrière de l'édition caméra

À l'exception de `multiride_load`, toutes réécrivent la description ; les commandes de geste — approbation, édition des bornes, fusion, faux positif, annulation, réinitialisation — **reposent aussi le statut** du registre, un geste invalidant la validation de la détection.

### 5. Communication inter-fenêtres

Les fenêtres communiquent via les événements Tauri :

```typescript
import { emit, listen } from '@tauri-apps/api/event'

// Fenêtre Accueil : Envoyer un nombre aléatoire à ScreenBis
const value = Math.floor(Math.random() * 100) + 1
await emit('accueil-to-screenbis', value)

// Fenêtre ScreenBis : Écouter les événements d'Accueil
const unlisten = await listen<number>('accueil-to-screenbis', (event) => {
  receivedValue.value = event.payload
})
```

**Synchronisation du thème** :
- Accueil émet 'theme-changed' avec isDarkMode.value
- Toutes les fenêtres écoutent et mettent à jour leur appStore.isDarkMode
- Le thème Vuetify se met à jour automatiquement via :theme="appStore.theme"

## Scripts d'installation

### Workflow d'installation

```
setup.sh
  ↓
  ├─→ check-requirements.sh    (Vérifie Node, Rust, etc.)
  ├─→ install-dependencies.sh  (npm install + packages)
  ├─→ create-structure.sh      (Crée dossiers + fichiers)
  └─→ configure-app.sh         (Configure Vite + TS)
```

### Modifications des scripts

Si vous modifiez les scripts :
1. **check-requirements.sh** : Ajouter de nouveaux prérequis
2. **install-dependencies.sh** : Ajouter de nouvelles dépendances npm
3. **create-structure.sh** : Modifier la structure ou les fichiers générés
4. **configure-app.sh** : Changer les configs Vite/TypeScript

⚠️ **Important** : Maintenir la compatibilité macOS/Windows (bash + PowerShell)

## Application VisuGPS2

### Pages
- **Accueil** (`/`) : Fenêtre principale — drawer gauche (liste circuits triée par distance au centre de la carte ; chaque carte affiche la distance et le **D+ lissé** de l'analyse altimétrique quand elle existe — aucun D+ sinon, les stats brutes d'import n'étant jamais affichées ; **icône Éditer colorée selon l'avancement de l'édition pour le viewport paramétré** — forcée visible quand l'édition est incomplète, masquée uniquement si complète (verte) et non survolée, visible au survol quelle que soit la couleur), carte Mapbox (clusters de points de départ, popups ; **centrage/zoom mémorisés** dans les paramètres cachés `Carte.Vue.*` et restitués au lancement / au retour sur la vue), drawer droit (paramètres) ; **volet Info d'un circuit** (icône Info de sa carte) : date d'import, source, lien, puis synthèse lue par `get_trace_info` — AR et **rond-points** traités / non traités (icônes et libellés colorés selon l'avancement, compteurs verts / rouges), passages multiples traités / non traités (icône et libellé de la couleur de l'icône de la carte ; ligne absente sans description de détection), montées (**total global et nombre de fusionnées**, **ligne entièrement jaune** tant que l'analyse n'est pas validée, icône `mdi-terrain` jaune / verte / blanche) avec « Attente de validation » ou la date de traitement, profil d'altitude **seulement si des montées existent**, puis nombre de communes distinctes (icône `mdi-city`), le bloc d'audit étant **omis** pour une trace propre sans archive —, l'identifiant de la trace n'apparaissant qu'en **mode debug**, avec une icône de copie. La toolbar porte aussi l'**icône de gestion des données OSM** : `mdi-usb` rouge si le support est absent ou non configuré, sinon `mdi-map-legend` vert/jaune/orange selon la fraîcheur des PBF. Elle ouvre une **fenêtre à deux zones** — fichiers présents (date de génération lue dans l'en-tête PBF, renouvellement, suppression) et téléchargement/renouvellement d'une région par arborescence Continent / pays / région. La fenêtre est translucide à 50 % et la carte affiche les régions présentes colorées à 50 % ainsi que la région sélectionnée en bleu. Avec une trace **alternative publiée**, l'icône d'accès Audit prend `mdi-source-branch` (mêmes couleurs et navigation), le bouton Éditer ne propose plus de choix : il ouvre la source dont l'édition caméra reste à faire — la principale tant qu'elle n'est pas complète (100 % des segments verrouillés pour le viewport paramétré), sinon l'alternative publiée tant qu'elle reste incomplète, la principale quand les deux sont complètes (barrières Audit / Multiride de la source visée inchangées) —, et le volet Info ajoute une ligne **« Trace alternative »** (icône bleu ciel, distance et D+ lissé, « D+ — » tant que l'altimétrie alternative manque).
- **Météo** (`/weather`) : préparation météo d'une trace — groupe actif, date, conditions sur le parcours, coloration de la trace par le vent, mini-widgets et courbes. Le détail technique figure dans [ARCHITECTURE.md](./ARCHITECTURE.md), section « Météo ».
- **ScreenBis** (`/screen-bis`) : Fenêtre secondaire pour le dual-screen
- **Visualisation** (`/visualisation`) : Stub (toolbar Home uniquement, vue réservée à la visualisation 3D)
- **Audit** (`/audit`) : Audit d'une trace GPX. Le module détecte deux familles d'anomalies — **aller-retours ponctuels** (AR : rebonds, aiguilles de traceur) et **boucles de giratoire** (RP : 270°, 360° et plus) — et propose des corrections : **suppression de points**, **routage OpenRouteService** (profils voiture et vélo, deux clés en bascule automatique sur quota épuisé), **faux positif**. Chaque correction est **annulable par anomalie**. Le module **remplace** l'ancien pipeline de nettoyage en 3 étapes. Carte Mapbox GL dédiée (3ᵉ instance), panneau des anomalies et panneau d'action, dialogues (`ConfirmExitDialog`, `ConfirmApplyDialog`, `UnlockEditionDialog`, `SaveProposalDialog`). **Panneau de routage automatique** : dès qu'une anomalie `pending` est sélectionnée, le panneau s'ouvre sur le **routage** — les deux **poignées** vert (début) et rouge (fin), pins partagés des trois cartes, sont posées et la requête OpenRouteService part ; elle est relancée dès qu'une ancre est déplacée sur un nouveau point (anti-rebond 300 ms, requête en vol remplacée en silence). Des tracés **identiques** sont dessinés en **violet** à la largeur de la trace sur un liseré blanc, avec le bouton « Appliquer le routage » ; **différents**, la **voiture** (violet clair, plus large) passe **sous** le **vélo** (violet foncé), le profil coché portant le liseré blanc, avec les radios et « Appliquer ». Un séparateur ferme la section avec Faux positif, Suppression de points et Fermer. Les poignées s'accrochent aux **points de la trace** et peuvent **déborder l'emprise détectée** jusqu'aux anomalies voisines ; celles de la **suppression** apparaissent à l'ouverture de sa vue. La liste des anomalies est une suite de cartes encadrées (liseré clair, violet à la sélection) portant, sous le résumé, le **profil altimétrique brut** de la trace avec la plage de l'anomalie dans sa couleur d'état. La **suppression conserve les deux curseurs** : seuls les points strictement entre eux disparaissent, l'aperçu montre les conservés en bleu, la partie supprimée en gris et un vecteur jaune de bout en bout. **Éditeur de trace** : trois boutons en pied de liste — « Déporter le Départ » (vert, icône `mdi-ray-start-arrow`), « Déporter l'Arrivée » (rouge, `mdi-ray-end-arrow`) et « Modifier une portion » (vert clair, `mdi-ray-start-vertex-end`) ; chaque déport n'existe qu'une fois (son bouton disparaît après application et revient si la modification est supprimée). Un déport part d'un point de reprise/sortie accroché à la trace — si plusieurs passages sont proches, des étiquettes numérotées permettent de choisir le bon point —, puis de points de passage libres, aimantés au réseau ORS avant le routage (service snap de hermes, repli HeiGIT sur les extrémités de l'itinéraire) ; la carte se cadre sur l'extrémité à environ **2 km**. Une portion pose son début, accepte des **points intermédiaires** libres, puis se referme sur un point de la trace. Chaque segment est routé (Voiture/Vélo) ou manuel et conserve l'**altitude ORS**. Après coup, un clic sur un segment ouvre le menu Voiture/Vélo/Manuel et cadre le segment à 80 % ; un segment manuel expose un **point médian déplaçable** par sous-segment (dépôt = nouveau sommet, subdivision récursive) et des **sommets déplaçables** pour corriger un dépôt imprécis. La liste présente les modifications comme des cartes compactes (icône, nombre de segments, profil brut, Départ/Arrivée + longueur), triées départ, portions, arrivée par kilomètre ; la corbeille supprime une modification — sur une alternative publiée, retirer sa dernière modification ouvre la confirmation de suppression du GPX alternatif et de ses analyses. Sur la carte, les segments s'empilent **départ (le plus large) < portions < arrivée**, et les extrémités portent des pins vert/rouge (vert et rouge foncés — darken-3 — quand elles sont déportées). Les déports et reroutages ont leurs **compteurs dédiés** dans le volet Info du circuit (hors AR/RP).
Les refus bloquants — anomalie imbriquée encore à traiter, portion recouvrant une anomalie, échec d'application d'une correction ou d'une édition — s'affichent dans une **fenêtre modale** ; l'anomalie bloquante y est désignée par son **kilomètre de début** (celui des cartes de la liste), jamais par son identifiant interne. Le panneau d'action ne porte plus de curseurs : les bornes se règlent par les poignées de la carte. Le bouton **« Appliquer »** est **strict** (actif seulement quand plus aucune anomalie n'est `pending`), **laisse la vue ouverte** — les déports et portions restent possibles, puis une nouvelle application — et n'est **pas annulable** : il réécrit le GPX (backup `{filename}.gpx.orig` posé une seule fois), régénère geojson/stats/hash et pose `audit_status = "clean"` **et** `audit_archived = true`. **L'état de travail est archivé sur disque** (`traces/{trace_id}/audit.json`, écrit **dès l'import d'une trace à auditer** avec le résultat de la détection, puis après **chaque** traitement) : la vue s'ouvre donc en **détection** (archive absente, cas résiduel), en **reprise** (session interrompue d'une trace `needs_review`), en **consultation** — une trace déjà auditée rouvre ses anomalies et leurs corrections — ou en **modification de la source** (trace propre sans archive : la trace est chargée depuis le GPX, sans anomalie, et l'éditeur de déport/portion est seul disponible, sous le même verrou). La consultation n'est **verrouillée** que si l'édition caméra dépasse le seuil paramétrable `Audit.Application.seuilVerrouEdition` (20 % par défaut ; taux = maximum des ratios 16:9 et 4:3 des segments verrouillés) : les trois boutons de l'éditeur de trace cèdent alors la place à **« Déverrouiller »**, dont le dialogue rappelle le x % réalisé et la perte des keyframes à la réécriture ; confirmer rend la session entièrement modifiable sans supprimer les keyframes, que l'application du GPX supprime ensuite. Sous le seuil, l'audit appliqué reste modifiable sans avertissement. Dès que la dernière anomalie est traitée, un dialogue propose la sauvegarde (**Plus tard** / **Appliquer**) ; une reprise d'archive portant du travail non appliqué (session traitée, audit déverrouillé modifié) la propose aussi à l'ouverture, et toute modification d'un audit déjà appliqué (déport, portion, correction) la repropose. La barre d'outils ne porte plus ni l'application ni le compteur de progression. À la sortie, le store est réinitialisé et la **cohérence disque est appliquée automatiquement** : le GPX est réécrit dès qu'un travail est applicable (déports, portions, anomalies traitées — y compris une modification *appliquée puis supprimée*), un dialogue n'avertissant que si l'édition 3D serait perdue ; des anomalies non traitées sur une trace déjà validée ouvrent une confirmation de **retour à auditer** (`audit_revert` : statut `needs_review`, communes, altimétrie et tunnels invalidés, keyframes conservés), tandis qu'une trace non validée sort en laissant son archive de reprise ; une session propre sans travail laisse la trace d'origine et supprime son archive de travail, et une mutation annulée sur un audit appliqué restaure l'archive en `validated = true`. **Trace alternative** : sur une trace propre, deux onglets en tête de colonne — **Principale / Alternative** — choisissent la source éditée (ils remplacent l'ancien bouton « Créer une trace alternative »). Le mode alternative met la session principale de côté et édite une trace dérivée persistée dans `traces/{trace_id}/alternative/` (état `alternative.json`, même machinerie d'édition que l'audit). La carte superpose la trace **principale en bleu** et, en **bleu ciel**, uniquement les **portions** modifiées de l'alternative ; les déports affichent leur nouveau tracé en **vert clair** (départ) et **rouge clair** (arrivée), et les pins des extrémités alternatives prennent ces teintes claires. La carte de tête de liste résume distance et D+ estimé ; son unique bouton, **Créer/Recréer le GPX** (vert dès que des modifications restent à publier), publie l'alternative (GPX, GeoJSON, hash, altimétrie et multiride régénérés ; communes et tunnels demandés ensuite par les files) et supprime analyses et keyframes alternatifs. À sa gauche s'affiche en rouge « Modifications non publiées » ou, une fois à jour, la date de publication en vert sur deux lignes (« GPX publié le : » puis la date). Quitter la vue avec des modifications non publiées ouvre une modale (**Rester** / **Quitter sans publier**) : l'état alternatif reste persisté, mais le GPX et ses analyses restent à la dernière publication. Une republication invalide donc l'édition caméra et les validations de l'alternative. La réécriture du GPX principal (`audit_validate`) ou le retour à auditer (`audit_revert`) supprime l'alternative et sa méta ; supprimer la trace principale supprime le dossier, donc l'alternative. Le `traceId` circule par la **query** de la route (`/audit?traceId=…`). Accessible depuis le bouton Éditer d'un circuit « À auditer » (icône `mdi-map-marker-path` orange), depuis l'icône `mdi-map-marker-path` de la seconde rangée d'un circuit **propre** — **verte** « Voir les anomalies de la source » quand un audit est archivé, **bleue** « Modifier la source » sinon —, visible au survol uniquement, et via le garde-fou d'`EditionCamera`. Une trace non « clean » ne peut pas entrer en édition caméra.
- **Multiride** (`/multiride`) : vue des **passages multiples** — portions de trace parcourues plusieurs fois (aller-retour sur un tronçon, reconnaissance repassant sur une section, boucle locale). Détection automatique à l'import d'une trace sans anomalie et après l'application d'un audit ; **restitution** par une carte Mapbox dédiée (4ᵉ instance : trace de fond **indigo**, emprunts **teal** sans liseré — la référence la plus épaisse, sous les autres — jamais plus larges que la trace ; segment suivi aux couleurs de son édition (référence verte, aller jaune, retour rouge) avec liseré blanc **seulement pendant l'édition des bornes** ; bornes de la trace, popups au clic, cadrage du segment sélectionné) et un panneau latéral (un bloc par segment — carte encadrée, liseré clair et violet à la sélection, en-tête portant la longueur et le début de l'emprunt de **référence**, indicateur vert de verdict (approuvé ou écarté) et icône de fusion alignés à droite, **profil altimétrique lissé** d'`altimetrie.json` avec une bande par emprunt dans sa couleur de sens, emprunts (référence, retours, allers) dont le libellé de sens est en couleur vive et les mesures — début et longueur — en blanc à la typographie des cartes d'audit —, fermé par la **synthèse**, repliée : segments, emprunts, faux positifs, approuvés, fusions, km répétés, paramètres actifs un par ligne). **Gestes par segment**, dans la **fenêtre d'action** ouverte par le clic sur la ligne ou sur un emprunt de la carte (même mécanisme que l'audit, `MultirideActionPanel`) : à la sélection d'un segment **sans verdict**, elle ouvre la **fenêtre unique** sur l'emprunt de **référence** — emprunts teintés par sens (référence verdâtre, retour rougeâtre, aller jaunâtre), l'emprunt sélectionné prenant sa couleur plus soutenue et un liseré pur — et son pied réunit **Valider / Annuler la validation**, **Fusionner / Annuler la fusion** (le second sous le premier), **Faux positif / Annuler le faux positif**, **Annuler l'édition des bornes** quand elle est le prochain geste, et **Fermer** ; le texte des poignées reprend celui de l'audit (« Déplacez les poignées verte (début) et rouge (fin) : l'itinéraire est recalculé automatiquement. ») ; **approuver** — un vrai passage multiple, rien à changer —, **modifier les bornes** d'un emprunt — deux poignées draggables (les pins vert/rouge partagés des cartes) s'accrochent aux points de la trace sur la carte, avec brouillon en direct et enregistrement au relâchement ; refusé tant que le segment est approuvé —, **fusionner** avec le précédent (même sens, écart ≤ 1 km ; refusé si un des deux camps est écarté), **faux positif** (segment estompé sur la carte ; la liste n'affiche que l'indicateur vert), **annuler** le geste en cours. Un segment **approuvé ou écarté** garde la même fenêtre, sa liste consultable et ses bornes figées. Deux ordres de gestes, et deux règles : un **verdict** (approuvé, écarté) porte sur le segment dans son état courant et les deux s'excluent ; une **réorganisation** — fusion, édition des bornes — ne juge pas la détection : le segment fusionné, neuf, s'approuve comme un autre et perd les approbations de ses deux camps ; l'édition des bornes est refusée sur un segment approuvé ou écarté, et l'annulation retire le verdict, puis les bornes, puis la fusion. **Chaque verdict est écrit immédiatement** et **valide automatiquement la détection dès que tous les segments sont jugés** (fichier et registre) : la barrière de l'édition caméra s'ouvre sans aucune sauvegarde globale. Un geste qui retire un verdict repose « à valider » et referme la barrière. La barre ne porte ni compteur d'avancement ni bouton de validation : les verdicts se lisent sur les cartes (check vert). Aucune modale n'est plus ouverte à l'achèvement ni à la sortie : quitter la vue ou basculer de source ne perd rien, tout est déjà écrit. Les quatre paramètres `Multiride.Detection.*` (tolérance, longueur min, pas d'échantillonnage, fusion des références) sont réglables dans le drawer ; **enregistrer un paramètre rejoue la détection** — la relance est automatique, sans bouton — et les paramètres sont inaccessibles tant qu'un geste change le résultat ou qu'une analyse est en cours. Accessible depuis l'icône `mdi-repeat` de la carte d'un circuit — **orange foncé** tant que des segments de la principale restent à examiner, **orange clair** quand seule l'alternative en a encore, **verte** quand les deux sont complètes — et via le garde-fou d'`EditionCamera`. La trace est désignée par la **query** de la route (`/multiride?traceId=…`).
- **Altimétrie** (`/altimetrie`) : analyse altimétrique d'une trace **propre** (`audit_status = "clean"`), accessible via l'icône `mdi-terrain` de son circuit — **indépendamment de Multiride**. Le fichier `traces/{trace_id}/altimetrie.json` est généré automatiquement après un import propre ou une validation d'audit, et relancé à l'ouverture s'il manque. La vue superpose une **carte Mapbox 3D** (5ᵉ instance, relief `terrain-rgb`, pitch 60) où la trace est colorée par **catégories de pente** (8 catégories, `dh3`…`up4`) sur la géométrie d'origine de `trace.geojson`, ou d'un aplat indigo si `colorerPentes` est coupé ; les montées non sélectionnées sont en teal, la montée sélectionnée reprend ses pentes à la largeur de la trace sur un liseré blanc (violet en mode uni), les tunnels sont en teal et le tunnel sélectionné en violet sur liseré blanc ; deux **repères départ/arrivée** (pins vert/rouge) marquent les extrémités de la trace ; et un **widget de profil** flottant : colonne d'altitudes fixe (clic = échelle Y 10/5/2,5 m/px), bande des distances fixe (clic = échelle X 50/12,5 m/px), profil défilant, triangles vallée/sommet déplaçables, barres de montée, création manuelle en deux clics, tooltip au clic (distance, pente et altitude du segment minimal, 5 s). Le panneau gauche liste les montées (cartes encadrées, liseré clair et violet à la sélection ; mini-profil, vallée, longueur, D+, pente moyenne et **pente maximale** calculée sur une fenêtre glissante de 50 m) et permet créer, supprimer, séparer et fusionner. Deux fusions distinctes y sont signalées par la couleur : **orange** pour la fusion — avec la montée **précédente** quand l'écart descend sous `Altimetrie.Detection.ecartFusion` (250 m par défaut), ou refusion des sous-montées d'un groupe — et **vert** pour l'appartenance à un groupe séparé. La fusion conserve les sous-montées (`mergedParts`) et reste séparable ; elle est refusée sur une montée héritée de la principale et autorisée sur une montée validée, le résultat repartant à examiner. La liste défile et révèle automatiquement la montée sélectionnée. **Édition des bornes** : le glissement projette le curseur sur la trace (plus de pas en pixels) ; une montée s'accroche aux **points de la trace** — jamais à la grille altimétrique de 50 m, que le backend ne fait plus qu'utiliser pour les métriques — et un tunnel se place entre deux points, son groupe fusionné s'éditant par son **enveloppe**. Les éditions passent par `altimetrie_preview` (sans écriture) puis `altimetrie_save` (écriture atomique), avec garde de sortie si des modifications ne sont pas enregistrées. Le **dialogue de recalcul** énumère les réglages qui diffèrent du fichier (valeur du fichier → valeur courante), rappelle que montées, segments, pente max et D+ seront recalculés, et un message final donne le **delta de D+**. Le fichier ne conserve qu'un **instantané** des 14 réglages ayant produit l'analyse ; les réglages enregistrés s'appliquent à toute nouvelle génération, et le recalcul est le seul moyen de les appliquer à une analyse existante. **Validation par élément** : chaque montée et chaque tunnel (groupe) porte un marqueur d'examen, basculé depuis sa carte de liste, qui **fige ses bornes** jusqu'à son retrait ; le compteur `x/y` de la barre en donne l'avancement, sans conditionner la validation globale. Chaque bascule de marqueur est **enregistrée immédiatement** (`altimetrie_save_examination` pour les montées, `tunnels_save` pour les tunnels) : une analyse entièrement examinée n'est plus un travail en attente et aucune proposition de sauvegarde ne s'ouvre. À la sortie — ou lors d'une bascule de source —, une **modale** n'apparaît que si des **modifications de géométrie** (bornes, créations, suppressions, fusions, séparations) ne sont pas enregistrées ; elle propose **Sauvegarder et quitter**, **Quitter sans sauvegarder** ou **Rester**. La validation globale reste disponible via le bouton de la barre, mais elle ne conditionne plus l'avancement de l'icône du circuit. La toolbar affiche le statut des paramètres (vert/orange/rouge) et propose « Recalculer » quand les 14 réglages de traitement diffèrent de ceux du fichier. Son bouton de persistance est **« Valider »** tant qu'aucune sauvegarde utilisateur n'a eu lieu — le clic persiste l'analyse et vaut validation —, puis **« Sauvegarder »** (désactivé sans modification) ; une montée modifiée fait basculer « Valider » en « Sauvegarder » avant même la première sauvegarde. Les réglages de visualisation (`Altimetrie.Visualisation` : largeur de la trace, coloration par les pentes, échelle Y du profil forcée entre 0 et 3000 m) s'appliquent en direct à la carte, sans recalcul. Le `traceId` circule par la **query** (`/altimetrie?traceId=…`).
- **EditionCamera** (`/edition-camera`) : Vue d'édition caméra — carte Mapbox satellite + terrain, trace sélectionnée, curseur (CircleLayer WebGL synchronisé terrain, couleur paramétrable), **au lancement la vue reste vierge (carte masquée, spinner centré) jusqu'au chargement complet des tuiles, puis est révélée directement au km 0** (sans vue globale intermédiaire), lecture (keyframes générés par l'algorithme **frustum** (spec §3.3, placement récursif par visibilité + occlusion relief via grille `terrain-rgb` fine + réorientation oblique du cap) ou **simple** (échantillonnage régulier) — **algorithme et gap min gérés dans le panneau Paramètres** (drawer) — cap **lissé** entre les RdV (`lerpAngle`), boucle rAF), **deux fichiers keyframes par trace** (16:9 → `{trace_id}_169.json`, 4:3 → `{trace_id}_43.json`) sélectionnés via le **bouton ViewPort** de la toolbar (flip-flop 16:9 / 4:3 — icône monitor / monitor-small, couleur = avancement du verrouillage : cadre + fichier du ratio choisi, l'autre garanti en arrière-plan), **panneau Paramètres** (bouton `mdi-cog-outline` en **flip-flop** → `SettingsDrawer` limité aux **catégories de la vue** — sections système masquées via `show-system=false` : Génération (algorithme, gap min), Caméra (zoom/pitch/viewport par défaut, durée du déplacement caméra `dureeFlyTo` 100–1000 ms, affichage HUD télémétrie et panneau caps), Lecture (accélération `acceleration` ×1.5–8) et Couleurs (couleur/épaisseur de la trace, curseur) — appliqués en direct au store), contrôle de lecture compact (colonne boutons à droite du graphe : RdV précédent/suivant verts, km0 / Play-Pause / **lecture accélérée** (double chevron, ×`acceleration`) / dernier point ; vitesse 1× ou facteur accéléré paramétrable), **graphe SVG d'avancement** (timeline proportionnelle 3px/100m alignée à droite sur traces courtes, 3 zones RdV/avancement/graduation — **ticks RdV bicolores** : zone supérieure zoom (rouge si ≠ défaut), zone inférieure pitch (orange si ≠ défaut), vert par défaut — curseur étendu dont la couleur suit le paramètre `Edition.Couleurs.curseur`, clic seek + sélection, tooltip survol altitude, auto-scroll), **changements de cap brutaux** (bande colorée entre deux ticks RdV sur la timeline — couleur = sens (teal horaire / deep-purple anti-horaire), **épaisseur** = intensité du taux (2 px sous le seuil, +2 px par bande de 30 °/km), seuil réglable dans le tableau — + **tableau à la demande** cliquable — Départ/Arrivée en jaune sur le segment courant, sens en Δ dist/Δ cap, Taux coloré jaune→rouge par bande), **verrous de segments** (mode **validation** via bouton `mdi-camera-lock` : **clic carte ou touche Entrée** = problème, segments sans clic verrouillés pendant la lecture — trait rouge en haut de la timeline pour les segments non verrouillés, **double-clic** sur un segment pour basculer le verrou, keyframes dont la **caméra** est figée quand le segment **sortant** est validé (le segment précédent n'entre pas en compte ; la suppression reste bloquée si un segment voisin est validé) ; **en mode validation**, le **cadre ViewPort** et le **fond de l'indicateur de distance** prennent la couleur de la source éditée — **vert** pour la trace principale, **violet** pour l'alternative), **Composant B — édition des keyframes** (CameraEditor : switch Cible, sliders Pitch/Zoom customs avec valeurs par défaut issues des paramètres (`pitchDefaut`/`zoomDefaut`), CompassBandeau défilement infini, Undo/Supprimer/Sauvegarder, km0 non supprimable), **raccourcis clavier** (Espace Play/Pause, flèches ←/→ navigation RdV ou pauses selon le mode), HUD télémétrie (caméra + altitude traceur + relation caméra↔curseur, **masqué par défaut** — paramètre `afficherTelemetrie`, **bouton Fermer** valable pour la session, **lignes Zoom/Pitch colorées** — vert au défaut, orange/rouge sinon), **HUD distance** (barre bas, distance parcourue orange / totale), cadre ViewPort au ratio sélectionné (overlay CSS). Un keyframe ajouté est posé sur la **trace réelle** (caméra et traceur) à la distance du curseur, seuls orientation/zoom/pitch étant interpolés. Sur une **alternative**, les keyframes des parties communes avec la principale — hors **zone de raccord** `Edition.Alternative.raccordM` — sont **hérités** (caméra et verrou de validation recopiés), signalés par un **trait cyan** sur la timeline ; les segments de raccord restent propres à l'alternative et à valider, et un double-clic (ou Entrée / clic carte en mode validation) sur un segment hérité ouvre une **confirmation de détachement** (`localOverride`). La toolbar rappelle la **source éditée** (`Trace principale` / `Trace alternative` de part et d'autre du switch, le libellé actif en **vert** pour la principale et en **violet** pour l'alternative ; seul `Trace principale` s'affiche sans GPX alternatif) et porte un **switch** quand un GPX alternatif est publié : la bascule recharge la géométrie et les keyframes de l'autre source sans quitter la vue, sous les mêmes barrières (Audit / Multiride). Déclenchée par le bouton Éditer d'un circuit. **Mode pauses caméra** : bouton `mdi-panorama-outline` de la toolbar (orange quand actif, exclusif du mode validation) ; liseré du ViewPort orange, timeline réduite aux pauses (traits orange, calques keyframes masqués — hors mode pauses, les pauses n'apparaissent pas sur la timeline des keyframes), chevrons de lecture orange et flèches ←/→ de navigation entre pauses. L'éditeur cible la pause sous le curseur (switch Cible, Pitch, Zoom, Cap et **Timer 0–60 s**, 0 = ∞) ; « Ajouter une pause » arrête la lecture, les réglages sont staged puis enregistrés par « Modifier la pause » (orange) ou annulés par « Annuler » (bleu), avant retour à « Supprimer la pause ». Les pauses (`pauses.json`, un fichier par source, indépendant du ratio) sont rejouées avec des transitions douces (`dureeFlyTo`) et une pause de durée 0 suspend la lecture jusqu'à la reprise. **Mode étiquettes** : bouton `mdi-label` de la toolbar (bleu quand actif, exclusif des modes validation et pauses) ; liseré du ViewPort bleu, timeline réduite aux **rectangles des étiquettes** (fond à la couleur de l'étiquette, fenêtre pré/post répartie sur plusieurs pistes, clic = seek, glisser = déplacement de l'ancre ; calques keyframes masqués), chevrons bleus et flèches ←/→ de navigation entre ancres. Un widget dédié, en deux panneaux empilés (sélecteur étroit au-dessus, réglages en dessous), parcourt le **catalogue fusionné** (bundle + dossier utilisateur, sous-dossiers, `*__center.svg` hors `km*`, aperçus à 100 %), pose une étiquette au curseur et règle orientation (Gauche/Centre/Droite), zoom 50–250 % et fenêtre pré/post 0–5000 m (défauts paramétrables, 1000 m par défaut), avec Valider/Annuler explicites ; un double-clic dans le sélecteur remplace le SVG de l'étiquette en cours. Sur la carte, les étiquettes sont des **marqueurs SVG** ancrés à la pointe (offset du PRD, redimensionnement vectoriel), visibles quand la distance courante est dans la fenêtre pré/post (édition comme lecture) ; elles peuvent être déplacées **au-delà de la trace** (glisser en vue 2D, coordonnées `lng`/`lat` enregistrées, timeline inchangée). **Étiquettes automatiques** : trois sets paramétrables `Edition.Etiquettes.{Depart,Distance,Arrivee}` (étiquette choisie dans le catalogue via un navigateur dédié, orientation, zoom, pré/post — le Départ n'a que la post-visualisation, l'Arrivée que la pré-visualisation) génèrent le départ (km 0), l'arrivée et un palier tous les 10 km (le set Distance ne règle que le modèle `km-10`, les autres noms sont déduits). Trois **cases à cocher** au-dessus du bouton d'ajout créent/suppriment ces sets ; leurs étiquettes sont en lecture seule dans le widget et non déplaçables sur la carte, et sont régénérées à chaque changement de paramètre. Persistance `labels.json` par source.

### Fonctionnalités
- Import/suppression/mise à jour de traces GPX (favoris et affichage persistés)
- **Pauses caméra (édition caméra)** : mode dédié posant des arrêts temporisés (0–60 s, 0 = ∞) ou infinis avec un point de vue caméra propre (cible, cap, pitch, zoom) ; édition explicite (Modifier/Annuler), timeline dédiée, navigation par chevrons et flèches, persistance `pauses.json`, relecture avec transitions douces.
- **Étiquettes SVG (édition caméra)** : mode dédié posant des panneaux SVG sur le parcours, visibles de `pre_m` avant à `post_m` après l'ancre (1000 m par défaut, 0–5000 m) ; catalogue fusionné bundle/dossier utilisateur avec navigation par sous-dossiers ; orientation Gauche/Centre/Droite, zoom 50–250 %, position hors trace conservée (`lng`/`lat`) ; édition explicite (Valider/Annuler), timeline dédiée multi-pistes colorée, navigation par chevrons et flèches, persistance `labels.json`. **Étiquettes automatiques** : Départ, Distance (tous les 10 km, modèle `km-10` déduit) et Arrivée, réglées uniquement par `Edition.Etiquettes.{Depart,Distance,Arrivee}` et activées par trois cases à cocher ; lecture seule et non déplaçables.
- **Audit GPX** : détection des **aller-retours ponctuels** (AR) et des **boucles de giratoire** (RP) avec les paramètres `Audit.*` (consolidation, seuils AR/RP). Corrections : **suppression de points**, **routage OpenRouteService** (deux clés chiffrées en bascule), **faux positif** — toutes **annulables par anomalie**. **L'état de travail est archivé sur disque** (`traces/{trace_id}/audit.json`, créé dès l'import d'une trace à auditer avec le résultat de la détection, puis réécrit après chaque traitement) : une session interrompue est **reprise** à la réouverture, et un audit appliqué reste **consultable** depuis la carte du circuit (icône verte « Voir les anomalies de la source » ; **bleue** « Modifier la source » sur une trace propre sans archive) — verrouillé en lecture seule si l'édition caméra dépasse `Audit.Application.seuilVerrouEdition` (20 % par défaut, maximum des ratios 16:9 / 4:3), déverrouillable depuis le pied de la liste, sinon modifiable. Le GPX n'est réécrit qu'au bouton **« Appliquer »** (strict : `pending === 0`, laisse la vue ouverte pour les déports et portions, non annulable), avec backup `{filename}.gpx.orig` posé une seule fois ; la réécriture supprime les keyframes des deux ratios (l'édition 3D est à refaire). Dès que toutes les anomalies sont traitées, un dialogue propose cette sauvegarde. À la **sortie**, la cohérence est appliquée automatiquement : écriture du GPX dès qu'un travail est applicable (modifications supprimées comprises), ou retour à `needs_review` avec invalidation de communes, altimétrie et tunnels si des anomalies restent à traiter sur une trace déjà validée. Une trace non `"clean"` ne peut pas entrer en édition caméra.
- **Trace alternative** : une trace dérivée d'une trace principale `clean`, créée et éditée depuis les onglets **Principale / Alternative** de la vue Audit (déports de départ/arrivée et portions, mêmes opérations que l'audit). Elle vit dans `traces/{trace_id}/alternative/` (état `alternative.json`, GPX publié, GeoJSON, analyses et keyframes) et reste rattachée à la trace principale : la supprimer supprime l'alternative ; réécrire le GPX principal ou le repasser à auditer la supprime aussi. La publication (`alternative_write_gpx`) écrit le GPX adapté et régénère altimétrie et multiride, puis les files demandent communes et tunnels. L'alternative a ses propres analyses validables (Altimétrie, Multiride et Communes proposent le même sélecteur de source en onglets). Les montées, tunnels et segments Multiride **identiques à la principale** — clé d'origine, ou extrémités à 1 m près pour les anciens fichiers — sont **verrouillés** et héritent de la principale : validations, modifications de bornes, suppressions (tombstones), fusions et séparations sont recopiées par la synchronisation, y compris après la publication pour rattraper les modifications faites avant la création. La validation globale d'une analyse reste propre à chaque source. L'alternative a ses propres keyframes (`alternative/keyframes_{169,43}.json`) et son édition caméra, ouverte par le bouton Éditer du circuit (source choisie automatiquement selon l'avancement, puis bascule depuis la toolbar), soumise à sa barrière Multiride. Sur les parties communes avec la principale **hors zone de raccord** (`Edition.Alternative.raccordM`), les keyframes sont **hérités** de la principale avec leur verrou de validation (`alternative_sync_keyframes`, appliqué à l'ouverture) ; les keyframes propres remplacés sont conservés (`displacedKeyframes`) et un segment hérité peut être détaché par confirmation (`localOverride`).
- **Passages multiples (Multiride)** : détection des portions **parcourues plusieurs fois** avec les paramètres `Multiride.Detection.*` (tolérance de superposition, longueur minimale, pas d'échantillonnage, fusion des références proches). **L'état complet est écrit sur disque** (`traces/{trace_id}/multiride.json`, à la nomenclature de la spécification) : c'est le **contrat de sortie** que consommera la Visualisation, et il porte aussi les gestes de l'utilisateur — approbation d'un segment (`valide`), fusion (`avant_fusion`, qui rend la fusion annulable), faux positif, édition des bornes d'un emprunt (`bornes_avant`, qui rend l'édition annulable : les bornes visent des points du GPX, et les kilomètres sont recalculés depuis la trace). Gestes par segment depuis une **fenêtre d'action**, annulables individuellement : approuver, fusionner avec le précédent (même sens, écart ≤ 1 km), modifier les bornes d'un emprunt (refusé sur un segment approuvé ou écarté), écarter, annuler. Une trace dont les passages ne sont pas validés (`multiride_status = "pending"`) ne peut pas entrer en édition caméra ; **tout geste invalide la validation** et repose ce statut, la barrière se refermant alors — un ajustement postérieur à la validation n'est donc possible qu'en repassant par une nouvelle validation. La détection suit l'audit et le précède : elle est déclenchée à l'import d'une trace sans anomalie, par l'application d'un audit et par l'enregistrement d'un paramètre de détection, en **best-effort** pour les chaînes automatiques (un échec laisse la trace permissive plutôt que de bloquer l'import ou l'audit). Le registre porte aussi **`multiride_complete`** — chaque segment a reçu un verdict — : l'icône `mdi-repeat` de la carte n'est **verte** que si la validation est globale et complète, **jaune** sinon ; une détection sans passage reste blanche.
- **Communes traversées (Communes)** : détection des **communes traversées** par une trace nettoyée. Le croisement avec les limites administratives d'OpenStreetMap est fait par le **serveur hermes** (`POST /communes/detect`) sur le **dataset servi** (`GET /serving`), à qui seuls `Communes.Detection.adminLevel` et `minSegmentKm` sont transmis. hermes rend la segmentation **brute** : `Communes.Detection.minKeepKm` (0,5 km) absorbe alors **côté client** les passages plus courts dans leur voisin le plus long — lissage hérité du moteur Overpass, qui ne comble jamais une portion hors couverture et ne touche pas un passage `ambiguous`. Le **moteur Overpass** historique (`communes_detect`), les cinq autres seuils de `Communes.Detection.*` et `Communes.Overpass.delaiSec` restent en place, dormants. **Un seul fichier est écrit** par trace (`traces/{trace_id}/communes.json` : commune, kilomètres d'entrée et de sortie, longueur, `ambiguous` — tableau racine, sans géométrie). L'état vit dans le registre (`communes_status`) et suit la trace : la détection se déclenche automatiquement après un nettoyage (ou aussitôt pour une trace importée déjà propre), une **tâche de fond au lancement** rattrape les traces nettoyées avant la fonctionnalité (relancée au retour du service hermes, le serveur dormant au démarrage), et un circuit propre sans détection l'annonce en **rouge** sur l'icône `mdi-city` de sa carte — **seule couleur où le clic lance la détection** de ce seul circuit. Les états traversés sont gris (trace non nettoyée), **bleu** (ce circuit est en cours d'analyse, recalcul explicite compris), orange (détection en attente — en file, ou tâche de fond occupée ailleurs), **jaune** (détection **partielle** : le registre porte `communes_status = "partial"`, plus de 5 % de la trace hors de toute commune), vert (détection complète) et rouge (aucune détection). **Seuls rouge, vert et jaune sont actionnables** : le rouge lance la détection, le vert et le jaune ouvrent la **fenêtre de consultation** (résumé et tableau chronologique `km entrée / commune / km sortie / longueur`, badge de passage multiple, badge « frontière incertaine » quand le serveur signale un chevauchement, alerte dédiée si la trace sort de la couverture du dataset, **ratio `km couverts / longueur de trace`** avec alerte quand plus de 5 % du trajet n'est dans aucune commune) qui relit `communes.json` et propose **« Recalculer »** — la description existante reste en place jusqu'au succès, et un recalcul hors couverture est refusé plutôt que d'écraser un résultat valide. En **mode debug**, la même fenêtre peut supprimer la détection (`communes_reset`) pour la rejouer.
- **Tunnels OSM (Tunnels)** : détection des tunnels empruntés par une trace propre par le **serveur hermes** (`POST /tunnels/detect`) sur le **dataset servi** (`GET /serving`) — seuls les points de la trace et `minLengthM` lui sont transmis ; le serveur apparie les points au réseau (`map_matching_2`) et regroupe les ways connectées. Le **moteur local** historique (PBF Geofabrik, R-tree, appariement distance/cap) reste en place, dormant, avec ses commandes et ses seuils. **Un seul fichier** `traces/{trace_id}/tunnels.json` ; le registre porte `tunnels_status` (`waiting_validate`, `success`, `outside_coverage`, `error`, `not_configured`, `missing_pbf`) et `tunnels_count`. La détection est **silencieuse** et mise en file après un import propre, une validation d'audit, au lancement et au retour du service hermes ; un résultat vide hors de la couverture du dataset pose `outside_coverage` (icône grise, relance manuelle) et n'écrase jamais un fichier existant. L'onglet affiche les portails (cercles blanc/noir, pins vert/rouge sur la sélection), la création en deux clics (profil ou carte, menu des passages proches), le glissement des bornes (projection du curseur sur la trace), la fusion/séparation et une longueur minimale détectée configurable (`Tunnels.Detection.minLength`, 25 m par défaut). **Un groupe fusionné s'édite par son enveloppe** (début du premier tronçon, fin du dernier), sans devoir le séparer ; chaque groupe porte un **marqueur d'examen** (`valide`, sur tous ses tronçons) qui fige ses bornes et alimente le compteur `x/y` de la barre, comme les montées. Chaque bascule de marqueur de groupe est **écrite immédiatement** (avec le lissage) : aucune proposition de sauvegarde ne s'ouvre à l'achèvement, et la modale de sortie ne rappelle que les modifications de géométrie non enregistrées. **Lissage de l'altitude** : valider un groupe réécrit immédiatement les balises `<ele>` du GPX sous son **enveloppe** — une rampe linéaire entre l'altitude du point d'entrée et celle du point de sortie, qui efface la bosse du modèle numérique de terrain au-dessus de l'ouvrage ; les points d'ancrage hors tunnel ne sont pas modifiés. Les altitudes d'origine sont relevées à la racine de `tunnels.json` (`elevationBackups`) et **rétablies à l'identique** quand le marqueur est retiré, le tunnel supprimé, fusionné ou séparé ; l'invalidation, la fusion et la séparation écrivent immédiatement, la relance de la détection rétablit aussi les valeurs avant d'écraser le fichier. Chaque réécriture du GPX recalcule les stats (D+, D−, min/max) et l'empreinte du registre, et régénère l'analyse altimétrique (`altimetrie_validated` reposé). Le circuit porte l'icône combinée `mdi-tunnel` / `mdi-terrain` : elle suit les **validations individuelles** (`tunnels_validated_count` / `tunnels_count`, puis `altimetrie_validated_climb_count` / `altimetrie_climb_count`) — tunnels incomplets de la principale en orange foncé, de l'alternative en orange clair, puis montées avec la même progression, et seulement ensuite le vert/blanc final.
- **Gestion des données OSM** : l'icône `mdi-usb` / `mdi-map-legend` de la toolbar de l'Accueil ouvre la fenêtre de gestion des données OSM (moteurs locaux dormants Tunnels/Communes et aperçu cartographique). Elle inventorie les `.osm.pbf` visibles (les fichiers AppleDouble `._*.pbf` sont ignorés), calcule l'âge à partir de la **date de génération lue dans l'en-tête PBF** (`osmosis_replication_timestamp`, repli sur la date de fichier), applique les durées `Osm.Validite.*` (12 mois de validité, 8 semaines de renouvellement, orange à 90 %), et affiche les fichiers triés par continent/pays avec drapeau, taille, date et jours restants/dépassés. Elle permet de télécharger ou renouveler une région (arborescence Continent / pays / région, taille HEAD, plafond `Osm.Fichiers.tailleMaxPbf`, contrôle de l'espace libre) et de supprimer un fichier. Le catalogue `regions.json` et les géométries `regions-geometry.json` sont produits sur le support OSM ; la carte affiche les régions présentes en vert/jaune/orange et la région sélectionnée en bleu, la fenêtre étant translucide à 50 %.
- **Altimétrie** : profil lissé et analysé (correction des plateaux, rééchantillonnage, anti-pic de Hampel, Savitzky-Golay/gaussien/médian, ancrage des extrémités de la trace), segments de pente en 8 catégories, détection des montées par hystérésis avec fusion et repli, édition des bornes (création, séparation, fusion, suppression) et sauvegarde. **Un seul fichier** `traces/{trace_id}/altimetrie.json` (paramètres, profil, segments, montées), généré après un import propre ou une validation d'audit, en best-effort. La génération n'est qu'une proposition : la **validation opérateur** est portée par le registre (`altimetrie_validated`), posée par une sauvegarde utilisateur et reposée par un recalcul ou un nettoyage ; la toolbar affiche « Valider » tant qu'elle manque, « Sauvegarder » ensuite. La pente maximale affichée est calculée sur une **fenêtre glissante de 50 m** (montée entière si elle est plus courte). Les générations automatiques et le recalcul lisent les **réglages enregistrés** — surcharges du mode actif, puis `default` du schéma, valeurs recadrées sur `min`/`max` — et le fichier n'en conserve qu'un **instantané**, comparé aux réglages courants pour proposer « Recalculer ». Les marqueurs d'examen sont enregistrés à chaque bascule ; la sortie ne propose d'enregistrer que les modifications de géométrie non sauvegardées. Les 16 réglages `Altimetrie.*` se répartissent en 5 groupes (14 de traitement, 2 de visualisation) ; seuls les 14 réglages de traitement exigent un recalcul.
- **Tailscale au lancement et à la sortie** : deux paramètres `Hermes.Tailscale.*` — `demarrageAutomatique` et `arretAutomatique`, tous deux `false` par défaut. « Connecté » signifie `BackendState = Running` dans `tailscale status --json`. Paramètre à `true` ⇒ action silencieuse (`tailscale up` au lancement si la connexion manque, `tailscale down` à la sortie) ; à `false` ⇒ modale de confirmation. La sortie passe par le bouton de fermeture de la barre (la fenêtre n'est pas fermable) : la modale d'arrêt remplace la confirmation générique et propose *Arrêter et quitter* (rouge), *Quitter sans arrêter* (orange) ou *Annuler*. La carte « Serveur hermes » affiche l'état Tailscale (`mdi-server-network` / `mdi-server-network-off`) et permet de démarrer ou d'arrêter le client manuellement. CLI introuvable ⇒ simple avertissement, aucune modale.
- **Télécommande Tailscale** : l'icône `mdi-remote` de la toolbar Accueil ouvre le QR d'appairage, la liste blanche (5 adresses maximum, proposées parmi les pairs Tailscale ou saisies à la main), le port d'écoute et les devices connectés. Le serveur Axum embarqué sert une page mobile statique en **HTTPS** (`https://{nom magicdns}:{port}/`, certificat Let's Encrypt émis par `tailscale cert`, renouvelé à 60 jours) avec **repli HTTP** (`http://{ip}:{port}/`) et avertissement si l'émission échoue. Le HTTPS est requis pour que `navigator.wakeLock.request('screen')` garde l'écran allumé (contexte sécurisé). La fenêtre Télécommande affiche le schéma, l'expiration du certificat et un bouton Renouveler. Couleurs de l'icône : **gris** Tailscale arrêté, **rouge** aucune adresse autorisée, **bleu** serveur prêt, **vert** télécommande connectée, **orange** serveur indisponible ou 3 heartbeats manqués. La page device affiche « Accueil » et un bouton **Déconnexion** hors édition, puis les contrôles Édition (pitch, zoom, cap, cible, RdV, lecture, validation, ajout/suppression) quand le poste est sur la vue caméra. Détails : `docs/SPEC_TELECOMMANDE.md` et `docs/SPEC_HTTPS_TELECOMMANDE.md`.
- Carte Mapbox GL avec **clustering** des points de départ (token via le paramètre `Systeme.Key.mapBox`)
- **Clés de licence regroupées** : les trois clés API — `Systeme.Key.mapBox`, `Systeme.Key.openRouteServiceClePrimaire`, `Systeme.Key.openRouteServiceCleSecondaire` (type `secret`, chiffrées AES-256-GCM, critiques) — forment le groupe **système** `Systeme.Key` (libellé « Licences », icône de paramètre `mdi-account-key-outline`). Elles se saisissent donc depuis le **drawer de la vue Accueil**, les vues Audit et Édition masquant les sections système (`show-system=false`) tout en continuant de les lire par chemin.
- Affichage des traces favorites et forcées (dégradé bleu → rouge, couches Mapbox dédiées)
- **Synchronisation carte ↔ liste** : la liste des circuits est triée par distance au centre courant de la carte (Haversine), recalculée en temps réel sur `moveend` (debounce 150 ms)
- **Focus carte** : clic sur Info d'un circuit isole et cadre la trace (`fitBounds`), puis revient à la vue précédente (`flyTo`) — durée paramétrable (`Carte.Traces.dureeFlyTo`)
- Clic sur un cluster → zoom d'expansion ; clic sur un point → popup (nom, source, coordonnées)
- Toggle thème dark/light (synchronisé entre fenêtres)
- Gestion des modes d'exécution (OPE / EVAL_*)
- Système de paramètres TOML avec chiffrement des secrets
- Détection multi-écrans et placement automatique

### Store exemple
`src/stores/app.ts` gère le thème et l'environnement d'exécution :
- `isDarkMode` : état du thème
- `theme` : computed qui retourne 'dark' ou 'light'
- `toggleDarkMode()` : action pour basculer
- `displays` : liste des écrans détectés
- `isDev`, `activeMode`, `modes` : environnement et modes d'exécution

Autres stores existants :
- `src/stores/settings.ts` : paramètres de configuration (pattern Setup Store)
- `src/stores/traces.ts` : traces GPX importées (pattern Setup Store). Expose `traces`, `loading`, `mapCenter`, `focusedTraceId` (trace « focus » temporaire, clic Info), `visibleTraceIds` (IDs visibles dans le viewport), `traceCount`, `sortedTracesByDistance` (tri Haversine par rapport au centre de la carte), `visibleTracesByDistance` (filtrage viewport, tri par distance), et les actions `loadTraces`, `importerGpx`, `supprimerTrace`, `updateTrace`, `getTraceGeometry`, `getTracePoints` (points avec altitude + distance cumulée 3D), `invalidateGeometry`, `updateMapCenter`, `setVisibleTraceIds`. `loadTraces` invalide automatiquement le cache de géométrie de toute trace dont l'empreinte `hash` a changé (GPX réécrit), pour que la carte affiche la nouvelle LineString sans attendre un passage par une autre vue.
- `src/stores/keyframes.ts` : persistance des keyframes sur disque (pattern Setup Store). Actions `loadKeyframes(traceId, viewportAspect, variant = 'main')` (charge `traces/{trace_id}/keyframes_169.json` ou `keyframes_43.json` selon le ratio — `alternative/keyframes_{ratio}.json` avec `variant = 'alternative'` —, retourne `null` si absent/invalide), `saveKeyframes(set, variant = 'main')` (sauvegarde via écriture atomique, le ratio est déduit du champ `viewport` du jeu), `clearKeyframes(traceId, viewportAspect, variant = 'main')` (supprime le fichier, tolérant si absent).
- `src/stores/pauses.ts` : persistance des **pauses caméra** sur disque (pattern Setup Store). Un seul fichier par source — `traces/{trace_id}/pauses.json` ou `alternative/pauses.json` —, indépendant du ratio d'écran. Expose `pauseSet`, `variant` (source du jeu courant), le getter `pauses` (triées par distance), et les actions `loadPauses(traceId, variant = 'main')` (retourne `null` si absent/invalide), `setPauseSet(set, variant)`, `clearPauseSet`, `clearPauses(traceId, variant = 'main')`, `addPause`, `updatePauseCam`, `setPauseDuration`, `removePause`, `saveNow`, `flushPendingSave`. Les **réglages** (`updatePauseCam`/`setPauseDuration`) sont staged en mémoire et écrits par `saveNow` (bouton « Modifier la pause ») ; l'**ajout** et la **suppression** sont persistés automatiquement (debounce 300 ms, variante figée). `flushPendingSave` solde une écriture d'ajout/suppression avant un changement de source.
- `src/stores/edition.ts` : état de la vue d'édition caméra (pattern Setup Store). Côté sélection : `selectedTraceId`, **`selectedVariant`** (`'main'` / `'alternative'`, posé par `selectTrace(traceId, variant = 'main')`), `showViewportFrame` (affiché par défaut), **`viewportAspect`** (`'16:9'` défaut / `'4:3'`, + `setViewportAspect` qui recharge le fichier keyframes du ratio) + actions `selectTrace`/`clearSelection` (remet `selectedVariant` à `'main'`)/`toggleViewportFrame`. Les sauvegardes de keyframes transmettent `selectedVariant` : l'édition caméra de l'alternative écrit ses propres fichiers. Côté algorithme : `keyframeAlgorithm` (`'frustum'` défaut / `'simple'`), `minKeyframeGapM` (200–5000, pas 50) + `setKeyframeAlgorithm`/`setMinKeyframeGapM` (forcent la régénération des deux fichiers). Côté lecture : `keyframeSet`, `isPlaying`, `speed`, `currentTimeMs` ; getters `interpolatedCam`/`interpolatedTraceur` (interpolation caméra/curseur avec altitude, bearing lissé par `lerpAngle`), `currentDistanceKm`, `totalDistanceKm`, `markerDistanceM`, `markerRelativeBearing`, `altitudeAtDistance(m)` (closure capturant la polyligne — altitude interpolée à une distance donnée, utilisée par le tooltip du ProgressGraph), `currentKeyframe` (keyframe à la position courante, pilote le CameraEditor), `canGoNextRdv`/`canGoPrevRdv` ; **changements de cap** : `headingChanges`/`brutalHeadingChanges` (analyse des virages entre keyframes, module pur `algorithms/headingChanges.ts`), `headingChangeThresholdDegPerKm` (45°/km, 10–1000, pas 5, + `setHeadingChangeThreshold` — filtre d'affichage), `showHeadingChangesPanel` (+ toggle) ; **verrous de segments** : `validationMode` (+ toggle via `mdi-camera-lock`), `lockedSegmentFromDistances`, `currentSegmentFromDistance`, `markValidationClick`, `toggleSegmentLock`/`lockSegment`/`unlockSegment` (persistés via les flags `locked`/`marks` de chaque keyframe — **traits bleus persistés** dans le fichier keyframes, protection par parcours), gardes sur `updateKeyframe`/`removeKeyframe`/`addKeyframe` pour les keyframes verrouillés ; **édition keyframes (Composant B)** : `updateKeyframe(distance, updates)` (mute cam sans sauvegarde auto), `addKeyframe` (insertion + interpolation voisins), `removeKeyframe` (**km 0 intouchable**, min 2 conservés), `saveKeyframes()` (sauvegarde explicite), `selectKeyframe` ; lecture : `setKeyframeSet(set, feature, tracePoints?)` (construit la polyligne enrichie altitude depuis les points backend), `play`/`pause`/`togglePlay`, `setSpeed`, `seekToDistance`, `tick(deltaMs)`, `goToNextRdv`/`goToPrevRdv` (pause auto + seek + sélection). **Pauses caméra** : `pauseMode` (exclusif avec `validationMode`), `activePauses`/`currentPause` (pause sous le curseur, tolérance 1 m), `canGoNextPause`/`canGoPrevPause`, `goToNextPause`/`goToPrevPause` ; en mode pauses, `interpolatedCam` renvoie la caméra de la pause courante. **Lecture** : une pause franchie déclenche `entering → holding → leaving` (distance et temps de parcours gelés, blend `blendCam` sur `dureeFlyTo`, easing cubique) ; `duration_s = 0` = pause infinie (arrêt en fin d'entrée, Play relance la sortie) ; transitions et maintien accélérés par la vitesse de prévisualisation ; un seek annule la phase. État UI éphémère non persisté.
- `src/stores/audit.ts` : état du module Audit GPX (pattern Setup Store, état **archivé sur disque** au fil des actions). Expose les types miroir des structs Rust (`AuditParams`, `AuditPoint`, `Finding`, `FindingKind`, `FindingStatus`, `AuditState`, `AuditDetectionResult`, `AuditArchive`, `DeletePreview`, `MapOverlay`, `TraceEdit`), l'état `traceId`, `points` (trace de travail), `findings`, `params`, `selectedFindingId`, les aperçus (`deletePreview`, `routePreview`), l'état de mode (`isConsultation`, `dirty`, `archivedAt`), les getters de progression (`hasWorkInProgress`, compteurs d'anomalies traitées / restantes, `canApply` — faux en consultation et tant qu'aucune modification n'est en attente, `hasUnappliedWork` — condition de la confirmation de sortie), et les actions `runAudit(traceId, params)` (détection initiale via `audit_run_detection`), **`restore(traceId, { clean, locked })`** (recharge l'archive et positionne le mode — reprise, consultation modifiable ou verrouillée), `unlockEdition()` (lève le verrou pour la session), `selectFinding`, `applyDelete`, `applyRoute`, `markFp`, `unmarkFp`, `undoCorrection` (chacune archive son résultat et refuse d'agir en consultation), `clearDeletePreview`, `clearRoutePreview`, `setRouteRange`, **`validateAndRewrite`** (bouton « Appliquer » : refuse tant qu'un finding est `pending`, supprime les keyframes des deux ratios et les pauses caméra après la réécriture — l'édition 3D est invalidée —, puis marque l'archive `validated`), `reset` (réinitialisation à la sortie de la vue — décision 9 ; l'archive, elle, survit). Les appels réseau OpenRouteService vivent dans la composable `src/composables/useAuditOrs.ts`. Le **mini éditeur de trace** vit dans le même store : `edits` (`TraceEdit[]`), l'état de session (`editorMode`, `editorNodes`, `editorProfiles`, `editorCoords`, `editorStatus`, message), la sélection de segment (`selectedEditSegment`), et les actions `applyEdit`, `rerouteSegment`, `removeEdit`, `undoEdit` ainsi que les mutations de saisie (`beginEdit`, `editorAddAnchor`, `editorAddFree`, `snapEditorNode`, etc.). `adoptEditState` publie trace/findings/éditions et archive après chaque opération ; `pruneEdits` retire les segments dont un point a disparu. L'aimantation ORS passe par `snapPoint` (service snap de hermes, repli HeiGIT) et les requêtes `requestRoutes` conservent l'altitude. **Mode trace alternative** : `alternativeMode`, `alternativeDistanceM`, `alternativeDplusM`, `alternativePublishedAt`, `alternativeNeedsPublish`, `alternativeBusy` et le getter **`mainWorking`** (trace principale mise de côté, affichée en fond sur la carte) ; actions `openAlternative` (refuse une principale non `clean` ou un travail principal non appliqué, met la session de côté), `closeAlternative` (persiste l'état puis restaure), `createAlternativeGpx` (publication, invalidation de la géométrie alternative et rechargement du registre), `deleteAlternative`. Les gardes `canApply`/`hasUnappliedWork` renvoient faux en mode alternative, où `persist` écrit `alternative_save_state`.
- `src/stores/multiride.ts` : état du module Multiride (pattern Setup Store). Expose les types miroir des structs Rust (`MultirideParams`, `MultiridePassage`, `MultirideBornesAvant`, `MultirideArchive`, `MultirideDetectionResult`, `MultirideSens`), l'état `currentTraceId`, `archive` (l'état complet, gestes compris), `selectedSegment`, `analysisDurationMs`, `loading`, les getters `passages`, `segmentNumbers`, `segmentCount`, `status` (dérivé de l'archive, comme côté Rust), `needsValidation`, **`hasAdjustments`** (les gestes qui changent le résultat — écarté, fusionné, bornes éditées —, et donc le verrouillage des paramètres), **`treatedSegmentCount`** (les verdicts — approuvé, écarté —, le `x` du compteur d'avancement), `falsePositiveSegmentCount`, `pendingSegmentCount`, `repeatedKm` (longueurs des emprunts de référence, faux positifs exclus), et les actions `runDetection(traceId, params, variant = 'main')`, **`restore(traceId, variant = 'main')`** (recharge la description écrite — principale ou `alternative/multiride.json` ; `false` si absente, la vue relance alors la détection), **`validateSegment(segment)`**, **`setPassageBounds(segment, passage, startPoint, endPoint)`**, `mergeSegment(segment)`, `toggleFp(segment)`, **`undoSegment(segment)`**, **`validate()`** (lève la barrière), `reset` (sortie de la vue — la description, elle, survit), avec les helpers `segmentPassages`, `referenceOf` (« la longueur et le début », lus sur l'emprunt de référence) et `previousSegmentPassages`.
- `src/stores/ui.ts` : notifications snackbar mutualisées (pattern Setup Store)
- `src/stores/communes.ts` : détection des communes traversées (pattern Setup Store). Orchestre une **file d'attente séquentielle** — une analyse à la fois, une écriture de registre à la fois — et délègue la détection à la commande `communes_detect_hermes` après avoir vérifié la préparation du serveur (`hermesStore.ensureReady('communes')`, une fois par lot). Expose l'état `isRunning`, `currentTraceId`, les getters `isPending(traceId, variant = 'main')` et `outsideCoverageDataset(traceId, variant = 'main')` (dataset dont la trace est sortie, état de session ; clé `traceId:alternative` pour l'alternative) et les actions `request(traceId, { force?, variant? })` (un circuit précis — ou l'alternative de ce circuit —, placé **en tête** de file ; `force` = recalcul depuis la fenêtre), `startCatchUp()` (rattrapage des traces nettoyées, appelé au lancement et au retour du service hermes par `App.vue`, source principale uniquement), `loadPassages(traceId, variant = 'main')` (relecture de la description pour la fenêtre de consultation, via `communes_load`) et `resetDetection(traceId, variant = 'main')` (diagnostic en mode debug : fichier supprimé et statut reposé, via `communes_reset`). Chaque détection réussie reporte au registre le statut rendu par le backend (`complete` ou `partial`, via `setCommunesStatus`) ; seul `none` est repris d'office par le rattrapage. Le moteur Overpass historique n'est plus appelé ; le composable `useCommunesOverpass.ts` reste dormant. La fenêtre de consultation est pilotée par `appStore.communesTraceId` et montée une seule fois dans `Accueil.vue`.
- `src/stores/altimetrie.ts` : état de la vue Altimétrie (pattern Setup Store). Expose l'état `file` (contenu d'`altimetrie.json`), `loading`, `saving`, `dirty`, **`validated`** (l'opérateur a sauvegardé l'analyse), `selectedClimbId`, **`traceDistances`** (grille d'accrochage : distances cumulées des points de la trace, fournies par la vue) ; le state **`variant`** (`'main'` / `'alternative'`, posé au chargement et au recalcul, transporté par toutes les commandes d'édition), les getters `displayFile` (projection avec le brouillon de borne en cours de glissement), `climbs`, `selectedClimb` et **`validatedClimbCount`** ; et les actions `loadOrDetect(traceId, params, validated, variant = 'main')`, `detect(traceId, params, variant = 'main')`, **`reload(traceId, validated, variant = 'main')`** (relit le fichier sans détection, après une réécriture du GPX par le lissage d'altitude des tunnels), `preview`, `updateClimbBound` (**accroche la borne aux points de la trace**, refuse une montée validée), `draftClimbBound`, `clearClimbDraft`, `save`, `deleteClimb`, `splitClimb`, `mergeClimb`, `createClimb`, `selectClimb`, **`toggleClimbValidated`**, `setTraceDistances`, `reset`. Le backend reste la source de vérité : `preview` reconstruit et renvoie le fichier sans écrire — en conservant les bornes demandées —, `save` seul persiste et **vaut validation** (le drapeau `altimetrie_validated` du registre est posé) ; `detect` le repose à `false`. `loadOrDetect` restaure l'état persisté pour un fichier existant.
- `src/stores/tailscale.ts` : pilotage du client Tailscale local (pattern Setup Store). Expose `status` (`installed`, `running`, `backendState`, `version`), `checking`, `busy`, `lastError`, les getters `installed`, `running`, `stateLabel` (« Connecté », « Arrêté », « Connexion requise », « Introuvable »), `stateColor`, et les actions `refresh` (commande `tailscale_status`, jamais en erreur), `start` / `stop` (commandes `tailscale_start` / `tailscale_stop` côté Rust, toasts de résultat), `checkAtStartup` (démarrage silencieux ou modale selon `Hermes.Tailscale.demarrageAutomatique`), et le flux de sortie `guardExit` (choisit entre confirmation générique et modale d'arrêt) puis `finishExit` (arrêt silencieux ou fin de sortie), avec les actions des modales (`confirmStart`, `confirmStopAndExit`, `exitWithoutStopping`, `exitAnyway`). Les erreurs `TAILSCALE_*` sont décodées par `src/utils/tailscale.ts`.
- `src/stores/remote.ts` : pont de la télécommande (pattern Setup Store). Interroge `remote_status` toutes les 2 s, installe les listeners `tailremote:message_received` / `tailremote:devices_changed` (fenêtre principale seulement), applique les commandes au store d'édition (lecture, navigation, validation, caméra via les primitives partagées de `src/composables/editionCameraCommands.ts`) et publie un instantané `{ view, edition }` via `remote_push_event` (throttle 180 ms). L'état porte aussi le mode HTTPS (`https`, `httpsEnabled`, `url`, `certExpiresAt`, `certError`) et `certErrorLabel`. Expose `status`, `qr`, `peers`, `dialogOpen`, `busy`, `lastError`, et les actions `refreshStatus`, `loadQr`, `refreshPeers`, `openDialog`, `setPort`, `addIp`, `removeIp`, `kickDevice`, `startServer`, `refreshCertificate` (bouton Renouveler) ; un watch sur le démarrage de Tailscale retente silencieusement la bascule HTTP → HTTPS. La couleur de l'icône est calculée par `src/composables/useRemoteStatusIcon.ts`.

## Variables d'environnement

Fichier `.env` (copier depuis `.env.example`) :

```env
VITE_APP_NAME="Mon Application"
VITE_API_URL="http://localhost:3000"
```

Utilisation dans le code :
```typescript
const appName = import.meta.env.VITE_APP_NAME
```

⚠️ Seules les variables préfixées `VITE_` sont accessibles côté frontend.

## Points d'extension

### Ajouter une nouvelle page

1. Créer `src/views/MaPage.vue`
2. Ajouter la route dans `src/router/index.ts`
3. Ajouter un lien dans `src/App.vue` (navigation drawer)

### Ajouter un nouveau store

1. Créer `src/stores/monstore.ts`
2. Utiliser le pattern setup store
3. Importer et utiliser dans les composants

### Ajouter une dépendance

1. Modifier `install-dependencies.sh` et `install-dependencies.ps1`
2. Ajouter `npm install package-name`
3. Documenter dans README.md

### Ajouter une commande Tauri

1. Créer un module dans `src-tauri/src/` (ou ajouter la commande dans un module existant)
2. Définir `#[tauri::command]`
3. Enregistrer le module dans `src-tauri/src/lib.rs` (`mod mon_module;`)
4. Ajouter la commande dans `.invoke_handler()` de `lib.rs`
5. Appeler avec `invoke()` côté frontend
6. Si la commande utilise un plugin, l'ajouter via `.plugin(...)` dans `lib.rs` et la permission dans `capabilities/default.json`

## Configuration Tauri

Fichier `src-tauri/tauri.conf.json` :

```json
{
  "package": {
    "productName": "mon-app",
    "version": "1.0.0"
  },
  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devPath": "http://localhost:1420",
    "distDir": "../dist"
  },
  "tauri": {
    "windows": [
      {
        "title": "Mon Application",
        "width": 800,
        "height": 600
      }
    ]
  }
}
```

## Réutilisation du template

Pour créer un nouveau projet :

```bash
# 1. Copier le template
cp -r "Base Tauri" "MonNouveauProjet"
cd "MonNouveauProjet"

# 2. Nettoyer les fichiers générés
rm -rf node_modules src-tauri package-lock.json

# 3. Réinstaller
./setup.sh

# 4. Personnaliser
# - src-tauri/tauri.conf.json (productName, version)
# - package.json (name, version, description)
# - src/App.vue (titre)
# - src-tauri/icons/ (icônes de l'app)
```

## Dépannage pour Claude Code

### Erreurs communes

1. **Import non résolu** : Vérifier que le fichier existe et le chemin est correct
2. **Composant Vuetify non reconnu** : C'est normal, ils sont auto-importés
3. **Store non trouvé** : Vérifier que le store est exporté avec `export const`
4. **Route ne fonctionne pas** : Vérifier le `name` dans router et `router-link :to`

### Commandes utiles

```bash
# Développement
./dev.sh

# Vérifier les erreurs TypeScript
npx tsc --noEmit

# Voir les routes
cat src/router/index.ts

# Voir les stores
ls src/stores/
```

## Philosophie du code

Ce template privilégie :
- ✅ **Simplicité** plutôt que complexité
- ✅ **Convention** plutôt que configuration
- ✅ **Lisibilité** plutôt qu'optimisation prématurée
- ✅ **Documentation** plutôt que commentaires dans le code
- ✅ **Réutilisabilité** plutôt que cas particuliers

## Notes importantes pour Claude Code

1. **Ne pas ajouter ESLint/Prettier** : C'est un choix délibéré (environnement minimal)
2. **Ne pas modifier les scripts sans raison** : Ils sont testés et fonctionnels
3. **Toujours documenter** : Nouveaux stores, routes, composants
4. **Respecter la structure** : Ne pas créer de nouveaux dossiers sans justification
5. **TypeScript strict** : Toujours typer les paramètres et retours

## Ressources

- Tauri : https://tauri.app/
- Vue 3 : https://vuejs.org/
- Vuetify 3 : https://vuetifyjs.com/
- Pinia : https://pinia.vuejs.org/
- Vue Router : https://router.vuejs.org/

## Fonctionnalités spécifiques à VisuGPS2

### Dual-screen Support

**Détection automatique** :
1. App.vue charge les displays via `appStore.loadDisplays()` (commande Rust)
2. Si 2+ écrans détectés → `invoke('open_second_window')`
3. Rust vérifie la position de la fenêtre main et place screen-bis sur l'autre écran

**Placement des fenêtres (Configurable)** :
Le choix de l'écran (principal, secondaire) pour chaque fenêtre est paramétrable par l'utilisateur via le panneau des réglages (paramètres de type `monitor_selection` : `Affichage.moniteurs.principal`, `Affichage.moniteurs.secondaire`).
Les valeurs peuvent être des critères génériques (`origin`, `other`, `builtin`, `external`) ou un nom d'écran spécifique détecté.

- **macOS** : Utilise `NSScreen.screens()` pour lister les écrans.
  - Différenciation entre écran interne (`builtin`) et externe (`external`).
  - Position X/Y = frame.origin pour chaque écran
  - Scale factor = backingScaleFactor

- **Windows** : Utilise Tauri `available_monitors()` et Win32 API
  - Active monitor rect détecté au setup avec `GetForegroundWindow()`
  - Les écrans génériques de type "DISPLAY_X" détectés physiquement peuvent être filtrés si besoin.

**MonitorInfo struct** :
```rust
pub struct MonitorInfo {
    pub name: Option<String>,      // Nom de l'écran
    pub position: (i32, i32),      // X, Y coordinates
    pub size: (u32, u32),          // Width, height pixels
    pub scale_factor: f64,         // DPI scaling
}
```

### Communication inter-fenêtres

**Pattern d'implémentation** :
1. Les fenêtres sont déclarées statiquement dans tauri.conf.json (visible: false pour screen-bis)
2. App.vue détecte le label de la fenêtre actuelle avec `getCurrentWindow().label`
3. Router navigue vers le composant approprié
4. Les événements Tauri synchronisent l'état entre fenêtres

**Événements utilisés** :
- `accueil-to-screenbis` : Nombres 1-100 (Accueil → ScreenBis)
- `screenbis-to-accueil` : Nombres 501-600 (ScreenBis → Accueil)
- `theme-changed` : Boolean (isDarkMode) - synchronisé entre tous
- `screenbis-closed` : Émis par ScreenBis lors de sa fermeture pour informer l'AppBar et réinitialiser `appStore.isScreenBisOpen` à `false`

### Architecture Rust modulaire

**display.rs - Détection des écrans**
```rust
pub struct MonitorInfo { ... }
pub fn get_all_monitors() -> Vec<MonitorInfo> { ... }
#[tauri::command]
pub fn get_displays(window: tauri::Window) -> Vec<MonitorInfo> { ... }
```

**gestionMode.rs - Gestion des modes d'exécution**
```rust
pub struct ModeInfo { nom, descrition, création, révision }
pub fn read_active_mode(app_data_dir: &Path, is_dev: bool) -> String { ... }
#[tauri::command]
pub async fn get_execution_env(app: AppHandle) -> Result<ExecutionEnv, String> { ... }
#[tauri::command]
pub async fn get_modes(app: AppHandle) -> Result<Vec<ModeInfo>, String> { ... }
// + create_mode, update_mode, delete_mode, select_mode
```

**settings.rs - Paramètres de configuration**
```rust
pub struct SettingDefinition { path, description, documentation, type, default, value, min, max, step, critical, unit, choices, icon, is_overridden }
// icon: Option<String> — icône MDI optionnelle pour le drawer (défaut = icône par type)
pub struct SettingsMeta { system, views, groups }   // organisation du drawer (table [_meta])
pub fn init_settings_state(app_handle: &AppHandle) -> Result<Arc<RwLock<SettingsState>>, String> { ... }
#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<Vec<SettingDefinition>, String> { ... }
// + get_settings_meta, update_setting, reset_setting, get_setting_value
```

**import_gpx.rs - Import de traces GPX**
```rust
pub struct Point3D { lat, lon, alt }
pub struct TraceStats { start_point, end_point, distance_m, positive_elevation_m, … }
pub struct TraceMetadata {
    id, name, source, source_url, activity_type, filename, import_date, stats, hash,
    favorite,     // favori (persisté, #[serde(default)])
    is_displayed, // affichage carte (persisté, #[serde(default)])
    audit_status, // "clean" | "needs_review" (#[serde(default)] → "needs_review")
    audit_archived, // audit appliqué archivé, donc consultable (#[serde(default)] → false)
    multiride_status, // "none" | "pending" | "validated" | null (#[serde(default)])
    multiride_complete, // tous les segments jugés : Option<bool>, rattrapé par get_traces
    communes_completed, // détection des communes faite (#[serde(default)] → false)
    altimetrie_validated, // validation opérateur de l'altimétrie (#[serde(default)] → false)
    altimetrie_climb_count, // nombre de montées : Option<u32>, rattrapé par get_traces
}
#[tauri::command]
pub async fn import_gpx_file(app: AppHandle) -> Result<TraceMetadata, String> { ... }
#[tauri::command]
pub async fn get_traces(app: AppHandle) -> Result<Vec<TraceMetadata>, String> { ... }
#[tauri::command]
pub async fn delete_trace(app: AppHandle, trace_id: String) -> Result<(), String> { ... }
#[tauri::command]
pub async fn update_trace(
    app: AppHandle, trace_id: String,
    favorite: Option<bool>, is_displayed: Option<bool>,
) -> Result<(), String> { ... }
```

**lib.rs - Orchestration principale**
```rust
mod display;
mod gestionMode;
mod settings;
mod import_gpx;
mod gpx_audit;      // module Audit GPX (16 fichiers : types, détecteurs, corrections, éditions, archive, commandes)
mod gpx_multiride;  // module Multiride (portions répétées, ajustements, fichier de description)
mod gpx_communes;   // module Communes (croisement OSM/Overpass, fichier de description)
mod gpx_altimetrie; // module Altimétrie (profil, segments de pente, montées)
mod trace_info;     // synthèse en lecture seule pour le volet Info d'un circuit

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| { /* init settings + display */ })
        .invoke_handler(tauri::generate_handler![/* toutes les commandes */])
        .run(tauri::generate_context!())
}
```

**Dépendances Rust** :
- `objc2` + `objc2-app-kit` + `objc2-foundation` : Accès NSScreen sur macOS
- `windows` : Win32 API (GetForegroundWindow, GetMonitorInfo)
- `tauri` : APIs principales (Manager, invoke_handler, generate_handler)
- `tauri-plugin-dialog` : Sélecteur de fichiers natif (Tauri 2.x)
- `tauri-plugin-opener` : Ouverture de liens dans le navigateur
- `serde` + `serde_json` : Sérialisation
- `toml` : Lecture/écriture des fichiers de configuration
- `chrono` : Dates et heures
- `gpx` : Parsing des fichiers GPX
- `geo` : Calculs géodésiques (Haversine)
- `sha2` + `hex` : Empreintes SHA256 (anti-doublon)
- `uuid` : Identifiants uniques
- `keyring` + `aes-gcm` : Chiffrement des secrets
- `dotenvy` : Variables d'environnement

### Gestion Dynamique des Modes d'Exécution

L'application intègre un système robuste de gestion des modes d'exécution (définis dans un fichier de configuration Lu par Rust et exposé au Frontend) :

1. **Variables du Store** :
   - `activeModeDev` correspond à l'environnement pointé en développement.
   - `activeModeProd` correspond à l'environnement actif en production.

2. **Logique d'Interface (`ModeExecutionCard.vue`)** :
   - Un chip **Actif** s'affiche en vert pour le mode `OPE` et en bleu pour tout autre mode de production actif.
   - Un chip **Actif Dev** (orange) s'affiche uniquement en mode développement pour le mode correspondant à `activeModeDev`.
   - Les boutons d'action (Éditer/Supprimer) sont désactivés/masqués pour le mode `OPE`, ainsi que pour les modes actifs de développement (`activeModeDev`) et de production (`activeModeProd`).

---

**Dernière mise à jour** : 2026-12-19
**Version du projet** : 0.0.1
**Status** : En développement actif
**Fonctionnalités** : Dual-screen, inter-window communication, theme sync, display detection, multi-env execution modes, settings management (TOML + secrets chiffrés), import/suppression/mise à jour de traces GPX (favoris/affichage persistés), carte Mapbox (clustering points de départ, traces favorites/affichées dégradé, focus carte sur clic Info, synchronisation liste triée par distance ; **volet Info d'un circuit** — AR et rond-points traités / non traités avec icônes et couleurs d'avancement, passages multiples traités / non traités, montées (total et fusionnées) avec attente ou date de validation, profil d'altitude seulement si des montées existent, communes sous le profil, ID copiable en mode debug), **audit GPX** (détection AR — aller-retours ponctuels — et RP — boucles de giratoire 270°/360° et plus ; corrections par suppression de points, routage OpenRouteService et faux positif, toutes annulables par anomalie ; **plages de correction réglables sur la carte** — poignées vert/rouge accrochées aux points, extensibles jusqu'aux anomalies voisines —, la suppression conservant les deux curseurs et n'enlevant que les points entre eux ; **archive d'audit créée dès l'import d'une trace à auditer** puis persistée au fil des traitements (`audit.json`), rouvrable en consultation depuis la carte du circuit ; réécriture du GPX au bouton « Appliquer » strict avec backup `.orig`, **panneau de routage automatique** dès la sélection — requête relancée au déplacement d'ancre, tracés violets commun/voiture/vélo, liseré blanc du profil retenu, profil altimétrique brut dans la liste ; **éditeur de trace** — déports du départ et de l'arrivée, portions avec points intermédiaires, choix du point d'ancrage numéroté sur trace multiple, aimantation ORS et altitude, segments Voiture/Vélo/Manuel ré-éditables, tracés manuels par points médians et sommets déplaçables, cartes de modifications supprimables, annulation de la dernière édition, compteurs Info), **multiride** (détection des portions parcourues plusieurs fois ; restitution carte + panneau avec profil altimétrique et synthèse repliée ; gestes par segment dans une fenêtre unique — liste des emprunts teintée par sens avec l'emprunt sélectionné en couleur plus soutenue, Valider/Annuler la validation, Fusionner/Annuler la fusion, écarter/Annuler le faux positif, annuler l'édition des bornes —, chacun annulable et **invalidant la validation de la détection** ; verdicts lisibles sur les cartes (check vert) ; proposition de validation quand tous sont jugés ; relance automatique à l'enregistrement d'un paramètre ; fichier de description `multiride.json` à la nomenclature de la spécification, écrit à la détection et après chaque geste, avec les emprunts d'avant fusion ; **verrou** `multiride_status` avant l'édition caméra, levé par la validation — qui ramène à l'accueil), **communes** (détection des communes traversées par une trace nettoyée, faite par le **serveur hermes** (`POST /communes/detect`) sur le **dataset servi** — seuls `adminLevel` et `minSegmentKm` lui sont transmis ; **segmentation brute lissée côté client** (`minKeepKm`, absorption des passages courts, garde-fous couverture et `ambiguous`) ; **un seul fichier** `communes.json` par trace (7 clés, `ambiguous` compris), sans géométrie ; **statut tri-état** `communes_status` (`none`/`partial`/`complete`, seuil de 5 % de trace non couverte) migré depuis l'ancien booléen ; déclenchement automatique après nettoyage et **tâche de fond au lancement**, relancée au retour du service hermes ; icône `mdi-city` de la carte du circuit à six états — gris (non nettoyée), bleu (analyse en cours), orange (en attente), jaune (détection partielle), vert (complète), rouge (à lancer) — où le rouge lance la détection, et où le vert comme le jaune ouvrent la **fenêtre de consultation** (ratio km couverts / longueur de trace, alertes de couverture, badges de passage multiple et de frontière incertaine, **« Recalculer »** ; suppression de la détection en mode debug)), **altimétrie** (analyse d'une trace propre : profil lissé, extrémités ancrées, segments de pente en 8 catégories, détection et édition des montées — création, séparation, fusion, suppression —, carte 3D colorée par pente, widget de profil à échelles X/Y avec bornes déplaçables accrochées aux **points de la trace** et tooltip au clic, pente maximale issue des segments minimaux ; **un seul fichier** `altimetrie.json`, généré après un import propre ou une validation d'audit, en best-effort, les bornes déplacées y étant conservées hors de la grille d'analyse ; **validation opérateur** (`altimetrie_validated`) — « Valider » puis « Sauvegarder », icône `mdi-terrain` jaune puis verte (blanche si l'analyse validée ne contient aucune montée, compteur `altimetrie_climb_count`) — et **validation par élément** (marqueur d'examen sur chaque montée, compteur x/y, bornes gelées) ; 14 réglages de traitement + 5 réglages de visualisation appliqués en direct), **tunnels** (détection via hermes, `tunnels.json`, validation, portails/pins, création et glissement des bornes, **édition de l'enveloppe d'un groupe fusionné**, validation par élément, fusion/séparation, statut hors couverture), **gestion des données OSM** (icône toolbar, inventaire, dates de génération, renouvellement/validité, téléchargement/renouvellement/suppression, catalogue Geofabrik, arborescence, aperçu cartographique, `regions-geometry.json`), vue d'édition caméra (carte satellite + terrain, curseur jaune CircleLayer WebGL, lecture par keyframes + boucle rAF, contrôle compact Play/Pause + navigation RdV/km0/dernier, graphe SVG d'avancement timeline proportionnelle curseur orange alignée à droite sur traces courtes, **édition des keyframes (Composant B) : switch Cible, sliders Pitch/Zoom, compas, Undo/Supprimer/Sauvegarder**, raccourcis clavier Espace/flèches, HUD télémétrie caméra + altitude traceur, HUD distance parcourue/total, cadre ViewPort 16:9, **harmonisation des cartes d'analyse** : charte indigo/teal, portion en édition à sa couleur + liseré blanc, widget de style et relief 3D à gauche de la boussole, cadrage des sélections à 80 %, cartes de liste encadrées)
