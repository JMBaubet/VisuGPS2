# Rapport d'étape — Application `gfs-wind-prep`

**Date :** 2026-12-20
**Objet :** Préparation des données de vent GFS pour la couche `raster-particle` de Mapbox GL JS

---

## 1. Ce qui a été fait

### 1.1 Objectif de l'outil

`gfs-wind-prep` est une application desktop en Rust qui prépare localement les données de vent GFS (composantes `u` et `v` à 10 m) pour les rendre compatibles avec la couche `raster-particle` de Mapbox GL JS, via un tileset `raster-array` généré par Mapbox Tiling Service (MTS). Elle couvre les étapes 1 à 3 du pipeline décrit dans les notes initiales :

`NOMADS GFS → fichiers GRIB2 → NetCDF CF → (upload Mapbox → tileset raster-array → raster-particle)`

### 1.2 Composants implémentés

**Interface utilisateur (eframe/egui + walkers)**

- Sélection de la date de prévision, bornée à J → J+15.
- Tranche horaire locale, 07h–20h par défaut.
- Choix du cycle GFS (00z / 06z / 12z / 18z).
- Sélection de la bbox sur une carte OpenStreetMap par **deux clics** (premier coin, puis coin opposé), avec prévisualisation du rectangle rouge et possibilité d'annuler.
- Édition manuelle de la bbox en complément (quatre `DragValue`).
- Boutons d'action : `⬇ Télécharger les données GRIB` et `🧬 Générer le NetCDF`.
- Zone de statut affichant progression et erreurs.

**Téléchargement**

- Construction d'URL NOMADS Grib Filter par échéance : variables `UGRD`/`VGRD`, niveau `10 m above ground`, bbox utilisateur, `dir=/gfs.YYYYMMDD/CC/atmos`.
- Téléchargement via `reqwest::blocking` avec `User-Agent` explicite.
- Stockage dans `gfs_data/{YYYY-MM-DD}/cycle_{CC}z/`, un fichier `wind_fXXX.grib2` par échéance.
- Écriture d'un `metadata.json` (date, cycle, plage horaire, bbox, variables, niveau).

**Génération NetCDF**

- Lecture des GRIB via `terrio convert` (sous-processus) pour obtenir un NetCDF raster temporaire par échéance.
- Lecture des bandes `band_data` et des coordonnées `lat`/`lon` via le crate `netcdf` (mode lecture uniquement).
- Calcul des timestamps Unix à partir de la date, du cycle et du numéro d'échéance.
- Génération d'un fichier CDL texte (dimensions, variables, attributs, données) puis appel à `ncgen` pour produire le `.nc` final.
- Nettoyage des fichiers temporaires.

### 1.3 Fichiers produits (exemple pour 2026-12-20, cycle 06z, 07h–20h)

```
gfs_data/2026-12-20/cycle_06z/
├── wind_f000.grib2   … wind_f013.grib2    (14 fichiers GRIB2, UGRD + VGRD)
├── metadata.json
└── gfs_wind_2026-12-20_06z.nc             (NetCDF-3, structure CF)
```

Structure du NetCDF final (validée par `ncdump -h`) :

- dimensions : `time = 14`, `height_above_ground2 = 1`, `lat`, `lon`
- variables coordonnées : `time` (secondes Unix depuis 1970), `height_above_ground2` (= 10), `lat`, `lon`
- variables de données : `u-component_of_wind_height_above_ground`, `v-component_of_wind_height_above_ground`
- attributs : `units = "m/s"`, `standard_name = "eastward_wind"` / `"northward_wind"`

Ces noms correspondent exactement à ceux attendus par la recette Raster MTS.

---

## 2. Difficultés rencontrées et corrections

### 2.1 `NaiveDate: Serialize not satisfied`

- **Cause :** la feature `serde` de `chrono` n'était pas activée.
- **Correction :** `chrono = { version = "0.4", features = ["serde"] }` dans `Cargo.toml`.

