# Référence des commandes Tauri

> Catalogue exhaustif des commandes backend↔frontend de VisuGPS2.
> Source de vérité : `src-tauri/src/lib.rs` (`invoke_handler`).

## Principes

- Toutes les commandes sont définies avec `#[tauri::command]` côté Rust.
- Côté frontend, on les appelle avec `invoke('<command>', { args })` depuis `@tauri-apps/api/core`.
- **Convention de nommage** : snake_case côté Rust, camelCase côté TypeScript. Tauri fait la conversion automatiquement (ex. `traceId` TS → `trace_id` Rust).
- **Types `Option<T>` Rust** : représentés par `null` côté TS (ex. `update_trace`).
- Les types sont en miroir exact entre les structs Rust (`#[derive(Serialize)]`) et les interfaces TS (`TraceMetadata`, `TraceStats`, `Point3D`...).

## Catalogue (135 commandes)

### Application

| Commande | Signature Rust | Module | Retour |
|---|---|---|---|
| `exit_app` | `(app_handle)` | `lib.rs` | Quitte l'application (`app_handle.exit(0)`). |

### Affichage / Multi-écrans (`display.rs`)

| Commande | Signature Rust | Retour |
|---|---|---|
| `get_displays` | `(_window) -> Vec<MonitorInfo>` | Liste des écrans détectés (nom, position, taille, scale factor). |
| `open_second_window` | `async (app) -> Result<(), String>` | Place la fenêtre `screen-bis` sur l'écran secondaire (critère lu dans `Affichage.moniteurs.secondaire`). |
| `close_second_window` | `async (app) -> Result<(), String>` | Quitte le fullscreen puis masque `screen-bis`. |

**Type `MonitorInfo`** :
```rust
pub struct MonitorInfo {
    pub name: Option<String>,      // Nom de l'écran
    pub position: (i32, i32),      // X, Y
    pub size: (u32, u32),          // largeur, hauteur (pixels)
    pub scale_factor: f64,         // DPI scaling
}
```

### Modes d'exécution (`gestionMode.rs`)

| Commande | Signature Rust | Retour |
|---|---|---|
| `get_execution_env` | `async (app) -> Result<ExecutionEnv, String>` | `is_dev`, `active_mode_dev`, `active_mode_prod`. |
| `get_modes` | `async (app) -> Result<Vec<ModeInfo>, String>` | Liste des modes depuis `ModeExe.toml`. |
| `create_mode` | `async (app, nom, descrition) -> Result<(), String>` | Crée un mode `EVAL_*` + son dossier. |
| `update_mode` | `async (app, old_nom, new_nom, descrition) -> Result<(), String>` | Modifie un mode (renomme dossier, màj `.env` si actif). |
| `delete_mode` | `async (app, nom) -> Result<(), String>` | Supprime un mode (interdit pour `OPE` et le mode actif). |
| `select_mode` | `async (app, nom) -> Result<(), String>` | Active un mode (écrit `.env`), puis `exit(0)` (dev) ou `restart()` (prod). |

**Types** :
```rust
pub struct ExecutionEnv {
    pub is_dev: bool,
    pub active_mode_dev: String,
    pub active_mode_prod: String,
}

pub struct ModeInfo {
    pub nom: String,
    pub descrition: String,
    pub création: String,    // serde rename (accent conservé)
    pub révision: String,    // serde rename (accent conservé)
}
```

**Règles métier** : `OPE` est non modifiable/supprimable. Les autres modes doivent être préfixés `EVAL_`. Impossible de supprimer le mode actif.

### Paramètres / Settings (`settings.rs`)

| Commande | Signature Rust | Retour |
|---|---|---|
| `get_settings` | `async (state) -> Result<Vec<SettingDefinition>, String>` | Tous les paramètres fusionnés (défaut + surcharges). Secrets masqués `********`. |
| `get_settings_meta` | `async (state) -> Result<SettingsMeta, String>` | Organisation du drawer (table `[_meta]` du TOML : vues, groupes système, actions, handlers, libellés/icônes des catégories). |
| `update_setting` | `async (state, path, value) -> Result<(), String>` | Valide et persiste un paramètre (chiffre les secrets). |
| `reset_setting` | `async (state, path) -> Result<(), String>` | Supprime la surcharge (retour à la valeur par défaut). |
| `get_setting_value` | `async (state, path) -> Result<Value, String>` | Valeur effective (déchiffrée pour les secrets). Usage interne (ex. token Mapbox). |

> Utilise un `State<SettingsState>` (géré via `app.manage()` dans le `setup`), pas `AppHandle`.

### Traces GPX (`import_gpx.rs`)

