# Stockage des données

> Schéma complet du stockage disque de VisuGPS2.
> Comprendre où vit chaque donnée et comment elle est résolue.

## Racine de données

Toutes les données persistantes vivent dans le `app_data_dir` de Tauri, résolu via `app.path().app_data_dir()`.

| OS | Chemin |
|---|---|
| **macOS** | `~/Library/Application Support/com.jean-marc.baubet.visugps2/` |
| **Windows** | `%APPDATA%\com.jean-marc.baubet.visugps2\` |
| **Linux** | `~/.local/share/com.jean-marc.baubet.visugps2/` |

> L'identifier `com.jean-marc.baubet.visugps2` est défini dans `tauri.conf.json` (`identifier`).

## Arborescence complète

```
{app_data_dir}/
├── .env                         # Mode actif (APP_ENV_DEV / APP_ENV_PROD)
├── ModeExe.toml                 # Registre des modes d'exécution
├── visugps2_master_key          # (prod uniquement) Clé maîtresse chiffrée, base64 (keyring OS)
│
├── OPE/                         # Mode "OPE" (toujours présent, non supprimable)
│   ├── config.toml              # Surcharges utilisateur en PROD
│   ├── config-dev.toml          # Surcharges utilisateur en DEV
│   ├── remote.json              # Télécommande : port, liste blanche, auto_start, https
│   ├── remote-tls/              # Certificat Let's Encrypt (Tailscale) + clé privée
│   ├── traces.json              # Registre des traces importées (Vec<TraceMetadata>)
│   └── traces/                  # **Un dossier par trace** (le dossier est le discriminant)
│       └── {trace_id}/
│           ├── {filename}.gpx          # GPX (nom d'origine sanitizé)
│           ├── {filename}.gpx.orig     # backup de l'original (posé par audit_validate)
│           ├── audit.json              # archive de l'audit (anomalies + traitements)
│           ├── multiride.json          # description des passages multiples (contrat)
│           ├── communes.json           # communes traversées (module Communes)
│           ├── altimetrie.json         # profil, segments et montées (module Altimétrie)
│           ├── tunnels.json            # tunnels détectés et édités (module Tunnels)
│           ├── trace.geojson           # LineString GeoJSON
│           ├── keyframes_169.json      # keyframes ratio 16:9
│           ├── keyframes_43.json       # keyframes ratio 4:3
│           ├── pauses.json             # pauses caméra (indépendantes du ratio)
│           ├── labels.json             # étiquettes SVG (indépendantes du ratio)
│           ├── groupes.json            # groupes de préparation
│           └── weather_YYYYMMDD.json   # prévisions météo par date
│
└── EVAL_xxx/                    # Un dossier par mode d'évaluation créé
    ├── config.toml
    ├── config-dev.toml
    ├── remote.json
    ├── remote-tls/
    ├── traces.json
    └── traces/{trace_id}/
        ├── {filename}.gpx
        ├── audit.json
        ├── multiride.json
        ├── communes.json
        ├── altimetrie.json
        ├── tunnels.json
        ├── trace.geojson
        ├── keyframes_169.json / keyframes_43.json
        ├── pauses.json
        ├── labels.json
        ├── groupes.json
        └── weather_YYYYMMDD.json
```

> **Migration automatique** : au premier accès à un mode (point de passage
> `get_mode_dir`), `migrate_mode_storage` déplace les fichiers de l'ancien
> agencement plat (`gpx/`, `geojson/`, `keyframes/`) vers les dossiers par
> trace, puis retire les anciens dossiers vides. Idempotente (no-op si
> `{mode}/traces` existe déjà).
>
> **Purge des artefacts de l'ancien module (D2c)** : toujours dans `get_mode_dir`,
> `cleanup_obsolete_cleaning_files` supprime les fichiers de travail
> `cleaning.*.json` résiduels de tous les dossiers de traces. Idempotente et
> **silencieuse** (D3b — aucun log, aucune erreur remontée). Le dossier hérité
> `cleaning/` de l'ancien agencement plat est supprimé par `migrate_mode_storage`.
> Le module Audit GPX n'écrit plus de fichiers de travail par phase, mais **une
> archive d'audit unique** par trace : `traces/{trace_id}/audit.json` (voir
> « Archive d'audit » ci-dessous).

## Détail des fichiers

### `.env` — Mode actif

```env
APP_ENV_DEV=OPE
APP_ENV_PROD=OPE
```

- `APP_ENV_DEV` : mode actif en développement (`cfg!(debug_assertions)`).
- `APP_ENV_PROD` : mode actif en production (build release).
- Créé automatiquement avec `OPE`/`OPE` si absent.
- **Ne pas confondre** avec le `.env.local` à la racine du repo (variables `VITE_`/`TAURI_` pour le dev frontend).

### `ModeExe.toml` — Registre des modes

```toml
[[Modes]]
nom = "OPE"
descrition = "Mode opérationnel"
création = "2026-06-01"
révision = "2026-06-01"

[[Modes]]
nom = "EVAL_test"
descrition = "Mode de test"
création = "2026-07-01"
révision = "2026-07-05"
```

> Note : les champs `création`/`révision` conservent leurs accents via `#[serde(rename)]` en Rust.

### `traces.json` — Registre des traces

Tableau JSON de `TraceMetadata`, sérialisé en pretty-print (indentation 2 espaces). **Écriture atomique** via `save_registry` (fichier `.tmp` puis `rename`).

**Mutations sérialisées** : toutes les écritures passent par `update_registry`, qui tient un verrou le temps de la séquence charger → modifier → écrire. L'atomicité du fichier ne suffit pas — deux commandes simultanées qui chargent le registre avant de l'écrire se perdent mutuellement leurs champs (mise à jour perdue : un drapeau, un favori, un statut). Le cas s'est produit en production le jour où la détection des communes a travaillé en tâche de fond pendant une validation d'audit. Seule la mutation est verrouillée : le calcul (analyse, réseau, réécriture du GPX) reste en dehors, pour ne pas geler les gestes de l'interface.

```json
[
  {
    "id": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
    "name": "Itinéraire vélo de Reims",
    "source": "Strava",
    "source_url": "https://www.strava.com/routes/...",
    "activity_type": "cycling",
    "filename": "Itine_raire_ve_lo_de_Reims.gpx",
    "import_date": "2026-07-10T13:00:53.133053+00:00",
    "stats": {
      "start_point": { "lat": 49.03, "lon": 4.03, "alt": 83.0 },
      "end_point": { "lat": 49.03, "lon": 4.03, "alt": 83.0 },
      "distance_m": 45213.4,
      "positive_elevation_m": 320.5,
      "negative_elevation_m": 318.2,
      "alt_min_m": 72.0,
      "alt_max_m": 215.0,
      "points_count": 1240,
      "duration_s": 5400.0
    },
    "hash": "sha256:91a5d3aa7185523b717b4169884d6ee48afa613cd10c0a9bdae75d18a900becb",
    "favorite": false,
    "is_displayed": false,
    "audit_status": "needs_review",
    "audit_archived": false,
    "multiride_status": "pending",
    "multiride_complete": false,
    "communes_completed": false,
    "communes_status": "none",
    "altimetrie_validated": false,
    "altimetrie_climb_count": 6,
    "altimetrie_validated_climb_count": 2,
    "altimetrie_dplus_m": 2106.4,
    "tunnels_status": "waiting_validate",
    "tunnels_count": 3,
    "tunnels_validated_count": 1,
    "weather_updated_at": "2026-12-17T13:20:00Z"
  }
]
```

**Statut d'audit** (`audit_status`) : `"clean"` (auditée sans anomalie, ou corrections appliquées) ou `"needs_review"` (anomalies détectées à l'import). Une trace non `"clean"` **n'est pas candidate** à l'édition caméra : elle est redirigée vers la vue `/audit`. Le statut est posé à l'import (détection AR + RP sur les points du GPX) et repasse à `"clean"` par `audit_validate`.

**Archivage de l'audit** (`audit_archived`) : `true` quand un audit **appliqué** a laissé une archive dans le dossier de la trace (`audit.json`). Ce drapeau, lu par la carte du circuit, **colore** l'icône `mdi-map-marker-path` d'accès à la vue `/audit`, présente pour **toute trace propre** : **verte** quand il est vrai (« Voir les anomalies de la source » — anomalies et traitements consultables), **bleue** quand il est faux (« Modifier la source » — la vue charge le GPX, sans anomalie, pour les déports et portions). Posé par `audit_validate`, en même temps que `"clean"` ; absent des registres antérieurs → `false` (ces audits n'ont pas laissé d'archive, et les corrections ne sont pas restituables).