### 2.2 Conflit de versions `egui` (E0308, E0277 sur `Widget`)

- **Cause :** `walkers 0.51` dépendait d'`egui 0.33` tandis qu'`eframe 0.31` apportait `egui 0.31`, créant deux versions dans le graphe de dépendances.
- **Correction :** alignement sur `eframe = "0.33"`, `egui = "0.33"`, `walkers = "0.51"`.

### 2.3 API `walkers` (trait `Plugin`, type `Projector`)

- **Cause :** la signature réelle diffère de celle initialement écrite — `Projector` est une structure (pas un trait), `Projected` n'existe pas à la racine, `Plugin::run` prend `self: Box<Self>` et n'a pas de paramètre `painter` séparé.
- **Correction :** signature adaptée (`projector: &Projector`, `self: Box<Self>`, `ui.painter()` à l'intérieur), conversions via `screen_pos.to_vec2()` et `project(...).to_pos2()`.

### 2.4 `Position` : champs vs méthodes

- **Cause :** `Position` est un alias de `geo_types::Point`, dont les coordonnées s'obtiennent par méthodes.
- **Correction :** `first.x()`, `first.y()` au lieu de `first.x`, `first.y`.

### 2.5 NOMADS 404 sur les 14 échéances

- **Cause :** le paramètre `dir` de l'URL de filtre NOMADS exige le sous-répertoire complet `atmos` ; il manquait (`/gfs.20261220/06` au lieu de `/gfs.20261220/06/atmos`). Le cycle 06z du jour n'était en outre pas encore publié au moment du test.
- **Correction :** ajout de `/atmos` en fin de `dir`. Avertissement documenté : le cycle du jour est publié avec 5–6 h de décalage après son heure nominale. Utiliser une date passée ou un cycle antérieur pour les tests.

### 2.6 `wgrib2` introuvable dans Homebrew

- **Cause :** la formule `wgrib2` n'existe plus dans Homebrew core.
- **Correction :** utilisation de `terrio info` (déjà compilé) pour l'inspection, alternative `eccodes` (`grib_ls`, `grib_dump`) ou `wgrib2` via conda-forge.

### 2.7 Compilation longue de `terrio-cli`

- **Cause :** normal — première compilation des dépendances (`rustls`, codecs, etc.) ; binaire volumineux.
- **Constat :** ~5 min sur Mac mini M1, conforme à la documentation. Aucune correction nécessaire.

### 2.8 `netcdf` : API `get_values` / `put_attribute`

- **Cause :** `netcdf 0.8.3` n'expose ni `put_attribute`, ni `get_values` retournant un `Vec`. La version `0.10.5` a une signature différente de `0.8`.
- **Correction :** passage à `netcdf = "0.10"`, puis utilisation de `get_values::<f64, _>(..)` (qui **retourne** un `Vec<f64>`) et de `put_attribute`.

### 2.9 HDF5 / `hdf5-metno-sys` introuvable

- **Cause :** la bibliothèque C HDF5 n'était pas trouvée via `HDF5_DIR`. Après avoir pointé sur `/opt/homebrew/opt/hdf5`, une nouvelle erreur `Invalid H5_VERSION: "2.3.0"` a montré que Homebrew installe désormais HDF5 2.3.0, non reconnu par `hdf5-metno-sys 0.10.1`.
- **Correction tentée :** activation de la feature `static` de `netcdf`, qui compile sa propre version de HDF5.

### 2.10 `cannot borrow out as mutable more than once`

- **Cause :** `add_variable` retourne un `VariableMut` qui emprunte le fichier `out` ; créer `u_var` et `v_var` simultanément viole le borrow checker.
- **Correction :** encadrer chaque variable dans un bloc `{ ... }` distinct pour libérer l'emprunt avant le suivant.

### 2.11 `NetCDF: HDF error` (-101) à la création

- **Cause :** le HDF5 compilé par la feature `static` de `netcdf` échoue à l'écriture sur la configuration macOS/volume externe. Les correctifs classiques (`HDF5_USE_FILE_LOCKING=FALSE`, nettoyage du fichier, écriture dans `/tmp`) n'ont pas suffi. Un test `ncgen` / `ncdump` sur un CDL minimal a montré que la bibliothèque NetCDF-C système (Homebrew) fonctionne parfaitement pour du NetCDF-3.
- **Correction :** contournement complet du chemin NetCDF-4/HDF5 en générant un CDL texte depuis Rust et en appelant `ncgen` (sous-processus) pour produire un NetCDF-3 classique. Le crate `netcdf` reste utilisé en lecture seule (ce qui fonctionne), et `ncgen` en écriture.

### 2.12 `terrio convert` ne produit pas la structure CF attendue

- **Cause :** `terrio convert` écrit un NetCDF « raster GDAL » avec une variable `band_data` et une dimension `band` — structure incompatible avec la recette Raster MTS, qui filtre sur des noms CF (`u-component_of_wind_height_above_ground`, `NETCDF_DIM_time`, `NETCDF_DIM_height_above_ground2`).
- **Correction :** ne pas utiliser `terrio convert` comme sortie finale ; l'utiliser uniquement comme étape intermédiaire de lecture, et construire le NetCDF final (structure CF, dimensions nommées) via CDL + `ncgen`.

---

## 3. Ce qu'il reste à faire

### 3.1 Corriger la résolution (bloquant avant upload)

Le fichier `.nc` actuel présente une grille **`lat = 1`, `lon = 5`** : la bbox sélectionnée à la souris est trop petite, et une grille à une seule latitude ne permet pas l'interpolation bilinéaire de Mapbox. Il faut :

1. Sélectionner une bbox plus grande (par exemple l'Andalousie complète : `-7.5, 36.0, -1.5, 38.7`).
2. Relancer **Télécharger** puis **Générer le NetCDF**.
3. Vérifier que `ncdump -h` affiche `lat ≈ 11`, `lon ≈ 24`.

### 3.2 Upload vers Mapbox

Ajouter un troisième bouton dans l'IHM qui enchaîne :

1. `POST https://api.mapbox.com/tilesets/v1/sources/{account}/{source_name}?access_token=…` (multipart, fichier `.nc`).
2. `POST https://api.mapbox.com/tilesets/v1/{tileset_id}?access_token=…` avec la recette JSON `rasterarray` (celle du document initial, adaptée à `source_name`).
3. `POST https://api.mapbox.com/tilesets/v1/{tileset_id}/publish?access_token=…`.

Le token Mapbox doit avoir les scopes `tilesets:write` et `tilesets:list`. Il faudra le stocker dans une variable d'environnement ou le saisir dans un champ dédié de l'IHM.

### 3.3 Vérification TileJSON

Après publication, récupérer `https://api.mapbox.com/tilesets/v1/{tileset_id}.json?access_token=…` et contrôler que `raster_layers[0].fields.bands` contient bien les 14 timestamps attendus.

### 3.4 Application front Mapbox GL JS

Créer une page HTML minimale :

- source `raster-array` pointant vers le tileset (`mapbox://…`)
- couche `raster-particle` avec `raster-particle-color` interpolée sur `raster-particle-speed`
- slider temporel utilisant `raster-particle-array-band` pour naviguer heure par heure

### 3.5 Automatisation des mises à jour

GFS est réémis 4 fois par jour (00z, 06z, 12z, 18z). Pour un service toujours à jour, il faudra automatiser : téléchargement → génération NetCDF → upload → publication → invalidation du cache, via un planificateur (cron, launchd, ou tâche planifiée). Le sujet dépasse la documentation Mapbox et n'a pas encore été traité.

### 3.6 Corrections mineures de robustesse

- Décalage horaire codé en dur à UTC+1 (faux en été, où il faut UTC+2). Utiliser `chrono-tz` avec `Europe/Madrid`.
- Cycle 18z : `local_hour_to_forecast_hour` ajoute +24, ce qui correspond au lendemain ; la date du dossier n'est alors plus cohérente avec la date UTC réelle des échéances.
- Téléchargement synchrone : bloque l'IHM pendant ~20–30 s. Déplacer dans un thread séparé avec canal `mpsc`.
- Pas de retry sur les 404 transitoires ; ajouter un backoff simple.
- L'identité `band 1 = UGRD`, `band 2 = VGRD` repose sur l'ordre des messages GRIB produits par NOMADS. Ajouter une vérification par métadonnée (`GRIB_ELEMENT`) si `terrio` la préserve.

---

## 4. Limites de l'application

### 4.1 Résolution des données

- GFS 0.25° = ~25 km au sol. Sur l'Andalousie complète (~6° × 2,7°), la grille fait 24 × 11 pixels. C'est utilisable pour une animation de particules, mais le rendu reste grossier.
- La résolution actuelle du fichier (`lat = 1`, `lon = 5`) est **inexploitable** en l'état : Mapbox ne peut pas interpoler sur une seule ligne de latitude.

### 4.2 Filtrage géographique

- Le filtrage est limité à une **bbox rectangulaire** (paramètres `leftlon/rightlon/toplat/bottomlat` de NOMADS, `bbox` de la recette MTS). Un polygone administratif (limites exactes de l'Andalousie) nécessiterait un pré-traitement GDAL/xarray/terrio en amont, non implémenté.

### 4.3 Sources de données

- Seul GFS/NOMADS est pris en charge. Les sources à plus haute résolution (AROME Météo-France 0.025°, ECMWF Open Data 0.25°) ne sont pas intégrées et demanderaient des pipelines distincts.

### 4.4 Dépendances externes

- L'application requiert deux binaires externes dans le `PATH` : `terrio` (lecture GRIB) et `ncgen` (écriture NetCDF-3). Sans eux, la génération échoue. Les messages d'erreur le signalent mais l'IHM ne les distingue pas encore clairement des erreurs réseau.

### 4.5 Qualité de la donnée transformée

- Les valeurs numériques du CDL sont formatées à `{:.6}`. Pour des vitesses en m/s, la perte de précision est négligeable, mais pour d'autres grandeurs (pressions en Pa, géopotentiels) elle pourrait devenir perceptible. À paramétrer si besoin.
- Aucun contrôle de cohérence n'est effectué sur les valeurs extraites (NaN, `_FillValue`, valeurs aberrantes). Une inspection visuelle via `ncdump -v` est recommandée après chaque génération.

### 4.6 Traçabilité

- Le `metadata.json` contient la date, le cycle, la plage horaire, la bbox, les variables et le niveau. Il ne contient pas les URLs NOMADS effectivement appelées, ni les timestamps de téléchargement. À enrichir pour un usage reproductible.

### 4.7 Plateforme

- Le contournement HDF5 (`CDL` + `ncgen`) a été validé sur macOS Apple Silicon avec le volume externe `/Volumes/Externe`. Le comportement sur d'autres plateformes (Linux, Windows) n'a pas été testé ; la feature `static` de `netcdf` pourrait y fonctionner normalement.

---

## 5. Synthèse

| Domaine | État |
| :--- | :--- |
| Téléchargement GRIB (NOMADS) | ✅ Fonctionnel |
| Stockage local | ✅ Fonctionnel |
| Génération NetCDF CF | ✅ Fonctionnel (via CDL + `ncgen`) |
| Résolution exploitable | ⚠️ À corriger (bbox actuelle trop petite) |
| Upload Mapbox | ❌ À faire |
| Recette MTS + publication | ❌ À faire |
| Front Mapbox GL JS | ❌ À faire |
| Automatisation 4×/jour | ❌ À faire |