| Commande | Signature Rust | Retour |
|---|---|---|
| `import_gpx_file` | `async (app) -> Result<TraceMetadata, String>` | Sélecteur natif, parse, hash, copie, stats, màj registre. |
| `get_traces` | `async (app) -> Result<Vec<TraceMetadata>, String>` | Liste les traces du mode actif depuis `traces.json`. |
| `delete_trace` | `async (app, trace_id) -> Result<(), String>` | Supprime le **dossier entier** `traces/{trace_id}/` (GPX, backup `.orig`, archive d'audit, GeoJSON, keyframes) + l'entrée du registre (écriture atomique). |
| `update_trace` | `async (app, trace_id, favorite: Option<bool>, is_displayed: Option<bool>) -> Result<(), String>` | Mise à jour partielle (PATCH) d'une trace. Seuls les champs `Some(...)` sont modifiés. |
| `get_trace_geometry` | `async (app, trace_id, variant: Option<String>) -> Result<TraceGeometry, String>` | Géométrie GeoJSON de la source demandée (principale ou `"alternative"`), lue depuis le cache ou régénérée depuis son GPX. |
| `get_trace_points` | `async (app, trace_id, variant: Option<String>) -> Result<TracePoints, String>` | Points de la source demandée avec altitude et distance cumulée 3D (re-parse son GPX à la demande). |
| `save_keyframes` | `async (app, trace_id, viewport_aspect: String, keyframes_json: Value, variant: Option<String>) -> Result<(), String>` | Sauvegarde un jeu de keyframes dans `keyframes/{trace_id}_{ratio}.json` (`_169` pour `"16:9"`, `_43` pour `"4:3"`) ou dans `alternative/keyframes_{ratio}.json` pour la variante ; écriture atomique tmp + rename. Pour l'alternative, exige un GPX publié. |
| `get_keyframes` | `async (app, trace_id, viewport_aspect: String, variant: Option<String>) -> Result<Option<Value>, String>` | Charge les keyframes persistés d'une source **pour un ratio donné** (`"16:9"`/`"4:3"`). Retourne `None` si le fichier est absent. |
| `delete_keyframes` | `async (app, trace_id, viewport_aspect: String, variant: Option<String>) -> Result<(), String>` | Supprime le fichier keyframes d'un ratio donné pour la source demandée (tolérant si absent). |

> **Variante `variant`** : `get_trace_points`, `get_trace_geometry`, `save_keyframes`, `get_keyframes` et `delete_keyframes` acceptent `variant: "alternative"`. Ils lisent alors le GPX, le GeoJSON et les keyframes du sous-dossier `alternative/` de la trace ; sans argument, ils visent la trace principale.

### Météo (`weather/commands.rs`)

> Le module `weather` conserve les groupes dans `traces/{trace_id}/groupes.json`,
> les capitaines autorisés dans `traces/{trace_id}/capitaines.json` et les
> prévisions dans un fichier par date, `traces/{trace_id}/weather_YYYYMMDD.json`.
> L'ancien `weather.json` est migré au chargement puis supprimé. Les fichiers
> dont la date est antérieure à aujourd'hui sont purgés au chargement et avant
> une récupération. `weather_load` ne renvoie jamais les tableaux météo : il
> expose les groupes et le résumé des journées/sources (date de récupération,
> fuseau, modèle, nombre d'échantillons). Les tableaux sont réservés aux
> commandes de profil.
>
> Un fichier illisible, d'une version inconnue ou rattaché à une autre trace est
> signalé et n'est **jamais écrasé**. Une récupération en échec laisse également
> le cache précédent intact.

| Commande | Signature Rust | Retour |
|---|---|---|
| `weather_load` | `async (app, trace_id: String) -> Result<WeatherDocumentView, String>` | Migre l'éventuel `weather.json`, purge les journées antérieures à aujourd'hui et retourne les groupes et le résumé des journées. |
| `weather_save_groups` | `async (app, trace_id: String, groups: Vec<WeatherGroup>) -> Result<WeatherDocumentView, String>` | Valide (**crans 1–10 uniques**, prénom non vide et présent dans `capitaines.json`, `HH:MM`, vitesse positive, source `main`/`alternative`) et écrit `groupes.json` sans modifier les journées. |
| `weather_captains_load` | `async (app, trace_id: String) -> Result<Vec<String>, String>` | Liste JSON des prénoms de capitaine autorisés ; amortie depuis les groupes si `capitaines.json` n'existe pas. |
| `weather_captains_save` | `async (app, trace_id: String, captains: Vec<String>) -> Result<Vec<String>, String>` | Enregistre la liste des prénoms ; refuse de retirer un prénom utilisé par un groupe. |
| `weather_fetch_day` | `async (app, trace_id: String, variant: String, date: String, timezone: String) -> Result<WeatherDocumentView, String>` | Purge les anciennes journées, échantillonne le GPX (5 km + sommets), interroge Open-Meteo, écrit `weather_YYYYMMDD.json` et met à jour `weather_updated_at`. |
| `weather_profile` | `async (app, trace_id: String, date: String, group_id: u8) -> Result<WeatherProfile, String>` | Calcule le profil : horaire linéaire, interpolation distance/temps, points tous les 500 m, marqueurs 5 km et sommets, relief altimétrique lissé (`elevationProfile`). Aucun accès réseau. Refuse un GPX dont l'empreinte ne correspond plus aux prévisions. |

**Types** : `WeatherGroup` (`id`, `captain`, `departure`, `speedKmh`,
`variant`), `WeatherSourceSummary` (`fetchedAt`, `timezone`,
`utcOffsetSeconds`, `model`, `sampleCount`) et `WeatherDaySummary` (`date`,
`main`, `alternative`). Les noms sont en camelCase dans les échanges IPC.

`weather_profile` renvoie `WeatherProfile` : `traceId`, `groupId`, `date`,
`variant`, `departureLocal`, `timezone`, `utcOffsetSeconds`, `departureUtcMs`,
`totalDistanceM`, `points` et `elevationProfile`. Chaque point porte sa
distance, son temps écoulé, son horaire local et UTC, son indicateur de
marqueur 5 km, son indicateur `summit`, son altitude, la température, le vent,
les rafales, la direction, les précipitations, la couverture nuageuse et le
code WMO. `elevationProfile` est le relief lissé de `altimetrie.json` à sa
résolution native, projeté sur la distance du profil météo.

### Pauses caméra (`trace_pauses.rs`)

> Pauses de la vue d'édition caméra : arrêts du parcours avec une durée
> (0 = infinie) et un état caméra propre (`lng`, `lat`, `zoom`, `bearing`,
> `pitch`). Un seul fichier `pauses.json` par source, **indépendant du ratio**
> 16:9 / 4:3, dans le dossier de la trace ou son sous-dossier `alternative/`.
> Écriture atomique tmp + rename.

| Commande | Signature Rust | Retour |
|---|---|---|
| `save_pauses` | `async (app, trace_id: String, pauses_json: Value, variant: Option<String>) -> Result<(), String>` | Sauvegarde le `PauseSet` complet dans `traces/{trace_id}/pauses.json` (ou `alternative/pauses.json` pour la variante) ; écriture atomique. Pour l'alternative, exige un GPX publié. |
| `get_pauses` | `async (app, trace_id: String, variant: Option<String>) -> Result<Option<Value>, String>` | Charge les pauses persistées d'une source. Retourne `None` si le fichier est absent. |
| `delete_pauses` | `async (app, trace_id: String, variant: Option<String>) -> Result<(), String>` | Supprime `pauses.json` de la source demandée (tolérant si absent). |

### Étiquettes (`trace_labels.rs`)

> Étiquettes SVG posées sur le parcours de la vue d'édition : ancre, fenêtre
> de pré/post-visualisation, orientation de la queue et zoom de rendu. Un seul
> fichier `labels.json` par source, **indépendant du ratio** 16:9 / 4:3, dans
> le dossier de la trace ou son sous-dossier `alternative/`. Écriture atomique
> tmp + rename.

| Commande | Signature Rust | Retour |
|---|---|---|
| `save_labels` | `async (app, trace_id: String, labels_json: Value, variant: Option<String>) -> Result<(), String>` | Sauvegarde le `LabelSet` complet dans `traces/{trace_id}/labels.json` (ou `alternative/labels.json` pour la variante) ; écriture atomique. Pour l'alternative, exige un GPX publié. |
| `get_labels` | `async (app, trace_id: String, variant: Option<String>) -> Result<Option<Value>, String>` | Charge les étiquettes persistées d'une source. Retourne `None` si le fichier est absent. |
| `delete_labels` | `async (app, trace_id: String, variant: Option<String>) -> Result<(), String>` | Supprime `labels.json` de la source demandée (tolérant si absent). |

### Dossiers d'étiquettes SVG (`etiquettes_catalog.rs`)

> Fusionne les SVG livrés avec l'application (`{resource_dir}/etiquettes/`,
> lecture seule) et ceux du dossier utilisateur
> (`{app_data_dir}/../com.jean-marc.baubet.visugps2/etiquettes/`, créé au
> besoin). À chemin relatif identique, le fichier utilisateur gagne. Toutes
> les variantes `*__center.svg` sont listées, **y compris les `km-*`** (le
> sélecteur manuel les filtre ; le paramétrage des étiquettes de distance les
> utilise comme modèle). Les sous-dossiers sont parcourus récursivement.

| Commande | Signature Rust | Retour |
|---|---|---|
| `get_etiquettes_catalog` | `async (app) -> Result<EtiquettesCatalog, String>` | Catalogue fusionné : `folders` (sous-dossiers relatifs, racine vide comprise) et `labels` (`folder`, `base`, `svg` de la variante center). |
| `get_etiquette_svg` | `async (app, folder: String, base: String, orientation: String) -> Result<String, String>` | Contenu SVG d'une variante (`center`/`left`/`right`), dossier utilisateur prioritaire, repli sur `center` si la variante manque. Refuse les chemins absolus ou de traversée. |

### Trace alternative (`gpx_alternative/commands.rs`)

> Trace dérivée d'une trace principale `clean`, stockée dans son sous-dossier
> `traces/{trace_id}/alternative/`. L'état éditable (`alternative.json`) réutilise
> les types de l'audit (`AuditPoint`, `TraceEdit`) ; les commandes d'édition de
> l'audit s'y appliquent sans traduction. La méta `alternative` du registre porte
> la distance et le D+ publiés ainsi que les états des analyses alternatives.

| Commande | Signature Rust | Retour |
|---|---|---|
| `alternative_open` | `async (app, trace_id: String) -> Result<AlternativeStateView, String>` | Relit l'état alternatif, ou construit la base depuis le GPX principal sur disque (aucune écriture). Refuse une trace principale non `clean`. |
| `alternative_save_state` | `async (app, trace_id: String, points: Vec<AuditPoint>, edits: Vec<TraceEdit>) -> Result<AlternativeStateView, String>` | Écrit `traces/{trace_id}/alternative/alternative.json` (écriture atomique) et crée/met à jour la méta `alternative` du registre. Refuse d'effacer la dernière modification d'une alternative publiée. |
| `alternative_write_gpx` | `async (app, trace_id: String) -> Result<AlternativeWriteResult, String>` | Publie `traces/{trace_id}/alternative/alternative.gpx` depuis l'état persisté (entête du GPX principal, marqueur `<alternative>`, sans `.orig`), régénère `trace.geojson`, supprime analyses et keyframes alternatifs et pose `publishedAt`/`publishedStateHash` ainsi que la méta. Refuse une alternative sans modification. |
| `alternative_shared_elements` | `async (app, trace_id: String) -> Result<SharedElements, String>` | Montées, groupes de tunnels et segments Multiride de l'alternative **identiques** à ceux de la principale. L'appariement utilise la **clé d'origine** de chaque élément (calculée à la détection, conservée par les éditions) ; les fichiers antérieurs sans clé retombent sur la comparaison des **deux extrémités à 1 m près**, en coordonnées résolues sur les traces (jamais en kilomètres). Ces éléments sont verrouillés dans les vues de l'alternative : validation et modifications héritées de la principale. Lecture seule et tolérante : une analyse absente donne un ensemble vide. |
| `alternative_sync` | `async (app, trace_id: String) -> Result<SyncReport, String>` | Rejoue la synchronisation **principale → alternative** (clés d'origine, bornes projetées par coordonnées). Commande défensive appelée à l'ouverture des vues de l'alternative ; best-effort par module, compteurs dans `SyncReport` (montées, tunnels, segments Multiride). |
| `alternative_keyframe_mapping` | `async (app, trace_id: String, raccord_m: u32) -> Result<KeyframeMappingReport, String>` | Cartographie **en lecture seule** les portions de trace communes à la principale et à l'alternative, à l'échelle des keyframes : chaque segment entre deux keyframes principales est projeté en **coordonnées** sur le GPX alternatif (tolérance 1 m, progression monotone), puis les extrémités intérieures de chaque plage sont rognées de `raccord_m`. Retourne, par ratio, les plages communes et les plages **retenues** pour l'héritage. |
| `alternative_sync_keyframes` | `async (app, trace_id: String, raccord_m: u32) -> Result<KeyframeSyncReport, String>` | Aligne les keyframes de l'alternative sur ceux de la principale **hors zones de raccord** : caméra et verrou de validation recopiés aux distances de l'alternative, `inherited`/`inheritedFromDistance` posés, keyframes propres remplacés conservés dans `displacedKeyframes`. Sur une partie commune, la principale fait foi : un verrou local est remplacé ; seuls les keyframes détachés (`localOverride`) sont préservés. Idempotente à `raccord_m` constant ; réécriture atomique. Tolérante : une source absente donne un ratio `available = false`. |
| `alternative_delete` | `async (app, trace_id: String) -> Result<(), String>` | Supprime le dossier `alternative/` (état, GPX, analyses, keyframes) et la méta du registre. Tolérant si absent. |

**Type `AlternativeStateView`** : `traceId`, `points`, `edits`, `distanceM`,
`dplusM` (D+ brut estimé), `publishedAt` (`null` tant que le GPX n'est pas
publié) et `needsPublish` (l'état diffère du GPX publié).

**Type `AlternativeWriteResult`** : `publishedAt`, `distanceM` (stats du GPX
publié), `dplusM` (`null` tant que l'altimétrie alternative n'est pas générée)
et `needsPublish` (`false` après une publication réussie).

**Type `SharedElements`** : `climbIds` (identifiants des montées alternatives
partagées), `tunnelGroupKeys` (clés des groupes de tunnels alternatifs
partagés, `groupId` ou `id` pour un tunnel isolé) et `multirideSegmentKeys`
(clés des segments Multiride alternatifs partagés).

**Type `SyncReport`** : `climbsUpdated`, `climbsRemoved`, `tunnelsUpdated`,
`tunnelsRemoved`, `multirideUpdated`, `multirideRemoved` — compteurs de la
synchronisation principale → alternative.

### Client hermes (`hermes/commands.rs`)

> Client du serveur `hermes` (Tailscale). L'adresse est lue dans
> `Hermes.Connexion.baseUrl` ; défaut du schéma
> `http://100.118.62.10:9000/api/v1` (les tests peuvent pointer vers
> `100.118.62.12` via ce paramètre).
> **Toutes les requêtes HTTP vivent en Rust** : `hermes-api` n'expose pas de
> middleware CORS et le réveil WoL exige un socket UDP. Le frontend ne fait
> jamais de `fetch` et ne stocke ni n'envoie de `X-Admin-Token`.
>
> Politique de reprise : trois tentatives (backoff 1 s, 2 s) sur les erreurs
> réseau et les 5xx des routes **idempotentes** (`GET`, `DELETE`). Les `POST`
> ne sont jamais rejoués : `POST /datasets` crée un dataset, un rejeu
> produirait un doublon. Les erreurs sont préfixées par un code machine
> (`HERMES_OFFLINE: …`) que le store exploite pour choisir le message et
> l'action.

| Commande | Signature Rust | Retour |
|---|---|---|
| `hermes_ping` | `async (app) -> Result<HermesStatusResponse, String>` | `GET /ping` : teste l'**API** (le service), timeout 2 s, sans reprise. Exécuté en permanence par le moniteur (`Hermes.Connexion.pingApiSec`, 3–60 s, défaut 10 s). |
| `hermes_system_ping` | `async (app) -> Result<HermesStatusResponse, String>` | Ping **ICMP** de l'hôte de `Hermes.Connexion.baseUrl` (machine/réseau), indépendant de l'API. Appelé **uniquement quand le ping API échoue** (levée de doute service/serveur) et pendant le réveil. |
| `hermes_ors_health` | `async (app) -> Result<HermesStatusResponse, String>` | `GET {orsBaseUrl}/health`, timeout 2 s. |
| `hermes_ors_directions` | `async (app, profile: String, coordinates: Vec<[f64; 2]>) -> Result<serde_json::Value, String>` | `POST {orsBaseUrl}/directions/{profile}/geojson` : calcul d'itinéraire (Audit / routage), avec `elevation: true`. |
| `hermes_ors_snap` | `async (app, profile: String, lon: f64, lat: f64) -> Result<Option<OrsSnapResult>, String>` | `POST {orsBaseUrl}/snap/{profile}` : aimante un point sur le réseau routier (`locations[0].location`, distance d'accroche). Optionnel : indisponibilité ou point hors couverture → `None`, le clic d'origine est conservé. |
| `hermes_wake` | `async (app) -> Result<HermesWakeResult, String>` | Envoie le paquet magique WoL trois fois (UDP). Une trame est envoyée **systématiquement au lancement** de l'application ; le polling de disponibilité est piloté par le store. |
| `hermes_list_datasets` | `async (app) -> Result<Vec<HermesDataset>, String>` | `GET /datasets`. |
| `hermes_get_dataset` | `async (app, dataset_id: String) -> Result<HermesDataset, String>` | `GET /datasets/{id}` (polling de build). |
| `hermes_get_serving` | `async (app) -> Result<HermesServingStatus, String>` | `GET /serving` : dataset servi et état de l'instance ORS (`none`, `waiting`, `starting`, `active`, `stopped`, `failed`). |
| `hermes_set_serving` | `async (app, dataset_id: String) -> Result<(), String>` | `PUT /serving/{id}` : persiste la sélection côté serveur et démarre ORS lorsqu'il est exploitable. La réponse n'est pas interprétée. |
| `hermes_clear_serving` | `async (app) -> Result<(), String>` | `DELETE /serving` : arrête ORS et efface la sélection. |
| `hermes_create_dataset` | `async (app, name: Option<String>, zones: Vec<String>) -> Result<HermesIdStatus, String>` | `POST /datasets` (202). Zones uniquement : liste non vide, nombre ≤ `Hermes.Limites.maxPolygonesParDataset` et surface cumulée ≤ `Hermes.Limites.surfaceMaxDatasetKm2`. |
| `hermes_delete_dataset` | `async (app, dataset_id: String) -> Result<(), String>` | `DELETE /datasets/{id}` (204). Irréversible. |
| `hermes_aux_status` | `async (app, dataset_id: String) -> Result<HermesAuxStatus, String>` | `GET /datasets/{id}/aux` : artefacts communes/tunnels/mm, `preparing`, `lastError`, index en mémoire. |
| `hermes_prepare_aux` | `async (app, dataset_id: String, force: bool) -> Result<HermesAuxPrepareResponse, String>` | `POST /datasets/{id}/aux/prepare` (200/202) : lance la génération des artefacts aux (communes, tunnels, mm) en tâche de fond. Seul `force` est accepté par le contrat v1.9. Le store suit ensuite `GET /aux`. |
| `hermes_list_instances` | `async (app) -> Result<Vec<HermesIdStatus>, String>` | `GET /instances` (0 ou 1 instance). |
| `hermes_start_instance` | `async (app, dataset_id: String) -> Result<HermesIdStatus, String>` | `POST /instances/{id}/start` (`starting` ≠ `ready`). |
| `hermes_stop_instance` | `async (app, dataset_id: String) -> Result<HermesIdStatus, String>` | `POST /instances/{id}/stop` : arrête ORS et décharge les index communes/tunnels. |
| `hermes_list_regions` | `async (app) -> Result<Vec<HermesRegion>, String>` | `GET /regions` — lecture seule, le CRUD des régions est admin. |
| `hermes_list_polygons` | `async (app) -> Result<Vec<HermesPolygon>, String>` | `GET /polygons`. |
| `hermes_get_polygon` | `async (app, polygon_id: String) -> Result<HermesPolygon, String>` | `GET /polygons/{id}`. |
| `hermes_create_polygon` | `async (app, id: String, name: String, description: Option<String>, geometry: Value) -> Result<HermesPolygon, String>` | `POST /polygons` (201). `id` slug, `index` réservé ; géométrie `Polygon` uniquement ; surface ≤ `Hermes.Limites.surfaceMaxPolygoneKm2`. |
| `hermes_update_polygon` | `async (app, polygon_id: String, name: String, description: Option<String>, geometry: Value) -> Result<HermesPolygon, String>` | `PUT /polygons/{id}` (200), remplacement complet ; même contrôle de surface. |
| `hermes_delete_polygon` | `async (app, polygon_id: String) -> Result<(), String>` | `DELETE /polygons/{id}` (204). |

La couleur des polygones n'est plus gérée : le champ `color` a disparu du
payload v1.9 et n'est donc plus envoyé. Il reste toléré en lecture dans
`HermesPolygon` (champ serveur hérité) pour les réponses antérieures.

**Types IPC** (camelCase côté frontend, alias snake_case à la lecture) :

- `HermesStatusResponse` : `{ status }`.
- `HermesDataset` : `id`, `regions`, `zones`, `createdAt`, `status`, `state`, `stateLabel`, `phase`, `artifacts` (`pbf`, `ors`, `communes`, `tunnels`, `mm`), `runId`, `sizeBytes`, `orsVersion`, `stale`, `lastLogTail`.
- `HermesServingStatus` : `datasetId`, `state` (`none`, `waiting`, `starting`, `active`, `stopped`, `failed`), `stateLabel`, `datasetState`, `since`, `reason`.
- `HermesIdStatus` : `{ id, status }` (création de dataset, instances ORS).
- `HermesRegion` : `id`, `bbox`, `hasPoly`, `geojson`, `geofabrikId`, `updatedAt`.
- `HermesAuxPrepareResponse` : `datasetId`, `status`, `startedAt`, `message`.
- `HermesPolygon` : `id`, `name`, `description`, `color`, `geometry`, `bbox`, `createdAt`, `updatedAt`, `revision`.
- `HermesAuxStatus` : `datasetId`, `communes`, `tunnels`, `mm`, `preparing`, `startedAt`, `lastError`, `loadedInMemory`, `activeDataset` ; chaque artefact porte `name`, `exists`, `sizeBytes`, `modifiedAt`.
- `HermesWakeResult` : `sent`, `address`, `mac`, `port`.

**Codes d'erreur** (préfixe de la chaîne `Result::Err`) :

- `HERMES_OFFLINE` : connexion refusée, DNS, Tailscale absent.
- `HERMES_TIMEOUT` : délai dépassé.
- `HERMES_NOT_FOUND` : dataset/polygone/route inconnu (404 générique).
- `HERMES_NOT_PREPARED` : artefacts aux absents (réservé aux détections, étapes 2 et 3).
- `HERMES_NO_DATASET` : aucun dataset actif (réservé aux détections).
- `HERMES_CONFLICT` : build ORS ou préparation aux en cours (409).
- `HERMES_FORBIDDEN` : action réservée à l'administrateur (401/403).
- `HERMES_INVALID` : payload invalide (400/405/422) ou validation locale.
- `HERMES_SERVER` : erreur interne ou réponse illisible (500).

### Tailscale (`tailscale/commands.rs`)

> Pilotage du client Tailscale local, dont dépend la joignabilité du serveur
> `hermes`. Le frontend ne lance aucun processus : les commandes exécutent le
> CLI en Rust (`status --json`, `up`, `down`). Chemins candidats macOS
> (`/Applications/Tailscale.app/Contents/MacOS/Tailscale`, Homebrew,
> `/usr/local/bin`, puis `PATH`) et Windows
> (`C:\Program Files\Tailscale\tailscale.exe`, puis `PATH`) ; le binaire du
> bundle macOS reçoit `TAILSCALE_BE_CLI=1`. Les erreurs des actions sont
> préfixées `TAILSCALE_NOT_INSTALLED`, `TAILSCALE_LOGIN_REQUIRED`,
> `TAILSCALE_TIMEOUT` ou `TAILSCALE_FAILED`.

| Commande | Signature Rust | Retour |
|---|---|---|
| `tailscale_status` | `async () -> Result<TailscaleStatus, String>` | Sonde `tailscale status --json`. Ne rend jamais d'erreur : un CLI introuvable donne `installed = false`. `running` vaut vrai seulement si `BackendState == "Running"`. |
| `tailscale_start` | `async () -> Result<TailscaleStatus, String>` | Lance `tailscale up` (30 s max) si l'état n'est pas `Running`, puis re-sonde. `TAILSCALE_LOGIN_REQUIRED` quand une authentification est nécessaire (`NeedsLogin`). |
| `tailscale_stop` | `async () -> Result<TailscaleStatus, String>` | Lance `tailscale down` (15 s max), puis re-sonde. Idempotent si la machine est déjà déconnectée. |
| `tailscale_peers` | `async () -> Result<TailscalePeersPayload, String>` | Lit `status --json` et rend l'IP du poste (`selfIp`, `selfHostname`) et les pairs du tailnet (`ip`, `hostname`, `dnsName`, `os`, `online`). Utilisé par le dialogue d'appairage de la télécommande ; liste vide si le CLI ne répond pas. |

**Type IPC** : `TailscaleStatus` : `installed` (bool), `running` (bool),
`backendState` (`Running`, `Stopped`, `NeedsLogin`, `NoState`…), `version`
(chaîne ou `null`).

**Type IPC** : `TailscalePeersPayload` :
```rust
pub struct TailscalePeer {
    pub ip: String,             // première IPv4 du pair (100.x.y.z)
    pub hostname: String,
    pub dns_name: Option<String>,
    pub os: Option<String>,
    pub online: bool,
}
pub struct TailscalePeersPayload {
    pub self_ip: Option<String>,
    pub self_hostname: Option<String>,
    pub self_dns_name: Option<String>,   // nom MagicDNS complet, sans point final
    pub peers: Vec<TailscalePeer>,
}
```

### Télécommande (`remote/commands.rs`)

> Serveur HTTP/HTTPS local (Axum) joignable via le tailnet, qui sert une page
> device statique (`src-tauri/remote/`) et relaie les commandes vers la vue
> Édition caméra. Le serveur écoute sur `0.0.0.0:{port}` (défaut 17890) et
> filtre toutes les routes `/api/*` par une liste blanche de 5 adresses au plus.
> Configuration persistée dans `remote.json` (dossier du mode actif) :
> `{ port, authorized_ips, auto_start, https }`. En HTTPS, le certificat est
> émis par `tailscale cert` pour le nom MagicDNS du poste et stocké dans
> `<mode>/remote-tls/` (renouvelé après 60 jours).

| Commande | Signature Rust | Retour |
|---|---|---|
| `remote_status` | `async (manager) -> Result<RemoteStatus, String>` | État de la liaison pour l'icône : serveur actif, port, IP du poste, adresses autorisées, période de heartbeat, devices vus récemment, mode HTTPS, URL réelle, expiration et erreur de certificat. |
| `remote_start` | `async (app, manager) -> Result<(), String>` | Démarre le serveur sur le port configuré (idempotent, TLS si possible). |
| `remote_stop` | `async (manager) -> Result<(), String>` | Arrête le serveur (la configuration est conservée). |
| `remote_refresh_certificate` | `async (app, manager, force?) -> Result<RemoteStatus, String>` | Réémet le certificat TLS (`tailscale cert`), redémarre le serveur et rend l'état à jour. `force = true` (défaut) réémet même si le certificat est frais. |
| `remote_set_port` | `async (app, manager, port) -> Result<(), String>` | Valide le port (1024–65535), redémarre le serveur et persiste. En cas d'échec (port occupé), l'ancien service est remis en route. |
| `remote_get_qr` | `async (manager) -> Result<QrPayload, String>` | Rend l'URL + le SVG du QR : `https://{dns}:{port}/` si le serveur est en TLS, sinon `http://{ip}:{port}/`. `REMOTE_NO_TAILSCALE_DNS` / `REMOTE_NO_TAILSCALE_IP` si l'adresse manque. |
| `remote_add_ip` | `async (manager, ip) -> Result<Vec<String>, String>` | Autorise une adresse (max 5, idempotent) et rend la liste. `REMOTE_WHITELIST_FULL`, `REMOTE_INVALID_IP`. |
| `remote_remove_ip` | `async (manager, ip) -> Result<Vec<String>, String>` | Retire une adresse, déconnecte le device associé et rend la liste. |
| `remote_kick_device` | `async (manager, ip) -> Result<(), String>` | Déconnecte un device sans toucher à la liste blanche. |
| `remote_push_event` | `async (manager, key, value) -> Result<(), String>` | Met à jour l'état miroir et diffuse `{ key, value }` en SSE (instantané d'édition poussé par le desktop). |

**Type IPC** : `RemoteStatus` :
```rust
pub struct RemoteDevice {
    pub ip: String,
    pub connected: bool,                 // au moins un flux SSE ouvert
    pub last_heartbeat_ago_ms: Option<u64>,
}
pub struct RemoteStatus {
    pub running: bool,
    pub port: u16,
    pub server_ip: Option<String>,
    pub authorized_ips: Vec<String>,
    pub heartbeat_interval_ms: u64,      // 2000 ms
    pub devices: Vec<RemoteDevice>,
    pub https: bool,                     // serveur courant en TLS
    pub https_enabled: bool,             // HTTPS demandé dans remote.json
    pub url: Option<String>,             // https://dns:port/ ou http://ip:port/
    pub cert_expires_at: Option<String>, // RFC 3339 (approché)
    pub cert_error: Option<String>,      // REMOTE_TLS_*
}
```

**Type IPC** : `QrPayload` : `svg` (SVG généré par Rust) et `url`
(`http://{ip}:{port}/`).

**Routes HTTP servies par le serveur** :

| Méthode | Route | Rôle |
|---|---|---|
| GET | `/` (+ `/styles.css`, `/app.js`) | Page device embarquée (`rust-embed`). |
| GET | `/api/state` | `{ ip, heartbeatIntervalMs, state }` — état initial du device. |
| GET | `/api/events` | Flux SSE descendant (`data: {"key":"app_state","value":…}`), keepalive 5 s. |
| POST | `/api/message` | `CommunicationMessage { type, key, value }` : heartbeat interne ou événement Tauri. |
| POST | `/api/disconnect` | Déconnecte le device appelant (diffuse `{"key":"disconnect","value":ip}`). |
| GET | `/api/health` | `ok` (sonde locale). |

**Événements Tauri** :
- `tailremote:message_received` — message montant d'un device (`CommunicationMessage`) ;
- `tailremote:devices_changed` — connexion/déconnexion (le frontend rafraîchit `remote_status` et pousse l'instantané).

### Informations de circuit (`trace_info.rs`)

> Agrégation **en lecture seule** des artefacts d'une trace pour le volet Info
> de la carte (`Circuit.vue`). Une seule commande évite de transférer les
> archives complètes : audit (compteurs AR), multiride (segments jugés),
> altimétrie (montées et profil réduit à ~120 points) et communes (nombre de
> communes distinctes). Chaque bloc est `null` quand le fichier correspondant
> est absent ou illisible.

| Commande | Signature Rust | Retour |
|---|---|---|
| `get_trace_info` | `async (app, trace_id: String) -> Result<TraceInfo, String>` | Synthèse du circuit : `audit` (`arTotal`, `arTreated`, `arPending`, `rpTotal`, `rpTreated`, `rpPending`, `updatedAt`), `multiride` (`segmentsTotal`, `segmentsTreated`, `segmentsPending`, `updatedAt`), `altimetrie` (`simpleClimbs`, `mergedClimbs`, `separatedClimbs`, `validated`, `updatedAt`, `profile`, `climbs`, `altMinM`, `altMaxM`, `totalDistanceM`) et `communes` (`communeCount`). |

### Audit GPX (`gpx_audit/commands.rs`)

> Le module Audit GPX **remplace** l'ancien module Nettoyage. Il détecte deux
> familles d'anomalies sur la trace consolidée : les **aller-retours** ponctuels
> (AR — rebonds, aiguilles de traceur) et les **boucles de giratoire** (RP — 270°,
> 360° et plus). Les corrections disponibles sont la **suppression de points**, le
> **routage OpenRouteService** et le marquage en **faux positif**, chacune
> annulable par anomalie. Une trace n'est **valide** que si elle est auditée
> (`audit_status = "clean"`) ; elle est sinon redirigée vers la vue `/audit`.
>
> **L'état de travail est archivé sur disque** (`traces/{trace_id}/audit.json`,
> avenant à la décision 6) : l'archive est **créée dès l'import d'une trace
> `needs_review`** avec le résultat de la détection qui a posé ce statut, puis
> réécrite par `audit_save_state` après **chaque** traitement. L'archive sert la
> **reprise** d'une session interrompue et la **consultation** d'un audit
> appliqué (lecture seule, sans annulation possible). Elle est relue par
> `audit_load_archive`, avec repli silencieux sur la détection si elle est
> absente ou inexploitable. Voir
> [DATA_STORAGE.md](./DATA_STORAGE.md#traces-trace_idauditjson--archive-daudit).
>
> Les commandes `audit_map_overlay`, `audit_delete_preview`,
> `audit_routes_identical` sont **pures** (aucun accès disque, aucun `AppHandle`) :
> ce sont des calculs délégués au backend parce qu'ils sont métriques.

| Commande | Signature Rust | Retour |
|---|---|---|
| `audit_run_detection` | `async (app, trace_id: String, params: AuditParams) -> Result<AuditDetectionResult, String>` | Charge le GPX de la trace, **consolide** les points (seuil `Audit.Consolidation.seuil`), exécute `detect_ar` puis `detect_rp` et retourne la trace de travail (`points`), les findings et la distance totale. Aucune persistance. Seule commande à lire le GPX. |
| `audit_map_overlay` | `(points: Vec<AuditPoint>, findings: Vec<Finding>, close_m: f64) -> Result<Vec<FindingOverlay>, String>` | Éléments de rendu des anomalies : ancres de routage des boucles RP et étiquettes des points. Recalculé à chaque rendu de carte (lazy, à l'image de `rpAnchors` du HTML de référence). |
| `audit_delete_preview` | `(points: Vec<AuditPoint>, finding: Finding, start: usize, end: usize, close_m: f64) -> Result<DeletePreview, String>` | Aperçu **prospectif** d'une suppression entre les deux curseurs `[start, end]` — la trace de travail n'est pas modifiée. Les curseurs **restent** dans la trace : seule la plage strictement entre eux (`[start+1, end−1]`) est supprimée. La plage n'est bornée **qu'à la trace**, pas à l'emprise détectée : elle peut s'étendre jusqu'aux anomalies voisines. Retourne les points stylés (conservé / supprimé), les **tronçons bleus** des conservés, le **tracé gris** des supprimés et le **vecteur jaune** qui les relie. Recalculé à chaque pas de point. |
| `audit_routes_identical` | `(car: Vec<LatLon>, car_distance: f64, bike: Vec<LatLon>, bike_distance: f64) -> bool` | Compare les deux tracés ORS (voiture / vélo) : longueurs à **2 %** près et distance de Hausdorff discrète ≤ **15 m** dans les deux sens. Calcul métrique ; la requête réseau vit dans la composable `useAuditOrs`. |
| `audit_apply_delete` | `(trace_id: String, points, findings, finding_id: String, ds: usize, de: usize, next_point_id: u32) -> Result<AuditState, String>` | Applique la suppression des points `[ds, de]` : retire les points, resynchronise les index, absorbe les findings faux positifs **imbriqués** (garde de nesting) et enregistre l'undo. Retourne l'état d'audit complet. |
| `audit_apply_route` | `(trace_id: String, points, findings, finding_id: String, start: usize, end: usize, coords: Vec<RoutePoint>, profile: String, next_point_id: u32) -> Result<AuditState, String>` | Remplace le segment `[start, end]` par le tracé OpenRouteService `coords` (profil `"car"` / `"bike"`), avec les mêmes resynchronisation, absorption et undo que la suppression. Les `RoutePoint` portent l'**altitude ORS** (troisième coordonnée), conservée sur les points insérés. |
| `audit_mark_fp` | `(findings: Vec<Finding>, finding_id: String) -> Result<Vec<Finding>, String>` | Marque une anomalie en **faux positif** (`status = Fp`). Refuse si elle est déjà `Fp`. |
| `audit_unmark_fp` | `(findings: Vec<Finding>, finding_id: String) -> Result<Vec<Finding>, String>` | Symétrique de `audit_mark_fp` : repasse une anomalie `Fp` en `Pending`. |
| `audit_undo_correction` | `(trace_id: String, points, findings, finding_id: String) -> Result<AuditState, String>` | Annule la correction portée par une anomalie (restaure les points d'origine, retire les points insérés, réintègre les faux positifs absorbés). |
| `audit_apply_edit` | `(trace_id: String, points, findings, edits: Vec<TraceEdit>, payload: ApplyEditPayload) -> Result<AuditEditState, String>` | Applique une **édition de trace** (déport du départ/arrivée ou portion) : remplace la plage, insère un bloc de points à ids stables, crée le `TraceEdit` (segments, ancres, undo). Refuse un recouvrement d'anomalie encore à traiter et absorbe les faux positifs recouverts. Retourne `{ points, findings, edits }`. |
| `audit_reroute_segment` | `(trace_id: String, points, findings, edits: Vec<TraceEdit>, edit_id: String, segment_index: usize, profile: EditProfile, coords: Vec<RoutePoint>) -> Result<AuditEditState, String>` | Remplace les points internes d'un segment : tracé ORS (voiture/vélo, avec altitude) ou ligne brisée **manuelle** (sommets). Met à jour le profil, les ids insérés et le compteur de ré-routages (profils ORS seulement). |
| `audit_undo_edit` | `(trace_id: String, points, findings, edits: Vec<TraceEdit>) -> Result<AuditEditState, String>` | Défait la **dernière** édition : retire ses points insérés, restaure les points remplacés à hauteur de ses ancres et restitue les faux positifs absorbés. |
| `audit_remove_edit` | `(trace_id: String, points, findings, edits: Vec<TraceEdit>, edit_id: String) -> Result<AuditEditState, String>` | Supprime une édition appliquée, même si elle n'est pas la dernière (restauration par ancres conservées). Refusée si une autre modification s'appuie sur ses points insérés. |
| `audit_validate` | `async (app, trace_id: String, points: Vec<AuditPoint>, findings: Vec<Finding>) -> Result<TraceMetadata, String>` | **Point de non-retour.** Refuse tant qu'un finding est `pending`. Réécrit le GPX (backup `{filename}.gpx.orig` posé **une seule fois**, jamais écrasé), régénère geojson/stats/hash et pose `audit_status = "clean"` **et** `audit_archived = true`. Le GPX est écrit **avant** `traces.json` : un échec de réécriture laisse le statut intact. Le store supprime ensuite les keyframes des deux ratios (`delete_keyframes`) : la géométrie a changé, l'édition caméra est invalidée. |
| `audit_save_state` | `async (app, trace_id: String, params: AuditParams, total_distance_m: f64, points: Vec<AuditPoint>, findings: Vec<Finding>, edits: Option<Vec<TraceEdit>>, validated: bool) -> Result<String, String>` | Écrit l'**archive d'audit** (`traces/{trace_id}/audit.json`, écriture atomique) et retourne son horodatage. Appelée après la détection depuis la vue (`validated = false`) puis après **chaque** traitement ou édition (`edits` omis → liste vide, compatibilité) ; `validated = true` après une validation réussie. L'archive d'import d'une trace `needs_review` est écrite séparément, par `write_import_audit_archive`. Les aperçus (poignées de correction) ne l'appellent jamais. |
| `audit_load_archive` | `async (app, trace_id: String) -> Result<Option<AuditArchive>, String>` | Relit l'archive d'une trace : `null` si elle est absente, illisible, d'une version inconnue ou rattachée à une autre trace — l'appelant retombe alors sur `audit_run_detection`. Sert la reprise d'une session interrompue (archive créée à l'import ou après une détection) et la consultation d'un audit appliqué — verrouillée ou modifiable selon `Audit.Application.seuilVerrouEdition`, décidé côté front. |
| `audit_discard` | `async (app, trace_id: String) -> Result<(), String>` | Supprime l'**archive de travail** (`audit.json`) d'une trace **sans audit appliqué** ; no-op silencieux si le registre porte `audit_archived = true` (l'archive d'un audit appliqué est une pièce de consultation). Appelée à la sortie de la vue Audit quand une session propre n'a laissé aucun travail — une modification ajoutée puis supprimée, par exemple. |
| `audit_revert` | `async (app, trace_id: String) -> Result<TraceMetadata, String>` | Repasse une trace `clean` à `needs_review` et invalide les analyses calculées sur le GPX appliqué : supprime `communes.json`, `altimetrie.json` et `tunnels.json`, repose `communes_status = "none"`, `altimetrie_validated = false` (compteurs de montées, y compris validées, et D+ à `null`) et `tunnels_status` / `tunnels_count` / `tunnels_validated_count` à `null`. Conserve `audit_archived`, `multiride_*`, stats, hash et keyframes (l'édition 3D est bloquée par le statut). Appelée à la sortie de la vue Audit quand des anomalies restent à traiter sur une trace déjà validée. |

**Type `AuditParams`** (miroir TS `AuditParams` dans `src/stores/audit.ts`) — assemblé par la vue depuis les réglages `Audit.*` :
```rust
pub struct AuditParams {
    pub consol_m: f64,   // Audit.Consolidation.seuil      (défaut 0.5 m)
    pub tol_deg: f64,    // Audit.AR.toleranceDeg          (défaut 20°)
    pub pair_m: f64,     // Audit.AR.seuilPaireM           (défaut 50 m)
    pub maxpairs: u32,   // Audit.AR.maxPaires             (défaut 5)
    pub seg_m: f64,      // Audit.AR.branchesMaxM          (défaut 200 m)
    pub close_m: f64,    // Audit.RP.seuilFermetureM       (défaut 15 m)
    pub angle_deg: u32,  // Audit.RP.angleMinDeg           (défaut 270°)
}
```

**Type `AuditPoint`** — point de la trace de travail, identifié par un **id stable** (et non par son index) :
```rust
pub struct AuditPoint {
    pub id: u32,           // id stable, jamais réutilisé (next_point_id)
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
}
```

**Type `Finding`** — une anomalie détectée. Les index `peak` / `pairs` / `parts` / `core_ids` / `zone_ids` sont exprimés **dans l'espace de la trace de travail courante** (invariant C4) ; les `*_ids` sont les identifiants **stables** qui survivent à une suppression :
```rust
pub struct Finding {
    pub id: String,                    // "ar-1", "rp-2", …
    pub kind: FindingKind,             // Ar | Rp
    pub label: String,
    pub summary: String,
    pub peak: usize,                   // index du sommet
    pub peak_id: u32,
    pub pairs: Vec<FindingPair>,       // paires miroir (aid, bid, a, b, d)
    pub pair_idx: Vec<usize>,          // [a1, b1, a2, b2, …]
    pub ecart: Option<f64>,            // écart de cap (AR)
    pub total_angle: Option<i32>,      // angle cumulé signé (RP)
    pub turn_text: Option<String>,     // « 1 tour », « 3/4 de tour »…
    pub core_ids: Vec<u32>,
    pub zone_ids: Vec<u32>,
    pub ctx_ids: FindingContextIds,
    pub ctx: FindingContext,
    pub parts: Vec<FindingPart>,       // segments colorés (PartRole)
    pub status: FindingStatus,         // Pending | Corrected | Fp
    pub correction: Option<CorrectionType>,  // Delete | Route | Fp
    pub undo: Option<UndoRecord>,      // Delete | Route — pour l'annulation
}
```

**Types `AuditState` et `AuditDetectionResult`** — respectivement l'état de travail retourné par les commandes de correction, et le résultat de la détection initiale :
```rust
pub struct AuditDetectionResult {
    pub trace_id: String,
    pub points: Vec<AuditPoint>,       // trace consolidée (trace de travail initiale)
    pub total_distance_m: f64,
    pub findings: Vec<Finding>,
    pub params: AuditParams,
    pub duration_ms: u64,
}

pub struct AuditState {
    pub points: Vec<AuditPoint>,
    pub findings: Vec<Finding>,
}
```

**Type `AuditArchive`** — l'état de travail persisté dans `traces/{trace_id}/audit.json` (miroir TS `AuditArchive` dans `src/stores/audit.ts`) :
```rust
pub struct AuditArchive {
    pub version: u32,                  // version du format (1) ; autre version → archive ignorée
    pub trace_id: String,
    pub updated_at: String,            // horodatage ISO 8601 UTC de la dernière écriture
    pub validated: bool,               // true après une validation (pièce de consultation)
    pub params: AuditParams,           // paramètres du détecteur ayant produit les findings
    pub total_distance_m: f64,
    pub points: Vec<AuditPoint>,       // trace de travail (espace d'index des findings)
    pub findings: Vec<Finding>,        // statuts, corrections et enregistrements d'annulation
}
```

### Multiride (`gpx_multiride/commands.rs`)

> Le module Multiride détecte les portions de trace **parcourues plusieurs fois**
> — aller-retour sur un tronçon, reconnaissance repassant sur une section, boucle
> locale — et qualifie chaque emprunt par un sens (référence / aller / retour).
> Portage de la spécification « Multi-Sens » : la détection suit l'audit et
> **précède** l'édition caméra.
>
> **L'état complet est écrit sur disque** (`traces/{trace_id}/multiride.json`) :
> ce fichier est à la fois l'état de travail de la vue (ajustements compris), le
> **contrat de sortie** que consommera la Visualisation et le support du verrou.
> Le statut correspondant vit dans le **registre** (`multiride_status`), ce qui
> permet à la carte du circuit de connaître la barrière **sans lire de fichier** :
> tant qu'il vaut `"pending"`, l'édition caméra est inaccessible. Le registre
> porte aussi **`multiride_complete`** : `true` quand chaque segment a reçu un
> verdict, distinct de la validation globale. La carte du circuit colore
> l'icône `mdi-repeat` en vert seulement dans ce cas, en jaune sinon. Voir
> [DATA_STORAGE.md](./DATA_STORAGE.md#traces-trace_idmultiridejson--description-des-passages-multiples).
>
> La détection est aussi **déclenchée automatiquement** : à l'import d'une trace
> sans anomalie, et par `audit_validate` sur le GPX corrigé — en *best-effort*,
> un échec laissant la trace non détectée (donc permissive) plutôt que de faire
> échouer l'import ou l'audit.
>
> **Tout geste invalide la validation de la détection** : elle portait sur un
> état qui n'est plus celui-ci. Les commandes de geste **reposent donc le
> statut** dans le registre, comme la détection et la validation — c'est lui que
> lisent la carte du circuit et le garde-fou de la vue d'édition, et la barrière
> se referme dans la même passe, sans attendre un rechargement. Le fichier,
> lui, est réécrit par chacune.
>
> **Validation automatique** : dès qu'un geste laisse **tous** les segments
> avec un verdict (approuvé ou écarté), le backend pose `valide = true` et
> `multiride_status = "validated"` dans la même écriture. Aucun enregistrement
> global n'est demandé à la sortie de la vue. `get_traces` aligne de la même
> façon les registres antérieurs (`settle_complete_validations`) : une détection
> complète restée `pending` est validée, et une validation globale posée alors
> qu'un segment reste sans verdict est retirée. Un geste ultérieur qui retire un
> verdict repose `pending` et referme la barrière.

> **Variante alternative** : toutes les commandes `multiride_*` acceptent en
> dernier argument `variant: Option<String>`. Avec `"alternative"`, elles lisent
> et écrivent `traces/{trace_id}/alternative/multiride.json`, utilisent le GPX
> alternatif pour la détection, l'édition des bornes et la réinitialisation
> (`source = "alternative.gpx"`), et posent `multirideStatus` /
> `multirideComplete` dans la méta `alternative` — jamais les champs de la
> principale. La publication du GPX alternatif lance cette détection en
> best-effort. La synchronisation principale → alternative recopie les verdicts
> et **aligne le statut alternatif sur la complétude** : tous les segments jugés
> (hérités compris) ⇒ `validated`, sinon `pending`.

| Commande | Signature Rust | Retour |
|---|---|---|
| `multiride_detect` | `async (app, trace_id: String, params: MultirideParams) -> Result<MultirideDetectionResult, String>` | Relit le GPX de la trace, rééchantillonne, apparie les points superposés, assemble les segments et qualifie les sens. Écrit `multiride.json`, pose `multiride_status` (`none` ou `pending`) et retourne l'état, le statut et la durée. Appelée par la vue et par sa relance. |
| `multiride_load` | `async (app, trace_id: String) -> Result<Option<MultirideArchive>, String>` | Relit la description d'une trace : `null` si elle est absente, illisible, d'une version inconnue ou rattachée à une autre trace — la vue relance alors la détection. |
| `multiride_merge_segment` | `async (app, trace_id: String, archive: MultirideArchive, segment: usize) -> Result<MultirideArchive, String>` | Fusionne un segment avec le précédent : emprunts repris dans l'ordre de la trace, fusionnés deux à deux **de même sens** et séparés d'au plus **1 km**. Le premier emprunt devient la référence du segment fusionné, les anciennes références non-tête basculent en « aller ». **Refusé si l'un des deux segments est un faux positif**, et si le segment lui-même en est un. Les emprunts d'avant sont enregistrés (`avant_fusion`) pour rendre la fusion annulable ; le segment fusionné étant un segment **neuf**, il **perd les approbations** des deux camps — la fusion réorganise la détection, elle ne juge pas sa justesse —, approbations que l'annulation restitue. Réécrit le fichier et **repose le statut** — un geste invalide la validation de la détection. |
| `multiride_toggle_fp` | `async (app, trace_id: String, archive: MultirideArchive, segment: usize) -> Result<MultirideArchive, String>` | Marque ou démarque un segment en **faux positif** (exclu de l'export et des kilomètres répétés). Le marquage est **refusé sur un segment fusionné** ; sur un segment approuvé, il passe et **efface l'approbation** — une approbation ne conserve aucune donnée, il n'y a rien à perdre. Réécrit le fichier et **repose le statut**. |
| `multiride_validate_segment` | `async (app, trace_id: String, archive: MultirideArchive, segment: usize) -> Result<MultirideArchive, String>` | **Approuve un segment** dans son état courant : un vrai passage multiple, rien à changer. C'est le geste le plus fréquent, et le seul dont l'annulation ne demande aucune donnée. Refusé sur un segment **écarté** — un segment exclu de l'export ne s'approuve pas —, mais **ouvert sur un segment fusionné** : la fusion réorganise la détection sans juger sa justesse, et le segment fusionné est un segment neuf, à approuver comme les autres. Réécrit le fichier et **repose le statut** : `pending` s'il reste un segment sans verdict, `validated` si ce geste complète l'examen (validation automatique). |
| `multiride_set_passage_bounds` | `async (app, trace_id: String, archive: MultirideArchive, segment: usize, passage: usize, start_point: usize, end_point: usize) -> Result<MultirideArchive, String>` | **Déplace les bornes d'un emprunt** — la référence comme une répétition — sans toucher aux autres. `start_point` / `end_point` sont des numéros de `<trkpt>` (1-based) : la borne vise **un point de la trace**, jamais une coordonnée libre. Le GPX est relu à chaque édition, et les distances cumulées comme les coordonnées des bornes sont recalculées sur la géométrie du fichier — la même métrique que la détection. Les bornes d'avant sont enregistrées à la **première** édition (`bornes_avant`) : c'est ce qui rend le geste annulable. Refusé sur un segment **approuvé** (annuler l'approbation d'abord), sur un segment **écarté**, sur des bornes hors trace ou non ordonnées ; sans effet quand les bornes sont inchangées. Réécrit le fichier et **repose le statut** — un geste invalide la validation de la détection. |
| `multiride_undo_segment` | `async (app, trace_id: String, archive: MultirideArchive, segment: usize) -> Result<MultirideArchive, String>` | **Annule un geste sur un segment** : retire le verdict — marqueur d'un segment faux positif, ou approbation —, **rétablit les bornes d'avant édition** (`bornes_avant`), ou réinstalle les emprunts d'avant une fusion (`avant_fusion`) — les segments décalés par la fusion reprennent alors leur rang, et les approbations que portaient les emprunts sont restituées avec eux. Le verdict est retiré **avant** les réorganisations, et l'édition des bornes avant la fusion : on revient sur son avis avant de défaire les gestes sur lesquels il portait. Une chaîne de fusions s'annule pas à pas, de la plus récente à la plus ancienne ; la fusion réinstalle l'instantané d'avant, édition de bornes comprise, que l'annulation suivante défait à son tour. Refuse un segment sans geste, ou fusionné sans enregistrement (fichier écrit avant l'introduction du champ). Réécrit le fichier et **repose le statut**. |
| `multiride_reset` | `async (app, trace_id: String, archive: MultirideArchive) -> Result<MultirideArchive, String>` | Rétablit la détection d'origine en la **rejouant** avec les paramètres enregistrés — elle est déterministe, le fichier n'a donc pas à porter de copie de la détection initiale. **La validation tombe**, comme pour tout autre geste : la détection rejouée n'est plus celle qui avait été relue. Le fichier et le registre suivent. **Sans bouton dans la vue** : chaque geste s'annulant individuellement, elle reste au catalogue comme recours — notamment pour une fusion enregistrée avant le champ `avant_fusion`, que nulle annulation ne peut défaire. |
| `multiride_validate` | `async (app, trace_id: String, archive: MultirideArchive) -> Result<MultirideArchive, String>` | **Point de sortie explicite** : marque l'état `valide`, réécrit le fichier et pose `multiride_status = "validated"`, ce qui lève la barrière de l'édition caméra. La vue ne l'appelle plus : la validation est automatique quand tous les segments ont un verdict. Conservée au catalogue pour un usage explicite ; les gestes ultérieurs restent possibles et tout geste qui retire un verdict repose le statut. |

**Type `MultirideParams`** (miroir TS `MultirideParams` dans `src/stores/multiride.ts`) — assemblé par la vue depuis les réglages `Multiride.Detection.*`, ou lu côté Rust par `read_multiride_params` pour les chaînes automatiques :
```rust
pub struct MultirideParams {
    pub tolerance_m: f64,            // tolérance de superposition (m)
    pub longueur_min_m: f64,         // longueur minimale d'une portion signalée (m)
    pub pas_echantillonnage_m: f64,  // pas de rééchantillonnage (m)
    pub fusion_references_m: f64,    // fusion des références proches (m) ; 0 désactive
}
```

**Type `MultirideArchive`** — l'état persisté dans `traces/{trace_id}/multiride.json` (miroir TS `MultirideArchive` dans `src/stores/multiride.ts`) :
```rust
pub struct MultirideArchive {
    pub version: u32,                     // version du format (1) ; autre version → fichier ignoré
    pub trace_id: String,
    pub source: String,                   // nom du fichier GPX d'origine
    pub updated_at: String,               // horodatage ISO 8601 UTC de la dernière écriture
    pub valide: bool,                     // true après validation (barrière levée)
    pub params: MultirideParams,          // paramètres ayant produit la détection
    pub trace_point_count: usize,
    pub trace_length_km: f64,             // longueur de la trace analysée (km)
    pub pas_plafonne: bool,               // pas d'échantillonnage relevé automatiquement
    pub passages: Vec<MultiridePassage>,  // emprunts détectés (segment, sens, bornes)
}
```

**Type `MultiridePassage`** — un emprunt : portion de trace continue, qualifiée par un sens. Les bornes du fichier ne portent que ses deux extrémités ; la portion complète se reconstitue en joignant `point_entree` / `point_sortie` avec le GPX d'origine :
```rust
pub struct MultiridePassage {
    pub segment: usize,          // numéro de segment (1-based)
    pub passage: usize,          // numéro d'emprunt dans son segment (1-based)
    pub sens: MultirideSens,     // référence | aller | retour
    pub faux_positif: bool,      // segment écarté par l'utilisateur
    pub point_entree: usize,     // numéro de point du GPX (1-based)
    pub point_sortie: usize,
    pub km_entree: f64,          // distance cumulée le long de la trace (km)
    pub km_sortie: f64,
    pub longueur_km: f64,
    pub fusionne: bool,          // segment ayant subi une fusion manuelle
    pub valide: bool,            // segment approuvé tel quel (un vrai passage multiple)
    pub avant_fusion: Option<Vec<MultiridePassage>>,
                                 // emprunts des deux segments avant la fusion — de quoi l'annuler
                                 // (présent sur les seuls emprunts d'un segment fusionné)
    pub bornes_avant: Option<MultirideBornesAvant>,
                                 // bornes de l'emprunt avant son édition — de quoi la défaire
                                 // (présent sur les seuls emprunts dont les bornes ont été déplacées)
    pub entree: MultirideLatLon, // bornes — géométrie du fichier de description
    pub sortie: MultirideLatLon,
}

pub struct MultirideBornesAvant {
    pub point_entree: usize,
    pub point_sortie: usize,
    pub km_entree: f64,
    pub km_sortie: f64,
    pub entree: MultirideLatLon,
    pub sortie: MultirideLatLon,
}
```

> **Invariant des gestes** : deux ordres, deux règles. Un **verdict** — approuvé, écarté — porte sur le segment dans son état courant, et les deux verdicts s'excluent : approuver ne conserve aucune donnée, si bien qu'écarter un segment approuvé **efface** l'approbation, et qu'un segment écarté ne s'approuve pas. Une **réorganisation** — fusion, édition des bornes — ne juge pas la justesse : elle est refusée quand un des deux camps est écarté, et la fusion, elle, laisse le segment fusionné approuvable ; le résultat d'une fusion — un segment **neuf** — perd les approbations de ses deux camps. L'édition des bornes, en revanche, est **refusée sur un segment approuvé** : un segment validé est figé jusqu'à ce que l'approbation soit annulée. L'annulation retire le verdict avant les réorganisations, et l'édition des bornes avant la fusion. Les fusions **s'enchaînent** : un segment peut absorber son précédent puis le suivant. L'enregistrement d'annulation d'une fusion contient les emprunts d'avant, lesquels gardent leur propre enregistrement et leur approbation : la chaîne s'annule de la plus récente à la plus ancienne, et restitue les approbations.

### Communes (`gpx_communes/commands.rs`)

> Le module Communes détecte les **communes traversées** par une trace nettoyée
> (`audit_status = "clean"`) et calcule, pour chaque passage, les kilomètres
> d'entrée et de sortie.
>
> **Moteur nominal : le serveur hermes.** Le backend envoie les points de la
> trace à `POST /communes/detect` ; le croisement avec les limites
> administratives d'OpenStreetMap est fait côté serveur, sur le **dataset
> servi** (`GET /serving`, seule source de vérité de la sélection). Aucune
> géométrie de trace ne franchit l'IPC : le backend relit la trace depuis son
> propre stockage, et le réseau vit en Rust comme pour le reste de hermes.
>
> Le **moteur Overpass** historique reste enregistré (`communes_detect`) mais
> n'est plus appelé par l'interface : son composable front
> (`src/composables/useCommunesOverpass.ts`) est dormant jusqu'au nettoyage
> prévu à l'étape 4 du plan Hermes.
>
> **Un seul fichier est produit** : `traces/{trace_id}/communes.json` — tableau
> racine d'objets à sept clés, sans géométrie. L'état de la fonctionnalité vit
> dans le registre (`communes_completed`), reposé à `false` par
> `audit_validate` (le GPX réécrit change la géométrie de la trace). Un résultat
> **vide** est un résultat — la trace ne traverse aucune commune connue — et non
> une erreur ; `outsideCoverage` distingue le cas où la trace sort du dataset.
> Voir
> [DATA_STORAGE.md](./DATA_STORAGE.md#traces-trace_idcommunesjson--communes-traversées).

| Commande | Signature Rust | Retour |
|---|---|---|
| `communes_detect_hermes` | `async (app, trace_id: String, variant: Option<String>) -> Result<CommuneDetection, String>` | **Moteur nominal.** Relit la géométrie de la source demandée (`trace.geojson`, régénéré depuis son GPX au besoin), résout le dataset servi par `GET /serving`, envoie les points et les réglages retenus (`adminLevel`, `minSegmentKm`) à `POST /communes/detect`, convertit la réponse au format du fichier (arrondi au mètre, `longueur = sortie − entrée`), **lisse les passages courts** (`Communes.Detection.minKeepKm`, absorption dans le voisin le plus long, sans jamais combler un trou de couverture ni toucher un passage `ambiguous`), écrit `communes.json` et pose le **statut** (`communes_status` : `"complete"`, ou `"partial"` quand plus de 5 % de la trace n'est dans aucune commune — `communes_completed` ne vaut `true` que pour `"complete"`). Un `404` du serveur (dataset inconnu, `communes.geojson` absent) devient `HERMES_NOT_PREPARED` ; aucun dataset servi, `HERMES_NO_DATASET`. Quand la réponse est vide, compare la trace à la **couverture** du dataset (secteurs, ou contours de régions) et renvoie `outsideCoverage`. Même garde d'empreinte que le moteur Overpass : une trace réécrite pendant l'analyse fait abandonner la détection ; un recalcul hors couverture conserve la description existante. |
| `communes_detect` | `async (app, trace_id: String, osm: String) -> Result<Vec<CommunePassage>, String>` | **Moteur Overpass historique, dormant** (plus appelé par l'interface). Lit la trace nettoyée, assemble les polygones de la réponse Overpass transmise par le front, exécute la détection (simplification, échantillonnage au pas fixe, arbitrage par centroïde, raffinement des transitions), écrit `communes.json` (écriture atomique) et pose le statut (`communes_status`, même règle de couverture que hermes). Retourne les passages écrits. Si l'empreinte du GPX a changé pendant l'analyse — un audit a réécrit la trace — la détection est **abandonnée** (rien n'est écrit, la trace sera rejouée). |
| `communes_load` | `async (app, trace_id: String, variant: Option<String>) -> Result<Option<Vec<CommunePassage>>, String>` | Relit la description de la source demandée, pour la **consultation** ouverte depuis la carte du circuit ou la fenêtre des communes. `null` si le fichier est absent ou illisible — ce n'est pas une erreur. Un tableau vide signifie « aucune commune traversée ». |
| `communes_reset` | `async (app, trace_id: String, variant: Option<String>) -> Result<(), String>` | **Diagnostic** : supprime `communes.json` de la source demandée et repose son statut (`communes_status = "none"`, `communes_completed = false` pour la principale) — la trace redevient « à détecter ». Refusé pour une trace inconnue du registre, sans rien modifier. |

> **Variante alternative** : `communes_detect_hermes`, `communes_load` et
> `communes_reset` acceptent `variant: "alternative"`. Ils lisent et écrivent
> `traces/{trace_id}/alternative/communes.json`, utilisent le GeoJSON et
> l'empreinte du GPX alternatifs, et posent `communesStatus` dans la méta
> `alternative` — jamais les champs de la principale. La couverture partielle
> est calculée sur la longueur de la trace alternative.

**Type `CommunePassage`** (format du fichier `communes.json`, miroir de l'interface TS) :
```rust
pub struct CommunePassage {
    pub commune: String,           // nom de la relation OSM
    pub passage: u32,              // numéro de ce passage dans la commune (1-based)
    pub nb_passages_total: u32,    // passages de cette commune le long de la trace
    pub km_entree: f64,            // kilomètre d'entrée, depuis le départ de la trace
    pub km_sortie: f64,
    pub longueur_km: f64,          // km_sortie − km_entree, bornes arrondies au mètre
    pub ambiguous: bool,           // chevauchement de frontières OSM (> 1 m) — hermes
}
```

**Type `CommuneDetection`** (retour de `communes_detect_hermes`, sérialisé en camelCase) :
```rust
pub struct CommuneDetection {
    pub passages: Vec<CommunePassage>,  // format du fichier, snake_case
    pub dataset_id: String,             // dataset servi utilisé
    pub outside_coverage: bool,         // aucun point de la trace dans le dataset
    pub status: String,                 // "complete" | "partial" (posé au registre)
}
```

> **Paramètres** : `Communes.Detection.adminLevel` et
> `Communes.Detection.minSegmentKm` sont **transmis à hermes** ;
> `Communes.Detection.minKeepKm` s'applique **après la réponse**, comme lissage
> client (voir `smooth_short_passages`). Les cinq autres seuils de
> `Communes.Detection.*` et `Communes.Overpass.delaiSec` ne servent qu'au moteur
> Overpass historique, sans effet sur la détection hermes. Les deux groupes sont
> rattachés à la vue `accueil` : la détection se déclenche depuis la carte d'un
> circuit, elle n'a pas de vue dédiée.

### Altimétrie (`gpx_altimetrie/commands.rs`)

> Le module Altimétrie produit **un seul fichier** :
> `traces/{trace_id}/altimetrie.json` — paramètres utilisés, profil lissé,
> segments de pente et montées. Il est généré **automatiquement après
> nettoyage** (import d'une trace déjà `clean`, ou validation d'audit), en
> best-effort : un échec ne bloque jamais l'import ni l'audit, et la vue relance
> la détection si le fichier manque.
>
> Le fichier est aussi l'**état éditable** de la vue `/altimetrie`. `preview`
> reconstruit le profil, les segments et les métriques avec les bornes de
> montées fournies, **sans écrire** ; `save` fait la même reconstruction puis
> écrit atomiquement. Les deux utilisent les paramètres **du fichier** : un
> changement de réglages ne s'applique qu'après un recalcul explicite
> (`altimetrie_detect`).
>
> Le registre des traces porte **`altimetrie_validated`** : la génération
> automatique n'est qu'une proposition, seule une **sauvegarde utilisateur**
> vaut validation. Le drapeau est posé par `altimetrie_save`, reposé à `false`
> par `altimetrie_detect` (recalcul ou première génération) et par
> `audit_validate` (le GPX réécrit change la trace). Il porte aussi
> **`altimetrie_climb_count`** (nombre de montées) et
> **`altimetrie_validated_climb_count`** (montées dont le marqueur d'examen est
> posé) : l'icône combinée du circuit suit les validations **individuelles** —
> tunnels de la principale puis de l'alternative, montées de la principale puis
> de l'alternative — et n'atteint le vert/blanc final qu'une fois tout validé.
> Il porte enfin **`altimetrie_dplus_m`**, le « D+ lissé » (somme des écarts
> positifs du profil lissé) : c'est lui que la carte affiche, jamais les stats
> brutes d'import, et rien du tout tant qu'aucune analyse n'existe.
>
> **Bornes et grille d'analyse** : la reconstruction **conserve les bornes
> demandées** (celles que l'opérateur a placées, accrochées aux points de la
> trace), et ne lit les métriques — `dPlusM`, `avgSlopePct`, altitudes — que sur
> les échantillons de 50 m (`pasEchantillonnage`) encadrants. Une borne n'est
> donc pas ramenée sur la grille d'analyse.
>
> **Validation par élément** : chaque montée porte `valide`, marqueur d'examen
> indépendant de `altimetrie_validated`. `preview` et `save` le recopient tel
> quel (`AltimetrieClimbEdit.valide`) ; une séparation, une fusion ou une
> création produit des entrées à `false`. Côté vue, la bascule est **enregistrée
> immédiatement** par `altimetrie_save_examination` : elle ne pose pas la
> validation globale, mais met à jour **`altimetrie_validated_climb_count`** —
> la somme des validations individuelles qui fait avancer l'icône du circuit.
> `save` met à jour les deux compteurs (`altimetrie_climb_count` et
> `altimetrie_validated_climb_count`) ; une détection les repose à
> `(montées détectées, 0)`.

| Commande | Signature Rust | Retour |
|---|---|---|
| `altimetrie_load` | `async (app, trace_id: String, variant: Option<String>) -> Result<Option<AltimetrieFile>, String>` | Relit `altimetrie.json` de la source demandée. `null` si le fichier est absent, illisible, d'une version inconnue ou rattaché à une autre trace — la vue relance alors la détection. |
| `altimetrie_detect` | `async (app, trace_id: String, params: AltimetrieParams, variant: Option<String>) -> Result<AltimetrieFile, String>` | Lit le GPX de la source, exécute le pipeline complet, réécrit son fichier et **repose la validation à `false`** (méta `alternative` pour la variante). Utilisée à l'ouverture quand le fichier manque et par « Recalculer ». |
| `altimetrie_preview` | `async (app, trace_id: String, climbs: Vec<AltimetrieClimbEdit>, variant: Option<String>) -> Result<AltimetrieFile, String>` | Rejoue la reconstruction avec les montées éditées, en reprenant les paramètres et l'horodatage du fichier existant, **sans écrire**. Utilisée à chaque fin de geste (drag, création, split, merge). |
| `altimetrie_save` | `async (app, trace_id: String, climbs: Vec<AltimetrieClimbEdit>, variant: Option<String>) -> Result<AltimetrieFile, String>` | Même reconstruction, puis écriture atomique, nouvel `updatedAt` et **pose la validation à `true`** : c'est la validation par l'opérateur. Utilisée par « Valider » (première sauvegarde) et « Sauvegarder ». |
| `altimetrie_save_examination` | `async (app, trace_id: String, climbs: Vec<AltimetrieClimbEdit>, variant: Option<String>) -> Result<AltimetrieFile, String>` | Reconstruit et écrit les montées éditées **sans poser la validation globale** : enregistre les marqueurs d'examen et met à jour les deux compteurs. Appelée à chaque bascule d'une montée. |

> **Variante alternative** : les cinq commandes `altimetrie_*` acceptent
> `variant: "alternative"`. Elles lisent et écrivent
> `traces/{trace_id}/alternative/altimetrie.json` et mettent à jour la méta
> `alternative` du registre — validation, nombre de montées, montées validées,
> D+ lissé —, jamais les champs de la trace principale. La génération à la
> publication utilise la même chaîne (`generate_status_variant`), en
> best-effort.

**Type `AltimetrieParams`** (miroir TS dans `src/stores/altimetrie.ts`) — les 14 réglages de traitement `Altimetrie.*` :
```rust
pub struct AltimetrieParams {
    pub pas_echantillonnage: f64,
    pub correction_plateaux: i32,
    pub fenetre_anti_pic: f64,
    pub seuil_anti_pic: f64,
    pub fenetre_altitude: f64,
    pub fenetre_pente: f64,
    pub sigma_gaussien: f64,
    pub fenetre_mediane: f64,
    pub lissage_renforce: bool,
    pub seuil_montee: f64,
    pub ecart_fusion: f64,
    pub recherche_extrema: f64,
    pub fenetre_calcul: f64,
    pub longueur_min: f64,
}
```

**Type `AltimetrieFile`** — contenu de `traces/{trace_id}/altimetrie.json` :
```rust
pub struct AltimetrieFile {
    pub version: u32,                 // 1
    pub trace_id: String,
    pub source: String,               // nom du GPX
    pub updated_at: String,           // ISO 8601
    pub params: AltimetrieParams,
    pub trace: AltimetrieTrace,       // distances, pas, nombre de points
    pub profile: Vec<AltimetrieProfilePoint>, // { d, ele, lat, lon }
    pub segments: Vec<AltimetrieSegment>,     // catégorie de pente, métriques
    pub climbs: Vec<AltimetrieClimb>,         // montées, sous-montées, groupes
    pub legend: AltimetrieLegend,             // 8 catégories de pente
}
```

**Type `AltimetrieClimbEdit`** — forme éditable envoyée par le frontend :
```rust
pub struct AltimetrieClimbEdit {
    pub id: u32,
    pub start_km: f64,
    pub end_km: f64,
    pub is_merged: bool,
    pub is_separated: bool,
    pub group_id: Option<u32>,
    pub merged_parts: Option<Vec<AltimetrieMergedPartEdit>>,
    pub fallback: bool,
    pub valide: bool,                    // marqueur d'examen, recopié tel quel
}
```

> **Montées fusionnées et groupes** : une montée fusionnée non séparée est une
> entrée `isMerged = true` avec `mergedParts` (bornes + métriques). Après
> séparation, chaque sous-montée est une entrée distincte partageant le même
> `groupId` et portant `isSeparated = true` ; leur fusion reconstruit une entrée
> unique. Le backend recalcule toutes les métriques et ne fait jamais confiance
> aux valeurs dérivées.

### Tunnels (`gpx_tunnels/commands.rs`)

**Principe** : la détection **nominale** passe par le serveur hermes
(`POST /tunnels/detect`, commande `tunnels_detect_hermes`) sur le dataset servi.
Le moteur local historique — lecture des ways `tunnel` + `highway` des PBF
régionaux de la clé USB — reste en place mais **dormant** : `tunnels_prepare`,
`tunnels_detect`, `tunnels_requirements` et `tunnels_support_status` ne sont plus
appelés par l'IHM. Le seul fichier écrit dans le dossier de la trace est
`traces/{trace_id}/tunnels.json`.

| Commande | Signature Rust | Retour |
|---|---|---|
| `tunnels_load` | `async (app, trace_id: String, variant: Option<String>) -> Result<Option<TunnelFile>, String>` | Relit `tunnels.json` de la source demandée (principale ou `"alternative"`). `null` si le fichier est absent, illisible, d'une version inconnue ou rattaché à une autre trace. |
| `tunnels_requirements` | `async (app, trace_id: String) -> Result<TunnelRequirements, String>` | Décrit les ressources OSM nécessaires à la trace : état (`disabled`, `not_configured`, `needs_regions`, `no_region`, `missing_pbf`, `ready`), dossier, régions Geofabrik requises et présence de chaque PBF. Ne télécharge rien. |
| `tunnels_prepare` | `async (app, trace_id: String, ignore_size_limit: Option<bool>) -> Result<TunnelPrepareResult, String>` | Rétablit d'abord un éventuel lissage d'altitude, puis produit `regions.json` si absent, télécharge silencieusement les PBF manquants requis (progression), lit les PBF en Rust pur, apparie la trace, écrit `tunnels.json` et pose le statut du registre. Une seule préparation à la fois. Garde de hash : si le GPX a changé pendant les téléchargements, rien n'est écrit. |
| `tunnels_detect` | `async (app, trace_id: String) -> Result<TunnelPrepareResult, String>` | Même détection locale **sans téléchargement**, lissage d'altitude préalablement rétabli ; refuse si `regions.json` ou un PBF requis manque. Moteur local dormant, plus appelé par l'IHM. |
| `tunnels_detect_hermes` | `async (app, trace_id: String, variant: Option<String>) -> Result<TunnelDetection, String>` | Détection **via hermes** de la source demandée : rétablit d'abord un éventuel lissage d'altitude (le GPX de la source revient à ses valeurs d'origine, l'analyse altimétrique correspondante est régénérée), relit son `trace.geojson`, résout le dataset servi (`GET /serving`), envoie les points à `POST /tunnels/detect` (timeout 150 s), contrôle la couverture si le résultat est vide, écrit `tunnels.json` et pose `waiting_validate`, `success` ou `outside_coverage`. Un résultat vide hors couverture n'écrase jamais un fichier existant. |
| `tunnels_save` | `async (app, trace_id: String, tunnels: Vec<Tunnel>, variant: Option<String>) -> Result<TunnelFile, String>` | Valide et normalise les tunnels édités (bornes, longueur minimale 10 m, chevauchements, groupes ≥ 2, identifiants uniques), recalcule les longueurs, écrit atomiquement et pose le statut `success` : **la sauvegarde vaut validation opérateur**. Applique aussi le **lissage d'altitude** : rétablit les relevés précédents, puis remplace les `<ele>` des points de l'enveloppe de chaque groupe validé par une rampe entre l'altitude d'entrée et celle de sortie. Quand le GPX change, ses dérivés altitude sont recalculés (`stats`/`hash` du registre pour la principale, `gpxHash`/distance de la méta pour l'alternative) et l'analyse altimétrique correspondante est régénérée. |
| `tunnels_support_status` | `async (app) -> Result<TunnelSupportStatus, String>` | État global du support OSM : activation, dossier configuré/lisible, présence et version de `regions.json`, nombre de PBF. Lu par la carte du circuit. |
| `pick_directory` | `async (app) -> Result<Option<String>, String>` | Sélecteur natif de dossier, utilisé par le paramètre `Osm.Fichiers.dossierPbf`. |

> **Variante alternative** : `tunnels_load`, `tunnels_detect_hermes` et
> `tunnels_save` acceptent `variant: "alternative"`. Ils lisent et écrivent
> `traces/{trace_id}/alternative/tunnels.json`, appliquent le lissage au GPX
> alternatif et mettent à jour la méta `alternative` (`tunnelsStatus`,
> `tunnelsCount`, `gpxHash`, distance), jamais les champs de la principale. Une
> trace hors couverture n'écrase pas un fichier alternatif existant, et les
> keyframes alternatifs sont **conservés** : les coordonnées ne changent pas.

**Type `TunnelFile`** — contenu de `traces/{trace_id}/tunnels.json` :
```rust
pub struct TunnelFile {
    pub version: u32,                    // 1
    pub trace_id: String,
    pub detected_at: Option<String>,     // None pour un fichier créé manuellement
    pub updated_at: String,              // ISO 8601
    pub pbf_files: Vec<PbfFileRef>,      // { name, modifiedAt? }
    pub params: TunnelParams,            // minLengthM transmis à hermes
    pub tunnels: Vec<Tunnel>,
    pub elevation_backups: Vec<TunnelElevationBackup>, // lissages d'altitude appliqués
}

pub struct Tunnel {
    pub id: String,
    pub way_id: Option<String>,          // première way (compatibilité)
    pub way_ids: Vec<String>,            // ways OSM du tunnel logique (hermes)
    pub name: Option<String>,            // name renvoyé par le serveur
    pub highway: Option<String>,         // moteur local uniquement
    pub tunnel_type: Option<String>,     // moteur local uniquement
    pub start_km: f64,
    pub end_km: f64,
    pub length_m: f64,                   // recalculée sur les bornes
    pub detection_method: String,        // "osm" | "manual"
    pub max_distance_m: Option<f64>,
    pub max_angle_diff_deg: Option<f64>,
    pub group_id: Option<String>,        // fusion logique manuelle, jamais celle de hermes
    pub valide: bool,                    // marqueur d'examen du groupe (tous ses tronçons)
}

pub struct TunnelElevationBackup {       // relevé d'un groupe lissé
    pub tunnel_id: String,               // id du premier tronçon du groupe
    pub first_index: usize,              // premier point modifié (ordre du GPX)
    pub eles: Vec<Option<f64>>,          // altitudes d'origine, None = pas de <ele>
    pub point_count: usize,              // garde d'indice
    pub first_lat: f64,                  // empreinte d'indice
    pub first_lon: f64,
    pub last_lat: f64,
    pub last_lon: f64,
}

pub struct TunnelDetection {             // retour de tunnels_detect_hermes
    pub file: TunnelFile,
    pub status: String,                  // waiting_validate | success | outside_coverage
    pub dataset_id: String,
    pub outside_coverage: bool,          // aucun point dans le dataset servi
}
```

> **Édition des bornes** : chaque tunnel s'édite aux extrémités, et la contrainte
> existante (1 m d'écart entre voisins, 10 m de longueur) protège les tronçons
> voisins. Un **groupe fusionné** s'édite par son **enveloppe** : le portail
> d'entrée déplace le début du premier tronçon, celui de sortie la fin du
> dernier ; les tronçons internes et l'écart restent en place — séparer n'est
> plus un prérequis. `normalize_tunnels` continue de refuser chevauchement,
> longueur insuffisante et groupe de moins de deux tronçons.
>
> **Validation par élément** : `valide` est un marqueur d'examen porté par **tous**
> les tronçons d'un groupe ; il est indépendant de `tunnels_status` et fige les
> bornes. La bascule **écrit immédiatement** (`tunnels_save`), car elle change
> l'altitude : elle applique ou rétablit le lissage du groupe. Une fusion, une
> séparation ou une suppression écrivent aussi tout de suite, pour ne jamais
> laisser le GPX lissé alors que le fichier ne décrit plus le même état.
> Les autres gestes — création, déplacement de borne — restent en attente du
> bouton « Sauvegarder ».
>
> **Lissage d'altitude** : les points de l'**enveloppe** du groupe reçoivent une
> rampe linéaire entre l'altitude du point d'entrée et celle du point de sortie
> (les ancres, hors de l'ouvrage, ne sont pas modifiées). Un groupe fusionné est
> lissé d'un seul tenant, écart compris. Les altitudes d'origine sont relevées
> dans `elevation_backups` : décocher le groupe, le supprimer, le fusionner ou le
> séparer les rétablit à l'identique. Le GPX est réécrit **de façon ciblée** —
> seuls les `<ele>` visés changent, entête et bloc d'audit restent intacts.

**Statuts du registre** (`TraceMetadata`) :
- `tunnels_status` : `waiting_validate` (fichier avec tunnels, pas encore validé),
  `success` (validé, ou détection sans tunnel **dans la couverture**),
  `outside_coverage` (trace hors du dataset servi, résultat vide non concluant),
  `error`, `not_configured`, `missing_pbf` ; absent (`None`) sur un registre
  antérieur. Les deux derniers statuts sont hérités du moteur local.
- `tunnels_count` : nombre de tunnels **logiques** (un groupe fusionné compte une
  fois). `get_traces` fait un rattrapage pour les fichiers existants sans statut.
- `tunnels_validated_count` : groupes dont **tous** les tronçons portent le
  marqueur d'examen. L'icône combinée compare ce compteur à `tunnels_count` :
  tunnels incomplets de la principale → orange foncé, de l'alternative → orange
  clair. `tunnels_save`, la détection hermes et la synchronisation le mettent à
  jour ; `backfill_state` le relit pour les registres antérieurs.

**Réglages** : `Tunnels.Detection.minLength` est transmis à hermes
(`minLengthM`). Les autres seuils (`distanceTolerance`, `angleTolerance`,
`bboxMargin`, `bearingWindow`, `minRunLength`) et `Tunnels.Detection.mergeGap`
(interface de fusion) ne pilotent que le moteur local dormant.
`Tunnels.Support.actif` reste le commutateur du module. Le dossier OSM et le
plafond PBF sont partagés : `Osm.Fichiers.dossierPbf` /
`Osm.Fichiers.tailleMaxPbf`. Le type `directory` est accepté par
`update_setting` comme une chaîne libre.

### Paramètres / Settings (`settings.rs`)

**Types `TracePoint` et `TracePoints`** (miroir TS `TracePoint` dans `src/stores/traces.ts`) :
```rust
pub struct TracePoint {
    pub lat: f64,
    pub lon: f64,
    pub alt: Option<f64>,       // altitude (peut être None)
    pub distance_m: f64,        // distance cumulée 3D depuis le départ (mètres)
}

pub struct TracePoints {
    pub id: String,             // UUID de la trace
    pub points: Vec<TracePoint>,
}
```

**Type `TraceMetadata`** (miroir TS dans `src/stores/traces.ts`) :
```rust
pub struct TraceMetadata {
    pub id: String,                       // UUID v4
    pub name: String,
    pub source: String,                   // Strava, Garmin Connect, OpenRunner, RideWithGPS, Inconnu
    pub source_url: Option<String>,
    pub activity_type: Option<String>,    // running, cycling, hiking…
    pub filename: String,                 // nom dans gpx/
    pub import_date: String,              // ISO 8601 UTC
    pub stats: TraceStats,
    pub hash: String,                     // "sha256:…"
    #[serde(default)]
    pub favorite: bool,                   // marquer comme favori (persisté)
    #[serde(default)]
    pub is_displayed: bool,               // afficher sur la carte (persisté)
    #[serde(default = "default_audit_status")]
    pub audit_status: String,             // "clean" | "needs_review"
    #[serde(default)]
    pub audit_archived: bool,             // un audit appliqué est archivé (consultable)
    #[serde(default)]
    pub multiride_status: Option<String>, // "none" | "pending" | "validated" | null
    #[serde(default)]
    pub communes_completed: bool,         // détection complète (toute la trace couverte)
    #[serde(default)]
    pub communes_status: Option<String>,  // "none" | "partial" | "complete"
}
```

> `#[serde(default)]` sur `favorite`/`is_displayed`/`audit_archived`/`multiride_status`/`communes_completed`/`communes_status` et `#[serde(default = "default_audit_status")]` sur `audit_status` assurent la **rétrocompatibilité** : un `traces.json` antérieur se charge sans erreur (`false`/`false`/`false`/`null`/`false`/`null`/`"needs_review"`).
>
> `communes_status` est le **tri-état** de la détection des communes. Un registre antérieur au champ est migré **en mémoire** au chargement : `"complete"` si `communes_completed` était vrai, `"none"` sinon. `communes_completed` n'est `true` que pour `"complete"` — une détection partielle (plus de 5 % de la trace hors de toute commune) ne vaut pas achèvement.
>
> `multiride_status` vaut `null` pour une trace dont la détection des passages multiples n'a pas été jouée : la valeur est **permissive** — la barrière ne s'applique qu'aux traces détectées depuis l'introduction du module.
>
> `communes_completed` vaut `false` tant que la détection des communes n'a pas abouti : l'information **absente** vaut « non réalisée », ce qui permet la reprise des traces déjà nettoyées avant l'introduction du module.
>
> **Registres pré-audit (D1)** : `load_registry` détecte la présence de la clé `"cleaning_status"` (format des versions antérieures au module Audit) et retourne alors une liste **vide**, sans jamais réécrire le fichier. Les traces concernées disparaissent de l'interface, mais leurs fichiers GPX restent intacts sur disque — voir [DATA_STORAGE.md](./DATA_STORAGE.md). Le registre est réécrit au prochain import, au nouveau format.

### Données OSM (`osm/commands.rs`)

Gestion globale des fichiers `.osm.pbf`, de `regions.json` et de
`regions-geometry.json`, partagée par les modules Tunnels et Communes. Les
opérations manuelles sont sérialisées par `OSM_LOCK` ; les téléchargements
partagent le verrou `DOWNLOAD_LOCK` du module Tunnels. La progression est émise
par l'événement `osm-progress`
(`{ stage, regionId?, regionName?, filename?, bytesDone, bytesTotal, percent }`).

- **Fichiers visibles** : seuls les noms `.pbf` ne commençant pas par `.` sont
  listés (les AppleDouble `._*.osm.pbf` sont ignorés).
- **Dates** : `osm_support_overview` lit `osmosis_replication_timestamp` dans
  l'en-tête PBF (`pbf`), avec repli sur la création (`created`), la modification
  (`modified`) ou `unknown`. L'âge, les jours restants et l'état
  `green`/`yellow`/`orange` en découlent.
- **Catalogue** : `regions.json` (554 régions) et `regions-geometry.json`
  (géométries GeoJSON de l'index, ~2,8 Mo) sont écrits ensemble par
  `osm_catalog_refresh` ; l'index Geofabrik fait ~3,6 Mo.
- **Téléchargement** : la taille distante (HEAD) est obligatoire pour un
  téléchargement manuel ; le plafond `Osm.Fichiers.tailleMaxPbf` (0 = illimité)
  peut être franchi avec `ignoreSizeLimit` ; l'espace libre de la clé est
  toujours vérifié et bloquant. L'écriture est atomique (`.part` → cible) et une
  réponse tronquée est rejetée.
- **Paramètres** : `Osm.Fichiers.dossierPbf`, `Osm.Fichiers.tailleMaxPbf`,
  `Osm.Validite.dureeMaxMois` (6–36, défaut 12),
  `Osm.Validite.renouvellementSemaines` (4–52, défaut 8). Le dossier et le
  plafond sont lus aussi par les tunnels ; les surcharges historiques
  `Tunnels.Support.dossierPbf` / `tailleMaxPbf` sont migrées vers
  `Osm.Fichiers.*` au démarrage et restent lues en repli.

| Commande | Signature Rust | Retour |
|---|---|---|
| `osm_support_overview` | `async (app) -> Result<OsmSupportOverview, String>` | État global du support : configuration, lisibilité, `regions.json`, espace libre/total, liste des PBF avec âge, échéance de renouvellement, fin de vie et état `green`/`yellow`/`orange`. |
| `osm_region_catalog` | `async (app) -> Result<OsmRegionCatalog, String>` | Catalogue `regions.json` avec pays (code ISO et libellé), continent, filename, présence locale, taille et date. `present = false` si le catalogue ou le dossier manque. |
| `osm_region_size` | `async (app, region_id: String) -> Result<OsmRegionProbe, String>` | Taille distante via HEAD `Content-Length` (peut être `null`) et espace disponible. |
| `osm_region_geometry` | `async (app, region_id: String) -> Result<Option<OsmRegionGeometry>, String>` | Géométrie GeoJSON de la région (géométrie complète de l'index, ou polygone de sa bbox si `regions-geometry.json` est absent), avec sa bbox pour le cadrage et `approximate`. |
| `osm_present_region_geometries` | `async (app) -> Result<Vec<OsmPresentRegionGeometry>, String>` | Géométries des régions dont le PBF est présent, avec leur état `green`/`yellow`/`orange` pour l'aperçu cartographique. |
| `osm_download` | `async (app, region_id: String, renew: Option<bool>, ignore_size_limit: Option<bool>) -> Result<OsmDownloadResult, String>` | Télécharge ou renouvelle un PBF. Refuse si la taille distante est inconnue, si le plafond `Osm.Fichiers.tailleMaxPbf` est dépassé (sauf `ignoreSizeLimit`) ou si l'espace libre est insuffisant. |
| `osm_delete` | `async (app, filename: String) -> Result<(), String>` | Supprime un PBF après validation stricte du nom (pas de chemin, extension `pbf`, aucun `regions.json`). |
| `osm_catalog_refresh` | `async (app) -> Result<OsmRegionCatalog, String>` | Retélécharge l'index Geofabrik et réécrit `regions.json` **et** `regions-geometry.json` atomiquement, avec progression. |

**Types principaux** :

```rust
pub struct OsmSupportOverview {
    pub configured: bool, pub readable: bool, pub usb_missing: bool,
    pub folder: Option<String>, pub regions_present: bool,
    pub regions_version: Option<String>, pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>, pub max_pbf_mb: u64,
    pub max_validity_months: u32, pub renewal_weeks: u32,
    pub state: String,              // not_configured, usb_missing, empty, green, yellow, orange
    pub files: Vec<OsmFileStatus>, pub total_size_bytes: u64,
    pub message: Option<String>,
}

pub struct OsmFileStatus {
    pub filename: String, pub region_id: Option<String>,
    pub region_name: Option<String>, pub country_code: Option<String>,
    pub country_name: Option<String>, pub continent: Option<String>,
    pub continent_name: Option<String>, pub size_bytes: u64,
    pub created_at: Option<String>,
    pub date_source: String,        // pbf, created, modified, unknown
    pub age_days: i64, pub renewal_days: i64, pub days_remaining: i64,
    pub validity_days_remaining: Option<i64>, pub state: String, // green, yellow, orange
}

pub struct OsmRegionOption {
    pub id: String, pub name: String,
    pub country_code: Option<String>, pub country_name: Option<String>,
    pub continent: Option<String>, pub continent_name: Option<String>,
    pub pbf_filename: String, pub size_mb: Option<f64>,
    pub present: bool, pub local_size_bytes: Option<u64>,
    pub local_created_at: Option<String>,
}

pub struct OsmRegionGeometry {
    pub region_id: String, pub bbox: [f64; 4],
    pub geometry: serde_json::Value,     // GeoJSON Polygon/MultiPolygon
    pub approximate: bool,               // true si repli bbox
}

pub struct OsmPresentRegionGeometry {
    pub region_id: String, pub state: String,
    pub bbox: [f64; 4], pub geometry: serde_json::Value,
    pub approximate: bool,
}

pub struct OsmRegionProbe { pub bytes: Option<u64>, pub available_bytes: Option<u64> }
pub struct OsmDownloadResult { pub filename: String, pub size_bytes: u64 }
pub struct OsmProgress {
    pub stage: String,                    // catalog, download
    pub region_id: Option<String>, pub region_name: Option<String>,
    pub filename: Option<String>, pub bytes_done: u64,
    pub bytes_total: u64, pub percent: f64,
}
```

**Événement** : `osm-progress` (`{ stage, regionId, regionName, filename, bytesDone, bytesTotal, percent }`).

## Exemples d'appel côté frontend

```typescript
import { invoke } from '@tauri-apps/api/core'

// Lecture
const traces = await invoke<TraceMetadata[]>('get_traces')

// Suppression (camelCase → trace_id)
await invoke('delete_trace', { traceId: id })

// Mise à jour partielle (null = ne pas modifier)
await invoke('update_trace', {
  traceId: id,
  favorite: true,        // ou null pour ignorer
  isDisplayed: null,     // ignoré
})
```

## Ajouter une nouvelle commande

1. Définir `#[tauri::command] pub async fn ma_commande(...) -> Result<T, String>` dans le module Rust approprié.
2. L'ajouter dans `lib.rs` → `tauri::generate_handler![..., import_gpx::ma_commande]`.
3. Si la commande utilise un plugin, l'enregistrer via `.plugin(...)` dans `lib.rs` et la permission dans `capabilities/default.json`.
4. Côté TS, appeler avec `invoke('ma_commande', { argsEnCamelCase })`.
5. **Mettre à jour ce fichier** (`COMMANDS.md`).

---

**Dernière mise à jour** : 2026-12-17