**Statut des passages multiples** (`multiride_status`) : `"none"` (détection jouée, aucune portion répétée), `"pending"` (au moins un segment reste sans verdict — **l'édition caméra est fermée**) ou `"validated"` (tous les segments jugés). Il vaut `null` pour une trace dont la détection n'a pas été jouée : la valeur est **permissive**. Posé par `multiride_detect` (`none`/`pending`) et **reposé par chaque geste** — approbation, fusion, faux positif, annulation, édition de bornes : `validated` dès que le geste laisse **tous** les segments jugés, `pending` sinon. Aucun enregistrement global n'est demandé à la sortie de la vue. `get_traces` aligne les registres antérieurs (`settle_complete_validations`, fichier compris) : une détection complète restée `pending` est validée, et une validation globale posée alors qu'un segment reste sans verdict est retirée. Comme `audit_archived`, ce champ évite à la carte du circuit de lire un fichier pour connaître l'état de la trace.

**Complétude des passages multiples** (`multiride_complete`) : `true` quand **chaque segment** de la détection a reçu un verdict — approuvé ou écarté. Depuis la validation automatique, `validated` implique `complete` pour une détection non vide ; le champ reste stocké séparément car il est calculé sur les segments et sert au rattrapage. `null` sur un registre antérieur au champ ; `get_traces` le calcule depuis `multiride.json` et le persiste au premier chargement (rattrapage idempotent). La carte du circuit s'en sert pour l'icône `mdi-repeat` : **orange foncé** si la principale a des segments sans verdict, **orange clair** si la principale est complète mais l'alternative non, **verte** quand les deux sont complètes, blanche sans segment.

**Détection des communes** (`communes_status`, `communes_completed`) : `communes_status` est le **tri-état** — `"none"` (aucune description), `"partial"` (description écrite, mais **plus de 5 %** de la trace hors de toute commune : trace hors couverture, ou artefact `communes.geojson` incomplet), `"complete"`. Le booléen hérité `communes_completed` n'est `true` que pour `"complete"` : une détection partielle n'est pas considérée terminée, et la carte du circuit affiche l'icône `mdi-city` en **jaune** (clic : fenêtre de consultation, pour relancer). `communes_status` absent d'un registre antérieur est dérivé de `communes_completed` **au chargement**, sans réécriture. Une trace `"none"` est éligible au rattrapage automatique du lancement ; une trace `"partial"` ne l'est pas — le recalcul est **manuel**. Posés par `communes_detect_hermes` (et le moteur Overpass historique), reposés à `"none"` et `false` par `audit_validate` — le GPX réécrit change la géométrie de la trace — et par `communes_reset`.

**Validation de l'altimétrie** (`altimetrie_validated`) : `true` quand l'**opérateur** a sauvegardé l'analyse depuis la vue `/altimetrie` — la première sauvegarde vaut validation du profil et des montées. L'information **absente** vaut `false` : la génération automatique du fichier (import d'une trace propre, validation d'audit) n'est qu'une proposition, elle ne vaut pas validation. Posé par `altimetrie_save`, reposé à `false` par `altimetrie_detect` (recalcul explicite ou génération à l'ouverture) et par `audit_validate` (le GPX réécrit produit une nouvelle analyse). L'icône combinée du circuit ne s'appuie plus sur ce drapeau : elle suit les validations **individuelles** (voir les compteurs ci-dessous).

**Nombre de montées** (`altimetrie_climb_count`) : nombre de montées de `altimetrie.json`, posé par `altimetrie_save`, `altimetrie_save_examination` et `altimetrie_detect`. Il permet à la carte de distinguer une analyse **sans montée** d'une analyse absente, sans relire le fichier. `null` sur un registre antérieur ou quand aucune analyse n'existe ; `get_traces` le calcule dès qu'`altimetrie.json` existe (rattrapage idempotent) et le persiste. `audit_validate` le repose à `null`, la régénération qui suit le réécrivant.

**Montées validées** (`altimetrie_validated_climb_count`) : nombre de montées dont le marqueur d'examen (`valide`) est posé. L'icône du circuit compare ce compteur à `altimetrie_climb_count` : montées incomplètes de la principale → orange foncé, de l'alternative → orange clair, et l'état final n'est atteint qu'une fois tout validé. Posé par `altimetrie_save`, `altimetrie_save_examination` (bascule immédiate d'une montée) et la synchronisation alternative ; une détection le repose à `0`. `null` sur un registre antérieur ; `backfill_climb_count` le relit pour la principale et l'alternative.

**D+ lissé** (`altimetrie_dplus_m`) : somme des écarts positifs du **profil lissé** d'`altimetrie.json`, en mètres. C'est le dénivelé que la carte du circuit affiche : les `stats.positive_elevation_m` d'import ne le sont **jamais**, car ils additionnent le bruit altimétrique point à point du GPX (à 13 m de pas médian, 1 m d'écart médian, ils doublent souvent le chiffre d'un outil de routage). Le D+ est indépendant du seuil de détection des montées — une route vallonnée sans montée détectée en a un. Posé par `altimetrie_detect` et `altimetrie_save` ; `null` quand aucune analyse n'existe (la carte n'affiche alors **aucun D+**) ou sur un registre antérieur, auquel cas `get_traces` le calcule depuis le fichier (rattrapage idempotent). Une régénération efface d'abord le champ : si elle échoue, aucun D+ périmé n'est affiché.

**Tunnels** (`tunnels_status`, `tunnels_count`, `tunnels_validated_count`) : `tunnels_status` vaut `waiting_validate` (fichier présent avec au moins un tunnel, pas encore validé par l'opérateur), `success` (validation opérateur, ou détection sans tunnel), `error`, `not_configured` ou `missing_pbf`. `tunnels_count` est le nombre de tunnels **logiques** — un groupe fusionné compte une fois. `tunnels_validated_count` compte les groupes dont **tous** les tronçons portent le marqueur d'examen : l'icône combinée `mdi-tunnel` / `mdi-terrain` compare les deux compteurs — tunnels incomplets de la principale → orange foncé, tous validés côté principale mais incomplets côté alternative → orange clair, puis passage aux montées. Ces champs alimentent la carte sans relire `tunnels.json`. `null` sur un registre antérieur ; `get_traces` fait un rattrapage pour les fichiers déjà présents (`backfill_state`). `audit_validate` les repose à `null` et supprime le fichier, la géométrie ayant changé.

**Météo** (`weather_updated_at`) : date ISO 8601 UTC de la dernière
récupération météo réussie pour ce circuit, toutes sources et dates confondues.
Le module `weather` la pose avec le résumé de fraîcheur ; la carte du circuit
la lit sans ouvrir les fichiers météo. Absente d'un registre antérieur au module →
`null` : aucune donnée météo n'est signalée. Une réécriture du GPX d'une source
efface ses données météo et recalcule cet horodatage.

**Champs retirés** : `cleaning_status` et `cleaning_phase` ont disparu avec l'ancien module de nettoyage. Les registres qui les contiennent sont traités comme « pré-audit » (voir ci-dessous).

**Rétrocompatibilité et registres pré-audit (D1)** : `favorite`, `is_displayed`, `audit_archived`, `communes_completed`, `communes_status`, `altimetrie_validated`, `altimetrie_climb_count`, `altimetrie_validated_climb_count`, `altimetrie_dplus_m`, `tunnels_validated_count`, `multiride_complete` et `weather_updated_at` ont `#[serde(default)]`, `audit_status` a `#[serde(default = "default_audit_status")]` (valeur `"needs_review"`) — un `traces.json` sans ces champs se charge donc sans erreur. `communes_status` absent est dérivé de `communes_completed` au chargement. `multiride_complete` est le seul à distinguer « absent » (`null`) de « faux » : c'est ce qui permet à `get_traces` de le rattraper une seule fois. En revanche, un registre au **format pré-audit**, c'est-à-dire contenant la clé `"cleaning_status"`, est **détecté et ignoré** par `load_registry` : la liste retournée est vide et le fichier **n'est jamais réécrit par le chargement**. Les traces concernées disparaissent de l'interface, mais leurs dossiers et fichiers GPX restent **intacts sur disque** (aucune perte de données). Le registre est réécrit au nouveau format au prochain import ; les entrées de l'ancien format ne sont alors plus référencées.

### `traces/{trace_id}/trace.geojson` — LineString GeoJSON

Feature GeoJSON (LineString) d'une trace, générée à l'import et mise en cache,
dans le dossier de la trace (nom **uniforme** `trace.geojson`).
`properties.id` contient l'UUID pour la liaison avec `TraceMetadata`.
Écriture atomique (tmp + rename). Régénérée depuis le GPX si absente.

### `traces/{trace_id}/keyframes_169.json` / `keyframes_43.json` — Keyframes persistés (édition caméra)

Jeux de keyframes sérialisés en JSON pour la vue d'édition caméra, dans le
dossier de la trace.
**Un fichier par ratio d'écran** : `keyframes_169.json` (16:9) et
`keyframes_43.json` (4:3) — chaque ratio dispose de son propre cadrage
(les viewports de référence sont 1920×1080 et 1440×1080, même hauteur, seul le
champ horizontal diffère). Le ratio d'un jeu sauvegardé est déduit de son champ
`viewport` côté frontend (`saveKeyframes`).
Le contenu est un `KeyframeSet` (type TS, sérialisé par le frontend) :
`trace_id`, `total_distance_m`, `total_duration_ms`, `viewport`, `sample_rate_m`, `keyframes[]`.
Chaque keyframe porte deux champs optionnels :
- `locked` (booléen) : le verrou du segment qui **part de ce keyframe** en mode
  validation (absent = déverrouillé, sans signification sur le dernier keyframe) ;
- `marks` (tableau de nombres) : les **traits bleus** posés en mode validation
  dans ce segment — distances (m) du curseur d'avancement au moment de chaque
  pose (plusieurs possibles). **Persistés** : réaffichés à la réouverture de la
  vue, supprimés quand le segment est verrouillé.
Verrous et marques sont réinitialisés à la régénération des keyframes.

Les fichiers de l'**alternative** portent en plus, après la synchronisation
d'héritage (`alternative_sync_keyframes`) :
- sur un keyframe copié : `inherited: true`, `inheritedFromDistance` (distance
  du keyframe principal d'origine) et, si le segment est validé, `locked` ;
- sur un keyframe détaché par l'opérateur : `localOverride: true` (plus de
  `inherited`, verrou levé) — il n'est plus réécrit par la synchronisation ;
- à la racine : `displacedKeyframes[]` (keyframes propres remplacés dans les
  plages héritées — y compris ceux qui portaient un verrou local, la principale
  faisant foi — conservés pour rendre un changement de raccord réversible) et
  `inheritanceRaccordM` (distance de raccord appliquée, m).

Ces champs sont ignorés par le fichier de la principale et rétrocompatibles :
le backend traite le JSON de manière transparente (`serde_json::Value`).
Chaque clé optionnelle inconnue traverse le round-trip front sans être perdue.
Le backend traite le JSON de manière transparente (`serde_json::Value`), sans validation structurelle côté Rust.
Écriture atomique (tmp + rename). Le dossier de la trace est créé automatiquement à la première sauvegarde.

> **Invalidation par l'audit** : la réécriture du GPX par « Appliquer » supprime les **deux**
> fichiers keyframes (16:9 et 4:3), **`pauses.json`** et **`labels.json`** — la géométrie a changé,
> l'édition caméra repart de zéro. C'est la perte annoncée par le dialogue de déverrouillage d'un
> audit appliqué (édition 3D au-dessus de `Audit.Application.seuilVerrouEdition`) et par la
> confirmation d'application quand un taux > 0 est connu.

> **Suppression** : quand une trace est supprimée (`delete_trace`), son **dossier entier**
> `traces/{trace_id}/` est supprimé (GPX, backup `.orig`, archive d'audit, GeoJSON, keyframes,
> pauses, étiquettes) — la cascade est implicite.

### `traces/{trace_id}/pauses.json` — Pauses caméra (édition caméra)

Pauses de la vue d'édition caméra : arrêts du parcours à une distance donnée,
avec une durée et un état caméra propre. **Un seul fichier par source**,
indépendant du ratio d'écran (contrairement aux keyframes) :

- principale : `traces/{trace_id}/pauses.json` ;
- alternative : `traces/{trace_id}/alternative/pauses.json`.

Le contenu est un `PauseSet` (type TS `src/algorithms/pauses.ts`, sérialisé
par le frontend, **snake_case**) :

```json
{
  "trace_id": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
  "pauses": [
    {
      "distance_from_start_m": 1234.5,
      "duration_s": 5,
      "cam": { "lng": 7.1, "lat": 43.2, "zoom": 16, "bearing": 120, "pitch": 60 }
    }
  ]
}
```

- `distance_from_start_m` : distance cumulée de l'arrêt (m), identité de la
  pause (pas deux pauses à moins de 1 m) ;
- `duration_s` : durée de l'arrêt en secondes entières, **0..60** ;
  **`0` = pause infinie** (reprise manuelle) ;
- `cam` : point de vue caméra de l'arrêt (`lng`, `lat`, `zoom`, `bearing`,
  `pitch`), indépendant des keyframes.

Le fichier est édité par le mode « pauses » de la vue d'édition ; la
sauvegarde est automatique (debounce 300 ms). Rust écrit le JSON de manière
transparente (`serde_json::Value`), sans validation structurelle, avec une
écriture atomique tmp + rename.

Les pauses ne sont **pas** héritées de la principale par la synchronisation
des keyframes : chaque source a les siennes.

> **Invalidation** : la réécriture du GPX par l'audit supprime aussi
> `pauses.json` ; republier une trace alternative (`alternative_write_gpx`)
> supprime `alternative/pauses.json` avec les analyses et keyframes alternatifs.

### `traces/{trace_id}/labels.json` — Étiquettes SVG (édition caméra)

Étiquettes de la vue d'édition caméra : panneaux SVG posés à une distance du
parcours, affichés de `pre_m` avant leur ancre à `post_m` après. **Un seul
fichier par source**, indépendant du ratio d'écran :

- principale : `traces/{trace_id}/labels.json` ;
- alternative : `traces/{trace_id}/alternative/labels.json`.

Le contenu est un `LabelSet` (type TS `src/algorithms/labels.ts`, sérialisé
par le frontend, **snake_case**) :

```json
{
  "trace_id": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
  "labels": [
    {
      "id": "8f3c1d2e",
      "auto": "start",
      "distance_from_start_m": 0,
      "folder": "",
      "base": "start__green__500",
      "orientation": "center",
      "pre_m": 0,
      "post_m": 1000,
      "zoom_pct": 100,
      "lng": 7.1234,
      "lat": 43.5678
    }
  ]
}
```

- `id` : identifiant UUID de l'étiquette (plusieurs étiquettes peuvent
  partager une même distance) ;
- `auto` : **optionnel** — origine automatique `start` | `end` | `distance`
  (issue des paramètres `Edition.Etiquettes.{Depart,Distance,Arrivee}`).
  Absent = étiquette posée manuellement. Une étiquette automatique est
  régénérée par le paramétrage, en lecture seule dans le widget et non
  déplaçable sur la carte ; sa suppression (ou le décochage) la retire ;
- `distance_from_start_m` : distance cumulée de l'ancre (m) — pilote la
  timeline, la fenêtre pré/post et la navigation ;
- `folder` / `base` : source du SVG dans le catalogue fusionné (voir
  ci-dessous) ;
- `orientation` : `center` | `left` | `right` (variante de la queue) ;
- `pre_m`, `post_m` : fenêtre de visibilité avant/après l'ancre, **0..5000 m**
  par pas de 100 m (**1000 m par défaut**, paramétrable) ;
- `zoom_pct` : zoom de rendu, **50..250 %** par pas de 10 % (redimensionnement
  vectoriel du SVG, offset de la pointe recalculé) ;
- `lng`, `lat` : **optionnels** — coordonnée géographique de la pointe quand
  l'étiquette est déplacée sur la carte, **éventuellement hors de la trace**.
  Absents, la pointe se pose sur le parcours à `distance_from_start_m`. Un
  déplacement sur la timeline efface ces champs (retour sur la trace) ; un
  déplacement sur la carte ne change ni la distance ni la fenêtre pré/post.

Rust écrit le JSON de manière transparente (`serde_json::Value`), sans
validation structurelle, avec une écriture atomique tmp + rename. L'existence
(ajout/suppression), les déplacements (timeline, carte) et la génération des
étiquettes automatiques sont sauvegardés automatiquement (debounce 300 ms) ;
orientation, fenêtre et zoom sont validés explicitement dans le widget.

> **Étiquettes automatiques** : Départ (distance 0, sans pré-visualisation),
> Arrivée (distance totale, sans post-visualisation) et Distance (un palier
> tous les 10 km strictement avant l'arrivée, marge de 50 m). Le modèle choisi
> pour Distance (`km-10__couleur__niveau`) fournit couleur et niveau ; les
> paliers dérivent le préfixe `km-<n>`. Les trois sets sont régénérés quand
> leurs paramètres changent.

> **Invalidation** : la réécriture du GPX par l'audit supprime aussi
> `labels.json` ; republier une trace alternative (`alternative_write_gpx`)
> supprime `alternative/labels.json` avec les analyses, keyframes et pauses
> alternatifs.

### Catalogue des étiquettes SVG — dossiers fusionnés

Le sélecteur d'étiquettes lit deux dossiers en **fusion** :

| Source | Emplacement | Droits |
|---|---|---|
| Bundle | `{resource_dir}/etiquettes/` (déclaré dans `tauri.conf.json` → `bundle.resources`) | lecture seule |
| Utilisateur | `{app_data_dir}/../com.jean-marc.baubet.visugps2/etiquettes/` (macOS : `~/Library/Application Support/com.jean-marc.baubet.visugps2/etiquettes/`) | lecture/écriture, créé au besoin |

- Parcours **récursif** des sous-dossiers ; à chemin relatif identique, le
  fichier utilisateur **surcharge** celui du bundle.
- Seules les variantes `*__center.svg` sont listées ; les variantes
  `left`/`right` sont résolues à la demande (repli sur `center`).
- Les bases `km-*` figurent dans le catalogue : le **sélecteur manuel** les
  exclut, tandis que le **paramétrage des étiquettes de distance** choisit une
  base `km-10…` comme modèle (les autres paliers sont déduits).
- Convention de nommage : `Texte__couleur__intensité__orientation.svg`
  (ex. `start__green__500__center.svg`).

### `traces/{trace_id}/groupes.json` — Groupes de préparation

Les groupes sont séparés du cache météo et de la liste globale des capitaines.
Le fichier est écrit atomiquement et n'est jamais écrasé lorsqu'il est
illisible, d'une version inconnue ou rattaché à une autre trace.

```json
{
  "version": 1,
  "traceId": "…",
  "groups": [
    { "id": 1, "captain": "Jean", "departure": "08:30", "speedKmh": 22.5, "variant": "main" }
  ]
}
```

`id` est le cran 1–10, stable et affiché à l'opérateur (raccourcis clavier).
Le prénom est non vide et choisi dans le paramètre global
`Weather.Groupes.Capitaines`; l'heure est au format `HH:MM`, la vitesse est
strictement positive et la source vaut `main` ou `alternative`. Supprimer un
groupe libère son cran sans renuméroter les autres. Les groupes sont triés par
cran à l'enregistrement.

La liste des capitaines est un paramètre d'application (`type = "string_list"`)
stocké dans le `config.toml` du mode et édité dans **Paramètres > Météo —
Groupes**. Elle est présentée triée par ordre alphabétique. Au démarrage, si ce
paramètre n'a pas de surcharge, les anciens `capitaines.json` et les prénoms
des groupes existants servent à l'amorcer. Les anciens fichiers
`capitaines.json` ne sont plus utilisés ensuite.

### `traces/{trace_id}/weather_YYYYMMDD.json` — Prévisions par date

Un fichier par date porte les deux sources possibles (`main`, `alternative`) ;
il est écrit atomiquement et n'est jamais écrasé lorsqu'il est illisible,
d'une version inconnue ou rattaché à une autre trace.

```json
{
  "version": 1,
  "traceId": "…",
  "date": "2026-12-18",
  "main": {
    "fetchedAt": "2026-12-17T13:20:00Z",
    "timezone": "Europe/Paris",
    "utcOffsetSeconds": 3600,
    "gpxHash": "sha256:…",
    "model": "best_match",
    "hours": ["07:00", "08:00", "…", "19:00"],
    "samples": []
  },
  "alternative": null
}
```

- Chaque source-date porte sa propre date de récupération (`fetchedAt`, ISO
  8601 UTC), son fuseau et son décalage, le hash du GPX utilisé et la grille
  des heures locales de 07:00 à 19:00.
- **Échantillons** : un point tous les 5 km et à chaque sommet (remplacement du
  point de 5 km le plus proche s'il est à moins de 1,5 km, sinon ajout),
  marqués `marker` et `summit`. Les tableaux de valeurs (`temperatureC`,
  `windKmh`, `windGustKmh`, `windDirectionDeg`, `precipitationMm`,
  `cloudCoverPct`, `weatherCode`, `snowfallCm`, `sunshineDurationS`,
  `freezingLevelM`) sont alignés sur `hours`. Une valeur absente vaut `null` et
  n'est jamais extrapolée. `windAtAltitude` conserve le niveau de pression
  retenu pour l'altitude du point.
- L'altitude des échantillons et du profil météo vient du profil lissé de
  `altimetrie.json` (repli sur le GPX si l'analyse est absente).

Les fichiers `weather_YYYYMMDD.json` antérieurs à la date du jour sont purgés
au chargement de la vue et avant une récupération. L'ancien fichier unique
`weather.json` est migré au premier chargement vers `groupes.json` et les
fichiers quotidiens, puis supprimé.

La grille est **indépendante des groupes** : modifier l'heure de départ, la
vitesse ou la source d'un groupe ne change pas le cache météo. Toute
réécriture du GPX d'une source (audit, alternative, lissage d'altitude des
tunnels) efface les données météo de cette source ; les groupes sont
conservés.

**Acquisition** : `weather_fetch_day` demande à Open-Meteo la date cible pour la
source principale, et aussi pour la source alternative dès que son GPX existe —
même si aucun groupe de préparation ne l'utilise. Les demandes sont faites dans
le fuseau local de l'opérateur, sur la plage 07:00–19:00, avec l'altitude
altimétrique par échantillon et par lots de 50 points. Les variables générales
et les huit niveaux de pression du PRD sont demandés ; seul le niveau le plus
proche de l'altitude du point est conservé (`windAtAltitude`, avec l'altitude
réelle, l'écart et la mention `estimated` en repli). Un échec HTTP ou réseau,
une journée entièrement vide ou une réponse incomplète n'écrit rien : le cache
antérieur reste consultable. La date `fetchedAt` est l'horodatage UTC de
l'écriture ; `weather_updated_at` du registre reprend la plus récente de toutes
les sources et dates du circuit.

Le **profil de passage** d'un groupe n'est pas persisté :
`weather_profile` le recalcule à partir de cette grille, du GPX source et de
la référence altimétrique à chaque changement d'horaire, de vitesse ou de
groupe. Il renvoie aussi `elevationProfile`, le relief lissé natif de
`altimetrie.json` (50 m) projeté sur la distance météo. Il n'écrit ni fichier
ni registre.

**Visualisation** : les réglages `Weather.Visualisation.*` pilotent les courbes
et la carte sans recalcul de cache : axe X et pas `kmParPixel` (0,025 à
0,0875), échelles automatiques ou manuelles, huit seuils de température
`CouleursTemperature`, palette du vent `CouleursVent`, style des rafales
`Rafales` (opacité et type de trait), couleur et opacité du remplissage des
précipitations (`CouleursPrecipitations`), profil altimétrique et mini-widgets
de carte. La liste globale des capitaines est `Weather.Groupes.Capitaines`.

### `traces/{trace_id}/alternative/` — Trace alternative

Trace **dérivée** d'une trace principale `clean`, créée depuis la vue Audit par
déports et/ou modifications de portion. Elle vit dans un sous-dossier de la
trace principale : supprimer celle-ci (ou son dossier) supprime l'alternative,
la cascade est donc implicite.

```
traces/{trace_id}/alternative/
├── alternative.json     # état éditable : trace de travail + éditions
├── alternative.gpx      # GPX publié (généré depuis l'état)
├── trace.geojson
├── altimetrie.json | tunnels.json | communes.json | multiride.json
├── keyframes_169.json
├── keyframes_43.json
├── pauses.json
└── labels.json
```

**`alternative.json`** (écriture atomique) :

```json
{
  "version": 1,
  "traceId": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
  "baseHash": "sha256:…",
  "updatedAt": "2026-12-04T10:00:00Z",
  "publishedAt": "2026-12-04T10:05:00Z",
  "publishedStateHash": "sha256:…",
  "points": [ { "id": 1, "lat": 43.0, "lon": 7.0, "ele": 120.0 } ],
  "edits": [ { "id": "edit-1", "kind": "portion", "segments": [], "insertedIds": [] } ]
}
```

- `baseHash` est l'empreinte du GPX principal au moment de la dérivation
  (traçabilité ; l'invalidation est portée par le cycle de vie).
- `points` et `edits` reprennent les types de l'archive d'audit : les commandes
  d'édition (`audit_apply_edit`, `audit_reroute_segment`, `audit_undo_edit`,
  `audit_remove_edit`) s'appliquent sans traduction.
- `publishedAt` et `publishedStateHash` permettent de savoir si le GPX publié
  correspond encore à l'état : `needsPublish` compare l'empreinte courante
  `points + edits` à `publishedStateHash`.
- Un état sans aucune modification n'est **pas** conservé : la dernière
  modification supprimée efface l'état (et la méta), sauf si un GPX est publié,
  auquel cas sa suppression est demandée à l'opérateur.

**Publication** (`alternative_write_gpx`) : le GPX est écrit depuis l'état avec
l'entête du GPX principal (attributs `<gpx>`, `<metadata>`, `<trk><name>`
suffixé « (alternative) ») ; le bloc d'audit de la principale n'est pas repris,
un marqueur `<extensions><alternative>` mentionne la dérivation. `trace.geojson`
est régénéré, les **analyses et keyframes alternatifs sont supprimés** (la
géométrie a changé) et la méta est mise à jour : `distanceM` (stats du GPX),
`publishedAt`, `dplusM` remis à `null`, statuts d'analyses remis à zéro. Aucun
backup `.orig` n'est posé : l'alternative est un artefact dérivé.

**Méta du registre** (`TraceMetadata.alternative`, absente tant que
l'alternative n'existe pas) : `distanceM`, `gpxHash`, `dplusM`, `publishedAt`,
`updatedAt`, `altimetrieValidated`, `altimetrieClimbCount`, `tunnelsStatus`,
`tunnelsCount`, `communesStatus`, `multirideStatus` et `multirideComplete`.
Elle permet à la carte du circuit et aux vues d'afficher l'état sans lire de
fichier. Le champ est additif et rétrocompatible (`#[serde(default)]`).

**Analyses et keyframes** : `alternative/altimetrie.json` est généré à la
publication du GPX (best-effort, comme après une validation d'audit) ; les
quatre commandes `altimetrie_*` et les commandes keyframes acceptent
`variant: "alternative"`. Le fichier porte le `traceId` de la trace principale
— le sous-dossier fait foi — et la méta alternative reçoit
`altimetrieValidated`, `altimetrieClimbCount` et `dplusM`, sans toucher aux
champs de la principale. Les keyframes alternatifs vivent dans
`alternative/keyframes_169.json` / `keyframes_43.json`. À l'ouverture de
l'édition caméra de l'alternative, `alternative_sync_keyframes` aligne les
parties communes sur ceux de la principale **hors zone de raccord**
(`Edition.Alternative.raccordM`) et y recopie leurs verrous ; les keyframes
propres remplacés sont conservés dans `displacedKeyframes`.

`alternative/tunnels.json` suit la même règle : `tunnels_save` en variante
applique le lissage au **GPX alternatif**, met à jour `gpxHash` et la distance
de la méta, puis régénère l'altimétrie alternative. Les keyframes alternatifs
sont **conservés** (les coordonnées ne changent pas), comme pour une validation
de tunnels sur la principale.

`alternative/communes.json` est produit par `communes_detect_hermes` en
variante : le serveur reçoit les points du **GeoJSON alternatif**, le lissage
client (`Communes.Detection.minKeepKm`) et la couverture partielle s'appliquent
à la longueur de la trace alternative, et le statut est écrit dans
`communesStatus` de la méta — jamais dans les champs de la principale.

`alternative/multiride.json` est produit par la même chaîne que la principale,
avec `source = "alternative.gpx"` : la détection est lancée à la publication
(best-effort), les gestes et la validation réécrivent le fichier alternatif et
posent `multirideStatus` / `multirideComplete` dans la méta. La validation
alternative ne lève aucune barrière sur la principale ; elle sert sa propre
édition caméra.

**Synchronisation** : après la publication, la commande rejoue la
synchronisation principale → alternative (`clés d'origine`, tombstones, bornes
projetées, structures, lissage des tunnels). C'est ce qui rattrape une
modification faite **avant** la création de l'alternative. Les écritures
ultérieures de la principale déclenchent la même synchronisation, et
`alternative_sync` la rejoue à l'ouverture des vues de l'alternative.



### `traces/{trace_id}/audit.json` — Archive d'audit

État complet du travail d'audit, **créé dès l'import d'une trace non propre** puis écrit
**au fil des actions** (avenant à la décision 6 : les findings ne sont plus volatils). Sans
cette archive, ni la reprise d'une session interrompue ni la consultation d'un audit appliqué
ne seraient possibles. Une trace **propre sans archive** en crée une au premier geste de
l'éditeur de source (déport, portion) : les points sont alors lus directement dans le GPX par
`get_trace_points`, sans détection — les doublons que la détection consolide sont conservés.

**Quand le fichier est écrit** (écriture **atomique** tmp + rename) :

| Événement | Écrit par | `validated` écrit |
|---|---|---|
| Import d'une trace `needs_review` (résultat de la détection) | `write_import_audit_archive` | `false` |
| Détection initiale depuis la vue (archive absente) | `audit_save_state` | `false` |
| Édition de la source d'une trace **propre sans archive** (déport, portion) | `audit_save_state` | `false` |
| Chaque traitement : suppression, routage, faux positif, retrait du faux positif, annulation ; chaque édition de trace (déport, portion, ré-routage, suppression, annulation) | `audit_save_state` | `false` |
| Validation (`audit_validate`), après la réécriture du GPX | `audit_save_state` | `true` |

L'écriture à l'import est **best-effort** : un échec est loggé et n'empêche pas l'import ; la
vue `/audit` relance alors la détection si l'archive manque. Les **aperçus** — réglage des poignées de
suppression ou de routage — n'écrivent **jamais** : seuls les traitements
effectifs sont archivés.

Une modification apportée à un audit **déverrouillé** réécrit l'archive avec
`validated = false` : l'état n'est plus la pièce de consultation mais du travail à réappliquer.
À la prochaine ouverture, si le taux d'édition 3D verrouille encore, un nouveau déverrouillage
permet de reprendre puis d'appliquer ; sous le seuil, la session s'ouvre directement modifiable.

**Sortie de la vue Audit** — la cohérence entre l'archive et le GPX est appliquée
automatiquement (`exitAction` du store, empreinte `utils/auditExit`) :

- **travail applicable** (modifications, anomalies traitées, ou modification *appliquée puis
  supprimée*) : le GPX est réécrit (`audit_validate`) et l'archive réécrite en
  `validated = true`. L'empreinte points + findings évite une réécriture destructrice quand une
  modification ajoutée puis supprimée ramène l'état de départ ;
- **session propre sans travail** : l'archive de travail créée au fil des gestes est supprimée
  (`audit_discard`) — elle n'a rien à restituer et le GPX reste l'original ;
- **mutation annulée sur un audit appliqué** (état revenu au départ) : l'archive est réécrite en
  `validated = true`, le drapeau `false` posé par la mutation étant effacé ;
- **anomalies non traitées sur une trace déjà validée** : `audit_revert` repasse la trace à
  `needs_review`, supprime `communes.json`, `altimetrie.json` et `tunnels.json` et repose leurs
  statuts. `audit_archived`, `multiride.json` et les keyframes sont **conservés** — l'édition 3D
  est bloquée par le statut, et l'archive reste la base de la reprise ;
- **anomalies non traitées sur une trace non validée** : sortie silencieuse, l'archive de
  reprise est conservée.

**Format** (JSON en camelCase, miroir TS `AuditArchive` dans `src/stores/audit.ts`) :

```json
{
  "version": 1,
  "traceId": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
  "updatedAt": "2026-09-16T13:54:01Z",
  "validated": false,
  "params": { "consolM": 0.5, "tolDeg": 20.0, "pairM": 50.0,
              "maxpairs": 5, "segM": 200.0, "closeM": 15.0, "angleDeg": 270 },
  "totalDistanceM": 45213.4,
  "points": [ { "id": 1, "lat": 49.03, "lon": 4.03, "ele": 83.0 } ],
  "findings": [ { "id": "ar-1", "kind": "ar", "status": "corrected",
                  "correction": "delete", "undo": { }, "zoneIds": [12, 13] } ],
  "edits": [ { "id": "edit-1", "kind": "start",
               "segments": [ { "profile": "car", "startId": 120, "endId": 7,
                               "pointIds": [121, 122], "reroutes": 1 } ],
               "insertedIds": [120, 121, 122],
               "anchorBeforeId": null, "anchorAfterId": 7,
               "undo": { "origPts": [ { "id": 1, "lat": 49.03, "lon": 4.03 } ],
                         "firstNo": 1, "absorbedFp": [] } } ]
}
```

- `points` est la **trace de travail** : elle porte l'espace d'index des findings (invariant C4)
  et permet de restituer la carte, la liste et les zones d'anomalie **sans réexécuter la
  détection**.
- `findings` porte les statuts (`pending` / `corrected` / `fp`) et les corrections, ainsi que les
  **enregistrements d'annulation** — ces derniers conservent les points supprimés et le tracé ORS
  remplaçant, seule source du « avant / après » lors d'une consultation.
- `parts` reste l'**emprise de la détection** : elle n'est jamais modifiée. Une correction peut la
  **déborder** — l'opérateur étend la plage jusqu'aux anomalies voisines (le domaine vit côté
  front, `utils/auditRanges.ts`) — et c'est la plage **réellement corrigée** que porte l'undo
  (`origPts`, `firstNo`, ancres gauche/droite), pas l'emprise. Pour une suppression, cette plage
  est l'**intérieur** des deux curseurs : les curseurs eux-mêmes restent dans la trace.
- `edits` porte les **éditions manuelles de la trace**, dans l'ordre d'application :
  `kind` (`start` / `end` / `portion`), `segments` (profil `car` / `bike` / `manual`, bornes et
  points internes à **ids stables**, compteur de ré-routages), `insertedIds` (tous les points
  insérés) et `undo` (points remplacés, rang et faux positifs absorbés). `anchorBeforeId` /
  `anchorAfterId` mémorisent les ancres conservées de part et d'autre du bloc : elles permettent
  de restaurer ou de supprimer l'édition même lorsqu'elle n'est pas la dernière. Le champ est
  **absent des archives antérieures** (`serde(default)` → liste vide) et la **version du format
  reste 1**. Les points insérés par un routage portent l'**altitude ORS** (troisième coordonnée
  demandée à ORS) ; les points manuels portent une altitude interpolée.
- Les **paramètres du détecteur** voyagent avec l'archive : aperçus et éléments de rendu de la
  carte sont reconstruits à l'identique.

**Lecture** (commande `audit_load_archive`) : **tolérante**. Archive absente, illisible, d'une
version de format inconnue ou rattachée à une autre trace → `null`, et le module retombe sur la
détection, qui reste la source de vérité. Aucune erreur n'est remontée à l'utilisateur.

**Écrasement** : le fichier reflète toujours le **dernier** état écrit (pas d'historique de
versions, pas de fusion). Il n'est supprimé que par la suppression de la trace.

**Effets persistés au total** par le module Audit : le **GPX réécrit** (la trace de travail y est
écrite telle quelle, invariant C10), les champs `audit_status` et `audit_archived` du registre, et
cette archive. Le backup `{filename}.gpx.orig` est posé par `audit_validate`,
**une seule fois** — un `.orig` existant n'est jamais écrasé.

> **Héritage** : les fichiers `cleaning.{phase}.json` et `cleaning.{phase}.decisions.json` de
> l'ancien module de nettoyage sont supprimés par la purge **D2c** (voir la note de migration
> ci-dessus). Ils ne sont plus lus ni écrits par aucune version du code.

### `traces/{trace_id}/multiride.json` — Description des passages multiples

Portions de trace **parcourues plusieurs fois** : aller-retour sur un tronçon,
reconnaissance repassant sur une section, boucle locale. Le fichier est le
**contrat de sortie** du module Multiride — il sera consommé par la Visualisation
—, et sert en même temps d'état de travail à la vue `/multiride`.

**Quand le fichier est écrit** (écriture **atomique**, tmp + rename) :

| Événement | Effet |
|---|---|
| Détection (`multiride_detect`) | État neuf, `valide: false` |
| Approbation d'un segment (`multiride_validate_segment`) | Segment marqué `valide`, `valide` **de la détection retombe à `false`** |
| Fusion, faux positif (`multiride_merge_segment`, `multiride_toggle_fp`) | État modifié, `valide` de la détection retombe à `false` |
| Édition des bornes d'un emprunt (`multiride_set_passage_bounds`) | Bornes, kilomètres et coordonnées recalculés depuis le GPX ; bornes d'avant enregistrées (`bornes_avant`), `valide` de la détection retombe à `false` |
| Annulation d'un geste (`multiride_undo_segment`) | Geste défait — verdict, bornes ou fusion —, `valide` de la détection retombe à `false` |
| Réinitialisation (`multiride_reset`) | Détection rejouée à l'identique, `valide` retombe à `false` |
| Validation de la détection (`multiride_validate`) | `valide: true` |

**Tout geste invalide la validation de la détection** : elle portait sur un état
qui n'est plus celui-ci. Les commandes de geste **reposent le statut** du
registre dans la même passe (`multiride_status` repasse à `"pending"`, ou à
`"none"` si la détection ne trouve plus rien), si bien que la barrière de
l'édition caméra se referme sans attendre un rechargement.

**Format** : une `FeatureCollection` GeoJSON à la nomenclature de la
spécification — `properties` global porte le contexte de la trace, les paramètres
actifs, les compteurs d'ajustements et une note expliquant le format ; **une
Feature par emprunt**, dont la géométrie est un `LineString` à **exactement deux
coordonnées** (les bornes `[lon, lat]` d'entrée et de sortie).

```json
{
  "type": "FeatureCollection",
  "properties": {
    "version": 1,
    "trace_id": "cd9e49cb-40fb-43a6-896e-ef2fdde357de",
    "valide": false,
    "source": "CalpePhoto.gpx",
    "date": "2026-09-16T13:54:01Z",
    "trace": { "point_count": 2207, "length_km": 50.54 },
    "parametres": { "tolerance_m": 10.0, "longueur_min_m": 100.0,
                    "pas_echantillonnage_m": 4.0, "fusion_references_m": 100.0,
                    "pas_plafonne": false },
    "ajustements": { "fusions_manuelles": 0, "faux_positifs_exclus": 0,
                     "segments_valides": 0 },
    "note": "Chaque Feature représente un passage. La géométrie LineString ne contient que les 2 points bornes (entrée, sortie). Pour reconstituer la portion de trace, joindre point_entree / point_sortie avec la trace d'origine."
  },
  "features": [
    {
      "type": "Feature",
      "properties": {
        "segment": 1, "passage": 1, "sens": "reference",
        "faux_positif": false,
        "point_entree": 240, "point_sortie": 842,
        "km_entree": 7.62, "km_sortie": 23.06,
        "longueur_km": 15.44, "fusionne": false, "valide": false,
        "origin_key": "mp:9d1c…", "segment_key": "mr:4a7e…"
      },
      "geometry": { "type": "LineString",
                    "coordinates": [[7.49912, 43.77584], [7.49278, 43.79012]] }
    }
  ]
}
```

- `sens` vaut `reference` (premier emprunt du segment), `aller` (même sens que
  celle-ci) ou `retour` (sens inverse) ;
- `point_entree` / `point_sortie` sont des **numéros de points du GPX d'origine**
  (1-based) : c'est la clé de jointure avec la trace, et non un index de la trace
  nettoyée — un point écarté au dédoublonnage ne décale donc pas la
  correspondance ;
- `km_entree` / `km_sortie` sont des distances cumulées **le long de la trace**
  (km), mesurées dans la même métrique que `trace.length_km` ;
- `faux_positif` marque les emprunts d'un segment écarté par l'utilisateur :
  ils **restent** dans le fichier (c'est l'export qui les exclut), sinon une
  réouverture de la vue ne pourrait plus distinguer un segment écarté d'un
  segment ordinaire ;
- `fusionne` marque les emprunts d'un segment ayant subi une fusion manuelle ;
- `origin_key` / `segment_key` : **clés d'origine** de l'emprunt (`mp:…`) et de
  son segment (`mr:…`, ou `mrm:…` après une fusion manuelle), calculées à la
  détection et conservées par tous les gestes. Elles identifient les éléments
  équivalents dans la trace alternative ; absentes des fichiers antérieurs,
  complétées à la lecture.
- `valide`, sur une Feature, marque un segment **approuvé** tel quel — un vrai
  passage multiple. À ne pas confondre avec le `valide` de `properties`, qui est
  la **validation de la détection** et la barrière de l'édition caméra :
  approuver ses segments ne vaut pas valider la détection ;
- `avant_fusion` (absent le plus souvent) porte, sur les seules Features d'un
  segment **fusionné**, les emprunts des deux segments tels qu'ils étaient avant
  la fusion — laquelle est destructive et ne se recalcule pas. L'instantané
  conserve les enregistrements et approbations qu'ils portaient : une chaîne de
  fusions s'annule donc pas à pas, de la plus récente à la plus ancienne ;
- `bornes_avant` (absent le plus souvent) porte, sur un emprunt dont les bornes
  ont été **déplacées à la main**, ses bornes d'avant : numéros de points,
  kilomètres et coordonnées, dans la même forme que celles de la Feature
  (`{"point_entree": 240, "point_sortie": 842, "km_entree": …, "km_sortie": …,
  "entree": [lon, lat], "sortie": [lon, lat]}`). L'instantané est pris à la
  **première** édition de l'emprunt : une annulation rend l'état détecté, et non
  l'état intermédiaire d'un glissement précédent.

**Les gestes, et leurs règles** — un **verdict** (approuvé, écarté) porte sur le
segment dans son état courant, et les deux verdicts s'excluent. Une **fusion**
réorganise la détection sans la juger, et le segment fusionné — un segment neuf
— perd les approbations de ses deux camps. Une **édition des bornes** déplace les
extrémités d'**un** emprunt sans toucher aux autres ni juger le segment : elle est
refusée sur un segment approuvé ou écarté, et coexiste avec une fusion, dont
l'instantané porte alors l'état édité. L'annulation retire le verdict, puis les
bornes, puis la fusion.

**Ajouts au format de la spécification** : `version` et `trace_id` (version
du format et rattachement à la trace, sans quoi la lecture ne pourrait pas
refuser un fichier étranger), `valide` dans `properties` (levée de la barrière),
`faux_positif` (conservation des segments écartés, cf. ci-dessus), `valide` sur
chaque Feature (approbation du segment), `avant_fusion` (annulation d'une
fusion) et `bornes_avant` (annulation d'une édition de bornes). Tous sont
**additifs et facultatifs à la lecture** : la version du format reste `1`, et un
fichier écrit avant leur introduction se relit — son segment fusionné n'est
simplement plus annulable, ses segments pas encore approuvés, et ses bornes pas
encore déplacées.

**Lecture** (commande `multiride_load`) : **tolérante** — fichier absent,
illisible, d'une version inconnue ou rattaché à une autre trace → `null`, et la
vue relance la détection, qui reste la source de vérité. Aucune erreur n'est
remontée à l'utilisateur.

> **Suppression** : le fichier disparaît avec le dossier de la trace
> (`delete_trace`), comme les autres artefacts.

### `traces/{trace_id}/communes.json` — Communes traversées

Description des **communes traversées** par la trace, produite par la commande
`communes_detect_hermes` — le croisement avec les limites administratives
d'OpenStreetMap est fait par le serveur **hermes** sur le dataset servi
(`POST /communes/detect`). La commande historique `communes_detect` (Overpass)
écrit le même format et reste disponible, dormante.

```json
[
  {
    "commune": "Nice",
    "passage": 1,
    "nb_passages_total": 1,
    "km_entree": 0,
    "km_sortie": 5.131,
    "longueur_km": 5.131,
    "ambiguous": false
  },
  {
    "commune": "La Trinité",
    "passage": 1,
    "nb_passages_total": 1,
    "km_entree": 5.131,
    "km_sortie": 8.001,
    "longueur_km": 2.87,
    "ambiguous": false
  }
]
```

- **Tableau racine** d'objets à sept clés, **sans objet englobant ni géométrie** :
  les coordonnées d'entrée et de sortie sont reconstituables depuis la trace et
  les kilomètres. C'est le format de référence de la spécification du module
  (`features/communes/`, `Specifications.md` §3.2), étendu du champ `ambiguous`.
- Une entrée **par passage** : une commune traversée deux fois donne deux
  entrées, numérotées par `passage` sur `nb_passages_total`.
- Kilomètres arrondis au mètre ; `longueur_km` est la **différence des bornes
  arrondies**, l'invariant `longueur = sortie − entrée` tient donc exactement
  dans le fichier écrit.
- **`ambiguous`** : renseigné par hermes quand deux passages de communes
  différentes se chevauchent de plus de 1 m (frontière OSM imprécise). Absent
  des fichiers antérieurs au moteur hermes, il vaut alors `false`.
- **Lissage client** : hermes rend la segmentation **brute**, où chaque
  oscillation de la trace sur une frontière (quatre passages Nice ↔
  Villefranche en 285 m sur une trace réelle) produit un passage de quelques
  dizaines de mètres. Les passages plus courts que
  `Communes.Detection.minKeepKm` (0,5 km par défaut) sont **absorbés dans leur
  voisin le plus long** avant écriture : la couverture reste continue et la
  longueur totale est conservée, seule la répartition change. Deux passages
  séparés par une portion hors couverture ne sont jamais recollés, et un passage
  `ambiguous` n'est ni absorbé ni cible d'absorption. `minKeepKm = 0` conserve
  la segmentation brute du serveur.
- Un tableau **vide** est un résultat : la trace ne traverse aucune commune
  connue (pleine mer, zone absente d'OSM) — ce n'est pas un échec, et le
  drapeau est posé. Quand la trace sort de la couverture du dataset servi, la
  commande le signale au front (`outsideCoverage`) sans distinguer le fichier :
  il reste un tableau vide.
- Nom **uniforme** `communes.json`, comme `audit.json` et `multiride.json` : la
  trace est désignée par son dossier. Écriture **atomique** (`.tmp` puis
  `rename`), et **suppression** par `audit_validate` — le GPX réécrit change la
  géométrie de la trace, la description ne décrit plus cette trace.

> La **restitution** est branchée : la fenêtre ouverte depuis la carte du circuit
> (icône `mdi-city` verte) relit ce fichier par la commande `communes_load` —
> résumé et tableau chronologique des passages. En **mode debug**, la même
> fenêtre peut le supprimer (`communes_reset`) : la détection est alors rejouée.

### `traces/{trace_id}/altimetrie.json` — Profil, segments et montées

Analyse altimétrique d'une trace propre, produite par le module
`gpx_altimetrie` (commandes `altimetrie_detect` / `altimetrie_save`) et générée
automatiquement après nettoyage. **Un seul fichier** porte tout l'état
restaurable de la vue `/altimetrie`.

```json
{
  "version": 1,
  "traceId": "…",
  "source": "trace.gpx",
  "updatedAt": "2026-10-19T12:00:00Z",
  "params": { "pasEchantillonnage": 50, "…": "…" },
  "trace": {
    "totalDistanceM": 12450.3,
    "totalDistanceSampledM": 12400.0,
    "trailingGapM": 50.3,
    "stepM": 50.0,
    "totalPoints": 249
  },
  "profile": [
    { "d": 0.0, "ele": 1000.0, "lat": 45.0, "lon": 6.0 }
  ],
  "segments": [
    {
      "index": 0, "startKm": 0.0, "endKm": 0.3,
      "startProgress": 0.0, "endProgress": 0.0241,
      "categoryId": "pl", "avgSlopePct": 0.5, "dPlusM": 2
    }
  ],
  "climbs": [
    {
      "id": 1, "index": 0, "startKm": 2.45, "endKm": 6.89,
      "startProgress": 0.1968, "endProgress": 0.5534,
      "dPlusM": 312, "avgSlopePct": 7.03,
      "altStartM": 1245.0, "altEndM": 1557.0,
      "mergedCount": 0, "fallback": false, "valide": false,
      "isMerged": false, "isSeparated": false,
      "groupId": null, "mergedParts": null,
      "originKey": "cl:5f2a9c…"
    }
  ],
  "deletedOriginKeys": [],
  "legend": {
    "note": "Bornes hautes exclusives. […]",
    "fenetreCalcul": 100.0,
    "longueurMin": 200.0,
    "categories": [
      { "id": "pl", "label": "Plat", "minPct": -1.0, "maxPct": 1.0 }
    ]
  }
}
```

- `profile` : profil affiché — altitude lissée dont seules les extrémités de la
  trace sont ancrées — échantillonné au pas
  `params.pasEchantillonnage`, avec la position interpolée (`lat`/`lon`). Le
  graphe et la carte n'ont pas besoin de relire le GPX.
- `segments` : segmentation par catégorie de pente (8 catégories, bornes hautes
  exclusives), couvrant la trace sans trou. `startProgress` / `endProgress` sont
  normalisés par la longueur **réelle** ; les distances sont **2D** (Haversine),
  indépendantes de la distance 3D de `TraceStats`.
- `climbs` : montées triées par `startKm`. Montée simple :
  `isMerged = false`, `isSeparated = false`. Montée fusionnée non séparée : une
  entrée `isMerged = true` avec `mergedParts` (bornes et métriques). Groupe
  séparé : **une entrée par membre**, même `groupId`, `isSeparated = true` ; la
  fusion du groupe reconstruit une entrée unique. C'est ce qui rend le fichier
  restaurable, contrairement à un export consolidé.
- Les **bornes** (`startKm` / `endKm`, et celles des `mergedParts`) sont celles
  que l'opérateur a **demandées** : le front les accroche aux points de la trace
  (granularité du GPX), et la reconstruction les **conserve** — seules les
  métriques (`dPlusM`, `avgSlopePct`, `altStartM`/`altEndM`) se lisent sur les
  échantillons de 50 m encadrants. Une borne déplacée ne revient donc pas sur la
  grille d'analyse.
- Les `mergedParts` sont toujours **dans** l'enveloppe et leur union vaut
  `startKm`..`endKm` : la reconstruction rogne les parties sortantes, écarte les
  vides et aligne les deux parties extrêmes sur les bornes de la montée. Une
  fusion ramenée à une seule partie (fallback, édition) cesse d'être fusionnée
  (`isMerged = false`, `mergedParts` absent) — séparation et refusion redonnent
  alors les mêmes bornes.
- `valide` : **marqueur d'examen** de la montée, indépendant de
  `altimetrie_validated` (validation globale du registre). Il alimente le
  compteur d'avancement de la barre et **fige les bornes** jusqu'à son retrait.
  C'est une modification en attente, comme un déplacement de borne : la bascule
  marque l'état modifié et n'est écrite qu'à la sauvegarde. Une montée issue
  d'une séparation, d'une fusion ou d'une création repart à `false`. Champ
  additif et facultatif à la lecture — un fichier antérieur se relit « à
  examiner ».
- `originKey` : **clé d'origine** de la montée (`cl:…`, ou composite
  `clm:[…]` pour une fusion), calculée à la détection et conservée par toutes
  les éditions. Elle identifie la montée équivalente dans la trace alternative ;
  chaque `mergedPart` porte la clé de sa sous-montée. Absente d'un fichier
  antérieur, complétée à la lecture depuis la géométrie courante.
- `deletedOriginKeys` : **tombstones** des montées supprimées par l'opérateur.
  La suppression n'étant pas une modification du GPX, la clé est conservée pour
  que l'alternative créée ensuite retire l'élément correspondant.
- `params` : **instantané** des 14 réglages de traitement `Altimetrie.*` ayant
  produit l'analyse — ce n'est **pas** un réglage. La génération automatique
  (import propre, validation d'audit, lissage des tunnels) et la détection
  explicite lisent les **réglages enregistrés** : surcharges du mode actif,
  puis `default` du schéma, valeurs recadrées sur `min`/`max`. Un changement de
  réglages ne réécrit pas rétroactivement les analyses : la vue compare cet
  instantané aux réglages courants et propose « Recalculer », dont le dialogue
  énumère les écarts (valeur du fichier → valeur courante) et affiche ensuite
  le delta de D+. `preview` et `save` reprennent les paramètres du fichier. Les
  réglages de visualisation (`Altimetrie.Visualisation`) restent applicatifs et
  ne sont pas enregistrés ici.
- Nom **uniforme** `altimetrie.json` ; écriture **atomique** (`.tmp` puis
  `rename`). Lecture **tolérante** (`altimetrie_load`) : absent, illisible,
  version inconnue ou autre `traceId` → `null`, et la vue relance la détection.
- **Invalidation** : `audit_validate` réécrit le GPX ; la génération automatique
  supprime l'ancien fichier puis le régénère. Un échec laisse le fichier absent —
  jamais périmé — et la vue réessaie à l'ouverture.
- **Validation** : le fichier peut exister sans être validé — la génération
  automatique n'est qu'une proposition. Le drapeau `altimetrie_validated` du
  registre (voir `traces.json`) est posé par `altimetrie_save` et reposé à
  `false` par toute régénération (`altimetrie_detect`, `audit_validate`). La
  carte du circuit le lit pour colorer l'icône `mdi-terrain` (jaune à valider,
  verte validée). La validation se fait par le bouton de persistance, par la
  **proposition** qui s'ouvre quand toutes les montées (ou tous les groupes de
  tunnels) sont examinés, ou par **« Sauvegarder et quitter »** dans la modale
  de sortie — qui liste le travail non enregistré ou non validé de chaque
  onglet.
- **Suppression** : le fichier disparaît avec le dossier de la trace
  (`delete_trace`), comme les autres artefacts.

> Les paramètres et commandes sont décrits dans
> [COMMANDS.md](./COMMANDS.md#altimétrie-gpx_altimetriecommandsrs).

### `tunnels.json` — Tunnels détectés et édités

Fichier **unique** du module Tunnels, dans `traces/{trace_id}/tunnels.json`. La
détection **nominale** passe par le serveur hermes (`POST /tunnels/detect`) : la
trace n'est jamais mise en ligne, seuls ses points et `minLengthM` sont
transmis. Le moteur local historique (PBF Geofabrik de la clé USB,
`Osm.Fichiers.dossierPbf`) reste **dormant** ; ses fichiers (`regions.json`,
`regions-geometry.json`, `.osm.pbf`) ne sont **jamais** copiés dans le dossier
de la trace et ne sont plus nécessaires à la détection nominale.

```json
{
  "version": 1,
  "traceId": "cd9e49cb-…",
  "detectedAt": "2026-11-25T10:00:00Z",
  "updatedAt": "2026-11-25T10:00:00Z",
  "pbfFiles": [],
  "params": {
    "distanceToleranceM": 20,
    "angleToleranceDeg": 25,
    "bboxMarginM": 500,
    "bearingWindowM": 30,
    "minRunLength": 2,
    "minLengthM": 25
  },
  "tunnels": [
    {
      "id": "t-001",
      "wayId": "164338236",
      "wayIds": ["164338236", "164338237"],
      "name": "Tunnel de la Giraude",
      "startKm": 12.34,
      "endKm": 13.01,
      "lengthM": 670,
      "detectionMethod": "osm",
      "groupId": null,
      "valide": true,
      "originKey": "tn:7b3e…"
    }
  ],
  "deletedOriginKeys": [],
  "elevationBackups": [
    {
      "tunnelId": "t-001",
      "firstIndex": 418,
      "eles": [312.4, 313.1, 313.9],
      "pointCount": 1204,
      "firstLat": 43.5213471,
      "firstLon": 5.4123382,
      "lastLat": 43.5251019,
      "lastLon": 5.4140081
    }
  ]
}
```

- `detectedAt` vient de la réponse hermes (`detectedAt`), ou de l'horloge locale
  s'il manque ; `null` pour un fichier créé uniquement par des ajouts manuels.
  `pbfFiles` est **vide** en mode hermes : le dataset servi est la seule source.
- `wayIds` liste les ways OSM du tunnel logique (union-find côté serveur) ;
  `wayId` en conserve la première pour la compatibilité. Les deux champs sont
  absents des fichiers produits par le moteur local.
- `lengthM` est **dérivé** : le backend le recalcule à partir des bornes, à la
  détection comme à la sauvegarde. Le frontend ne fait jamais foi.
- `groupId` identifie une **fusion logique manuelle** : les tronçons restent
  distincts et disjoints, sur la carte comme dans le profil. Le `groupId` renvoyé
  par hermes est une identité **physique** répétée à chaque passage (aller et
  retour) : il n'est **pas** importé, sinon les deux passages seraient collés
  dans une seule carte et la carte tracerait une bande continue sur tout le
  trajet. Chaque détection hermes reste un tronçon séparé, les fusions sont
  l'œuvre de l'opérateur.
- Aucune géométrie n'est stockée : la carte découpe `trace.geojson` aux bornes
  kilométriques, comme pour les montées. Les bornes sont celles que l'opérateur
  a placées : un groupe fusionné s'édite par son **enveloppe** — la borne
  d'entrée est le début du premier tronçon, celle de sortie la fin du dernier,
  les tronçons internes et l'écart restant en place.
- `valide` : **marqueur d'examen** du tunnel (du groupe entier : tous ses
  tronçons le portent), indépendant de `tunnels_status`. Il alimente le compteur
  d'avancement et **fige les bornes** jusqu'à son retrait. Une fusion ou une
  séparation remet les tronçons concernés à `false`. Champ additif et facultatif
  à la lecture — un fichier antérieur se relit « à examiner ».
- `originKey` : **clé d'origine** du tronçon (`tn:…`), calculée à la détection
  et conservée par les éditions ; elle identifie le tunnel équivalent dans
  l'alternative. `deletedOriginKeys` conserve les clés des tunnels supprimés
  (tombstones), pour que l'alternative créée ensuite les retire.
- `elevationBackups` : **relevé des altitudes d'origine** des points lissés sous
  les tunnels validés (champ racine, absent quand aucun lissage n'est appliqué).
  Il vit à la racine et non dans `Tunnel` pour **survivre à la suppression** d'un
  tunnel validé, dont les altitudes restent à rétablir. Chaque entrée porte
  l'index du premier point modifié, les altitudes d'origine (`null` = point sans
  `<ele>`) et une empreinte d'indice (nombre de points, coordonnées des bornes)
  qui protège d'une réécriture extérieure du GPX. Invalider, supprimer, fusionner
  ou séparer le groupe restaure les valeurs et retire l'entrée.
- **Lissage d'altitude** : valider un groupe réécrit les `<ele>` des points de
  son **enveloppe** (début du premier tronçon → fin du dernier, écart compris)
  avec une rampe linéaire entre l'altitude du point d'entrée et celle du point
  de sortie. Les points d'ancrage, hors de l'ouvrage, ne sont pas modifiés. La
  réécriture est **ciblée** : seuls les `<ele>` visés changent, l'entête,
  `<metadata>`, le bloc d'audit et les extensions sont copiés octet pour octet —
  le backup `.gpx.orig` n'est jamais touché. Effets de bord : les `stats`
  (D+, D−, altitudes min/max) et l'empreinte (`hash`, SHA256 du fichier) sont
  recalculées et l'analyse altimétrique est **régénérée** (`altimetrie.json`,
  `altimetrie_validated` reposé à `false`). `trace.geojson` n'est pas modifié
  (coordonnées inchangées). Les **keyframes** de l'édition caméra sont conservés :
  la géométrie et les indices ne changent pas, seule l'altitude du traceur y
  reste celle d'avant correction.
- Écriture **atomique** (`.tmp` puis `rename`), lecture **tolérante**
  (`tunnels_load`) : absent, illisible, version inconnue ou autre `traceId` →
  `null`.
- **Validation** : une détection avec tunnels pose `waiting_validate` ; la bascule
  du marqueur d'examen, le bouton « Valider » ou « Sauvegarder » écrivent le
  fichier et posent `success`. Une détection sans tunnel **dans la couverture**
  pose directement `success`.
- **Hors couverture** : un résultat vide hors du dataset servi pose
  `outside_coverage` (fichier vide écrit s'il n'existait pas) ; un fichier
  existant n'est **jamais** écrasé. Ce statut n'est pas repris automatiquement,
  la relance reste manuelle.
- **Invalidation** : `audit_validate` réécrit le GPX, supprime `tunnels.json` et
  repose les champs du registre ; la file frontend relance la détection hermes.
  Une relance de la détection (`tunnels_detect_hermes`) commence par **rétablir**
  le lissage d'altitude : le GPX revient à ses valeurs d'origine, l'analyse
  altimétrique est régénérée, et les marqueurs d'examen sont retirés avant
  l'écrasement du fichier. Un `audit_validate` ultérieur re-sérialise le GPX
  lissé puis supprime `tunnels.json` : la correction devient définitive.
- **Suppression** : le fichier disparaît avec le dossier de la trace
  (`delete_trace`).

**Support OSM (moteur local dormant)** :

```
{clé USB}/osm-data/
├── regions.json                       # catalogue Geofabrik allégé, 554 régions
├── regions-geometry.json              # géométries GeoJSON des régions (~2,8 Mo)
├── provence-alpes-cote-d-azur-latest.osm.pbf
├── monaco-latest.osm.pbf
└── …                                   # PBF régionaux requis par les traces
```

Ces fichiers ne servent plus à la détection nominale : ils restent la source du
moteur local dormant et de la fenêtre de gestion OSM de l'Accueil. Le catalogue
est produit au premier besoin ; les PBF manquants requis par une trace étaient
téléchargés en tâche de fond par le moteur local. Aucun fichier OSM n'est
embarqué dans le binaire.

**`regions.json`** — catalogue allégé produit depuis `index-v1.json` :

```json
{
  "version": "2026-10-23T15:27:46Z",
  "regions": [
    {
      "id": "provence-alpes-cote-d-azur",
      "name": "Provence-Alpes-Côte d'Azur",
      "country": "france",
      "parent": "france",
      "countryCode": "FR",
      "countryName": "France",
      "continent": "europe",
      "continentName": "Europe",
      "bbox": [4.65, 42.98, 7.72, 45.13],
      "pbfFilename": "provence-alpes-cote-d-azur-latest.osm.pbf",
      "pbfUrl": "https://download.geofabrik.de/…"
    }
  ]
}
```

- `version` est la date de génération du catalogue (ISO 8601).
- `countryCode` / `countryName` sont résolus via la chaîne `parent` et
  `iso3166-1:alpha2` ; `continent` / `continentName` remontent la chaîne jusqu'au
  slug de continent. Les anciens catalogues sans ces champs restent lisibles
  (`null`), avec un aperçu approximatif et un bandeau de mise à jour.
- `bbox` sert à la sélection des régions, au cadrage et au repli géométrique.

**`regions-geometry.json`** — géométries GeoJSON de l'index, produites en même
temps que `regions.json` :

```json
{
  "version": "2026-10-23T15:27:46Z",
  "regions": [
    {
      "id": "provence-alpes-cote-d-azur",
      "geometry": { "type": "Polygon", "coordinates": [[[4.65, 42.98], "…"]] }
    }
  ]
}
```

Les polygones de l'index Geofabrik (≤ 2 016 points par région) sont conservés en
entier ; le fichier ne contient que l'identifiant et la géométrie. Il est lu à la
sélection d'une région et pour l'aperçu des régions présentes. S'il est absent,
la commande `osm_region_geometry` renvoie le rectangle de la bbox avec
`approximate = true`.

**Dates et fraîcheur** : l'âge d'un PBF est calculé à partir de
`osmosis_replication_timestamp` lu dans le premier bloc `OSMHeader` du fichier
(brut ou compressé zlib), avec repli sur la date de création puis de modification
du système de fichiers. Le renouvellement est dû à
`Osm.Validite.renouvellementSemaines` (8 semaines par défaut) ; la fin de vie est
à `Osm.Validite.dureeMaxMois` (12 mois), l'orange étant atteint à 90 %. Les
fichiers cachés (`._*.osm.pbf` AppleDouble, noms commençant par `.`) sont ignorés.

**Gestion manuelle** : la fenêtre « Données OSM » de l'Accueil liste les PBF
visibles triés par continent/pays, permet de renouveler ou supprimer un fichier
et de télécharger une autre région. La taille distante est lue en HEAD ; le
plafond `Osm.Fichiers.tailleMaxPbf` et l'espace libre de la clé sont vérifiés
avant tout téléchargement. Les téléchargements écrivent un `.part` puis
renomment atomiquement ; une réponse tronquée est rejetée et le `.part` supprimé.

**Paramètres et migration** : `Osm.Fichiers.dossierPbf`,
`Osm.Fichiers.tailleMaxPbf`, `Osm.Validite.dureeMaxMois` et
`Osm.Validite.renouvellementSemaines` remplacent les anciennes clés
`Tunnels.Support.dossierPbf` / `tailleMaxPbf`. Au démarrage,
`init_settings_state` copie ces surcharges vers `Osm.Fichiers.*` et les retire de
la configuration ; le lecteur conserve un repli pour les configurations non
migrées. `Tunnels.Support.actif` reste le seul réglage du groupe
`Tunnels.Support` et le commutateur du module, y compris pour la détection
hermes.

> Les paramètres et commandes sont décrits dans
> [COMMANDS.md](./COMMANDS.md#tunnels-gpx_tunnelscommandsrs).

### `config.toml` / `config-dev.toml` — Surcharges de paramètres

- Ne contiennent **que les valeurs modifiées** par rapport au défaut (pas de recopie intégrale).
- `config-dev.toml` est lu en développement (`cfg!(debug_assertions)`), `config.toml` en production.
- Le schéma de référence est `settings.default.toml` (embarqué comme ressource bundlée).

> **Surcharges orphelines** : d'éventuelles surcharges `Nettoyage.*` dans ces deux fichiers —
> namespace de l'ancien module de nettoyage, supprimé du schéma — sont **sans effet** : elles ne
> correspondent à aucun paramètre déclaré et sont ignorées au chargement (aucune erreur, aucun
> avertissement). Elles peuvent être supprimées manuellement si souhaité.
>
> **Clés de licence (2026-09-12)** : les clés OpenRouteService ont été déplacées de
> `Audit.OpenRouteService.clePrimaire` / `cleSecondaire` vers le groupe système `Systeme.Key`
> (`Systeme.Key.openRouteServiceClePrimaire` / `openRouteServiceCleSecondaire`), aux côtés de
> `Systeme.Key.mapBox` — chemin, lui, **inchangé**. Une surcharge `Audit.OpenRouteService.*`
> présente dans `config.toml` / `config-dev.toml` devient donc **orpheline** et sans effet : le
> routage OpenRouteService réclame une ressaisie des deux clés (les valeurs restent lisibles en
> clair dans le fichier de surcharge, elles n'y sont pas supprimées).

### `remote.json` — Télécommande

Fichier propre au mode actif, écrit au premier réglage depuis la fenêtre **Télécommande**
(icône `mdi-remote` de la toolbar Accueil) :

```json
{
  "port": 17890,
  "authorized_ips": ["100.64.1.2"],
  "auto_start": true,
  "https": true
}
```

- `port` : port d'écoute du serveur Axum (1024–65535, défaut **17890**). Un port occupé fait
  échouer le redémarrage et l'ancien service est remis en route.
- `authorized_ips` : liste blanche, **5 adresses maximum**, IPv4/IPv6 canonisées
  (IPv4-mapped déplié, doublons supprimés). Vide ⇒ toutes les routes `/api/*` répondent 403.
  En **mode debug**, le loopback reste accepté pour tester la page depuis un navigateur du poste.
- `auto_start` : démarre le serveur au lancement de l'application (défaut `true`).
- `https` : tenter de servir en TLS avec un certificat Tailscale (défaut `true`). En cas
  d'échec (HTTPS non activé, Tailscale arrêté), repli automatique en HTTP et avertissement
  dans la fenêtre Télécommande.

Un fichier absent ou illisible retombe silencieusement sur les défauts. Les fichiers
`remote.json` ne sont pas migrés entre modes : chaque mode d'exécution a sa propre liste blanche
et son propre port.

### `remote-tls/` — Certificat HTTPS de la télécommande

Sous-dossier du mode actif, créé à la première émission :

```
remote-tls/
├── remote.crt   # certificat Let's Encrypt (nom <machine>.<tailnet>.ts.net)
├── remote.key   # clé privée (droits 0600 sur Unix)
└── remote.dns   # nom MagicDNS pour lequel le certificat a été émis
```

- Émis par `tailscale cert` (CLI du poste) ; valable **environ 90 jours**.
- Renouvelé par l'application après **60 jours** (démarrage, contrôle périodique toutes les
  12 h, ou bouton « Renouveler »).
- Le marqueur `remote.dns` force une réémission si la machine est renommée.
- La clé privée ne quitte jamais le poste ; ne jamais la copier sur un téléphone.

### `settings.default.toml` — Schéma de paramètres

Situé dans `src-tauri/settings.default.toml`, **embarqué dans l'exécutable** via `tauri.conf.json` (`resources`). Lu au démarrage via `resource_dir()` par `init_settings_state`. Définit tous les paramètres avec `description`, `documentation` (Markdown), `type`, `default`, et optionnellement `min`/`max`/`step`/`unit`/`choices`/`critical`/`icon` (icône MDI du drawer).

Ce fichier contient également une **table spéciale `[_meta]`** (placée en tête, avant les tables de paramètres) qui décrit l'organisation du drawer : vues (associées aux noms de routes Vue Router), groupes système communs à toutes les vues, actions (entrées non-paramètres), handlers (catégories à carte dédiée) et libellés/icônes des catégories. Cette table est **exclue du « flatten »** des paramètres (`flatten_settings` ignore la clé `_meta`) et n'est lue que par la commande `get_settings_meta`.

> **Paramètres « cachés »** : un paramètre n'apparaît pas dans le drawer s'il n'est listé dans **aucun** groupe `_meta` (`system.groups` ou `views.<route>.groups`). C'est le cas du groupe `Carte.Vue.*` (centreLat / centreLng / zoom), écrit automatiquement par la carte Accueil à chaque déplacement/zoom et lu à son montage pour restaurer la dernière vue.

Le schéma compte notamment **18** paramètres `Altimetrie.*`, **8** `Tunnels.*`
(7 de détection + `Tunnels.Support.actif`), **4** `Osm.*`
(`Osm.Fichiers.dossierPbf`, `Osm.Fichiers.tailleMaxPbf`,
`Osm.Validite.dureeMaxMois`, `Osm.Validite.renouvellementSemaines`) et **9**
`Communes.*`. Les groupes `Osm.Fichiers` / `Osm.Validite` ne sont exposés que
dans `[_meta.views.accueil]` ; `Tunnels.Detection` / `Tunnels.Support` restent
visibles dans Accueil **et** Altimétrie. Les anciennes surcharges
`Tunnels.Support.dossierPbf` / `tailleMaxPbf` sont migrées vers `Osm.Fichiers.*`
au démarrage (voir la section `regions.json` ci-dessus).

## Résolution des chemins (backend)

Les fonctions dans `import_gpx.rs` résolvent les chemins en fonction du mode actif :

```rust
get_mode_dir(app)     → {app_data_dir}/{active_mode}     // créé si absent ; migration + purge D2c
get_trace_dir(mode_dir, trace_id)      → {mode_dir}/traces/{trace_id}         // créé si absent
get_trace_gpx_path(mode_dir, trace_id, filename) → {mode_dir}/traces/{trace_id}/{filename}
get_geojson_path(mode_dir, trace_id)  → {mode_dir}/traces/{trace_id}/trace.geojson
get_keyframes_path(mode_dir, trace_id, viewport_aspect) → {mode_dir}/traces/{trace_id}/keyframes_169.json | keyframes_43.json
archive_path(mode_dir, trace_id)      → {mode_dir}/traces/{trace_id}/audit.json
file_path(mode_dir, trace_id)         → {mode_dir}/traces/{trace_id}/multiride.json
get_traces_path(mode_dir)             → {mode_dir}/traces.json
```

> Le module Audit GPX utilise **un seul chemin nouveau** — `archive_path`, l'archive d'audit
> décrite plus haut — en plus du GPX réécrit par `audit_validate` (via `get_trace_gpx_path`) et
> du registre. Le module Multiride en ajoute un second : `file_path`, la description des
> passages multiples (elle aussi dans le dossier de la trace).

Le mode actif est déterminé par `gestionMode::read_active_mode(app_data_dir, is_dev)` qui lit `.env`.

## Sécurité des secrets

Les paramètres de type `secret` sont chiffrés en **AES-256-GCM** avant écriture dans le TOML.

| Contexte | Clé maîtresse |
|---|---|
| **Dev** (`cfg!(debug_assertions)`) | Clé statique `dev_master_key_32_bytes_long_!!!` (évite les popups keyring macOS sur app non-signée). |
| **Prod** | Générée aléatoirement (32 octets), stockée dans le trousseau système (`keyring`, entry `visugps2_master_key`/`system`), encodée Base64. |

**Format chiffré** : nonce aléatoire (12 octets) + ciphertext, combinés en Base64.

Côté frontend, les secrets arrivent toujours masqués (`********`) via `get_settings`. Seule la commande `get_setting_value` déchiffre (usage interne, ex. token Mapbox).

## Isolation par mode

Changer de mode d'exécution isole **complètement** les données :
- `traces.json` et `traces/` (dossiers par trace : GPX, `.gpx.orig`, archive d'audit, geojson, keyframes) sont propres à chaque mode.
- `config.toml` et `config-dev.toml` sont propres à chaque mode.

Cela permet de tester/démontrer sans polluer l'environnement de production (`OPE`).

## Accès frontend

> ⚠️ Le frontend **n'accède jamais directement** au système de fichiers. Aucune permission `fs:` n'est déclarée dans `capabilities/default.json`.

Tout passe par les commandes Tauri, car **seul le backend connaît le mode d'exécution actif** et donc le bon dossier de stockage. Les stores Pinia (`traces`, `settings`, `app`) encapsulent ces appels.

---

**Dernière mise à jour** : 2026-12-19
