# De NOMADS aux particules Mapbox — Traçabilité complète

**Objet :** comprendre comment une requête utilisateur (date, heure, bbox, cycle) se transforme, étape par étape, en animation de particules de vent dans Mapbox GL JS.

---

## 0. Vue d'ensemble

```
Date + heure locale + cycle + bbox
        │
        ▼
[Calcul des échéances fXXX et construction d'URL NOMADS]
        │
        ▼
[HTTP GET NOMADS Grib Filter] ──► N fichiers .grib2
        │
        ▼
[terrio convert] ──► N NetCDF « raster » temporaires (band_data + lat/lon)
        │
        ▼
[Lecture Rust (crate netcdf)] ──► Vec<f64> u, v, lat, lon + timestamps
        │
        ▼
[Génération CDL (texte ASCII)]
        │
        ▼
[ncgen] ──► gfs_wind_YYYY-MM-DD_XXz.nc (NetCDF-3 classique)
        │
        ▼
[Upload Mapbox Tilesets API] (source, recette, publish)
        │
        ▼
[MTS applique la recette rasterarray] ──► tileset raster-array multi-bandes
        │
        ▼
[Mapbox GL JS : raster-array + raster-particle] ──► animation
```

---

## 1. Paramètres utilisateur → requête NOMADS

### 1.1 Entrées

| Paramètre | Type Rust | Plage | Exemple |
| :--- | :--- | :--- | :--- |
| `date` | `NaiveDate` | J → J+15 | `2026-12-20` |
| `start_hour` | `u8` | 0–23 | `7` |
| `end_hour` | `u8` | 0–23 | `20` |
| `cycle` | `String` | `"00"`, `"06"`, `"12"`, `"18"` | `"06"` |
| `bbox` | `BBox { left, bottom, right, top }` (4×`f64`) | degrés | `-7.5, 36.0, -1.5, 38.7` |

### 1.2 Calcul de l'échéance

Pour chaque heure locale `L` entre `start_hour` et `end_hour` :

```
utc_hour = L - 1                       (approx. UTC+1, à corriger en été)
fh       = utc_hour - cycle_hour       (u32 ; si < 0, ajouter 24)
```

Exemple : `L = 07h`, `cycle = 06z` → `utc_hour = 06`, `fh = 0` → `f000`.
`L = 20h`, `cycle = 06z` → `utc_hour = 19`, `fh = 13` → `f013`.

### 1.3 URL NOMADS

```
https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_0p25.pl
  ?file=gfs.t{cycle}z.pgrb2.0p25.f{fh:03}
  &var_UGRD=on&var_VGRD=on
  &lev_10_m_above_ground=on
  &subregion=&leftlon={left}&rightlon={right}&toplat={top}&bottomlat={bottom}
  &dir=/gfs.{YYYYMMDD}/{cycle}/atmos
```

Le segment `/atmos` est **obligatoire**. L'omission produit un HTTP 404 sur toutes les échéances.

### 1.4 Disponibilité

GFS est émis 4 fois par jour. Un cycle à l'heure nominale `H` n'est publié que vers `H+5` ou `H+6`. Les échéances `f000` à `f014` peuvent apparaître progressivement (les plus lointaines en dernier). Un 404 sur les premières échéances d'un cycle du jour est donc normal avant complétion.

---

## 2. Fichier GRIB2 retourné par NOMADS

### 2.1 Format

Binaire WMO GRIB2, composé de messages successifs. Chaque message contient :

- **PDS** (Product Definition Section) — variable, niveau, temps de référence, échéance
- **GDS** (Grid Definition Section) — grille, projection, coins
- **BMS** (Bit Map Section) — masque éventuel
- **BDS** (Binary Data Section) — valeurs packées

### 2.2 Contenu attendu pour notre requête

| Élément | Valeur |
| :--- | :--- |
| Messages | 2 (un pour UGRD, un pour VGRD) |
| Niveau | 10 m above ground (`10-HTGL`) |
| Unité | m/s |
| Grille | latitude/longitude régulière, pas 0,25° |
| `REF_TIME` | `YYYY-MM-DDTHH:00:00Z` (heure du cycle) |
| `FORECAST_SECONDS` | `fh × 3600` |
| `VALID_TIME` | `REF_TIME + FORECAST_SECONDS` |
| Type de valeurs | float32 packé |

### 2.3 Empreinte spatiale

NOMADS aligne la sortie sur la grille 0.25°. Pour une bbox `[-7.5, 36.0, -1.5, 38.7]`, le fichier couvre légèrement plus large, avec un coin haut-gauche proche de `(-7.5, 38.75)` et un pixel de 0,25° dans chaque direction. Le nombre de pixels dépend de la bbox : `ceil((right-left)/0.25)` × `ceil((top-bottom)/0.25)`.

### 2.4 Stockage

`gfs_data/{date}/cycle_{cycle}z/wind_f{fh:03}.grib2`, un fichier par échéance. Taille typique : quelques dizaines de Ko à ~1 Mo selon la taille de la bbox.

---

## 3. `terrio convert` : GRIB2 → NetCDF raster

### 3.1 Ce que produit `terrio convert`

NetCDF de type « raster GDAL » contenant :

| Élément | Type | Contenu |
| :--- | :--- | :--- |
| dimension `band` | — | 2 (une par message GRIB) |
| dimension `y` | — | nombre de lignes (`n_y`) |
| dimension `x` | — | nombre de colonnes (`n_x`) |
| variable `band_data` | Float64 `[band, y, x]` | valeurs UGRD (bande 1) et VGRD (bande 2) |
| variable `lat` | Float64 `[y]` | centres de pixel en latitude |
| variable `lon` | Float64 `[x]` | centres de pixel en longitude |
| variable `crs` | attribut WKT | sphère de rayon 6 371 229 m (convention GFS) |
| `GeoTransform` | 6 doubles | `(x0, dx, 0, y0, 0, dy)` — `dx = +0,25`, `dy = -0,25` |

### 3.2 Ordre des données dans `band_data`

- **Bande 1 = UGRD**, **bande 2 = VGRD** (convention implicite : ordre des messages dans le GRIB).
- Dans chaque bande : ordre `row-major`, lignes du nord au sud (car `dy < 0`), colonnes d'ouest en est.
- Taille par bande : `band_size = n_y × n_x`.

### 3.3 Ce que `terrio convert` ne préserve pas

Les métadonnées GRIB (`GRIB_ELEMENT`, `GRIB_UNIT`, etc.) visibles dans `terrio info` sur le `.grib2` ne sont pas ré-exposées dans le NetCDF. C'est pourquoi l'application suppose `band 1 = UGRD` et `band 2 = VGRD`. Fragilité à surveiller si NOMADS change d'ordre.

---

## 4. Lecture Rust → structures mémoire

### 4.1 Extraction des coordonnées (premier fichier)

```rust
let file = netcdf::open(&nc_path)?;
let lat_values: Vec<f64> = file.variable("lat")?.get_values::<f64, _>(..)?;
let lon_values: Vec<f64> = file.variable("lon")?.get_values::<f64, _>(..)?;
```

- `lat_values` : `Vec<f64>` de longueur `n_y`, du nord au sud (typiquement).
- `lon_values` : `Vec<f64>` de longueur `n_x`, d'ouest en est.

### 4.2 Extraction des deux bandes

```rust
let data: Vec<f64> = file.variable("band_data")?.get_values::<f64, _>(..)?;
let band_size = n_y * n_x;
let u = &data[0..band_size];
let v = &data[band_size..2 * band_size];
```

- `data` : `Vec<f64>` de longueur `2 × band_size`.
- On en extrait `Vec<Vec<f64>> all_u` et `all_v`, un par échéance.

### 4.3 Calcul des timestamps

```rust
let base  = date.and_hms_opt(cycle_hour, 0, 0)?;     // NaiveDateTime UTC
let valid = Utc.from_utc_datetime(&base) + Duration::hours(fh);
let ts: f64 = valid.timestamp() as f64;               // secondes Unix
```

Exemple pour `fh = 0`, cycle `06z`, date `2026-12-20` : `1797746400`.
Séquence produite : `1797746400, 1797750000, 1797753600, …` (pas de 3600 s).

### 4.4 État mémoire avant écriture

| Variable | Type | Forme |
| :--- | :--- | :--- |
| `all_u` | `Vec<Vec<f64>>` | `n_time × band_size` |
| `all_v` | `Vec<Vec<f64>>` | `n_time × band_size` |
| `lat_values` | `Vec<f64>` | `n_y` |
| `lon_values` | `Vec<f64>` | `n_x` |
| `times` | `Vec<f64>` | `n_time` |
| `n_lat`, `n_lon`, `n_time` | `usize` | scalaires |

---

## 5. Génération du CDL (texte ASCII)

### 5.1 Structure produite

```
netcdf gfs_wind {
dimensions:
    time = N_TIME ;
    height_above_ground2 = 1 ;
    lat = N_LAT ;
    lon = N_LON ;

variables:
    double time(time) ;
        time:units = "seconds since 1970-01-01T00:00:00Z" ;
    double height_above_ground2(height_above_ground2) ;
        height_above_ground2:units = "m" ;
    double lat(lat) ;
        lat:units = "degrees_north" ;
    double lon(lon) ;
        lon:units = "degrees_east" ;
    double u-component_of_wind_height_above_ground(time, height_above_ground2, lat, lon) ;
        u-component_of_wind_height_above_ground:units = "m/s" ;
        u-component_of_wind_height_above_ground:standard_name = "eastward_wind" ;
    double v-component_of_wind_height_above_ground(time, height_above_ground2, lat, lon) ;
        v-component_of_wind_height_above_ground:units = "m/s" ;
        v-component_of_wind_height_above_ground:standard_name = "northward_wind" ;

data:
    time = … ;
    height_above_ground2 = 10 ;
    lat = … ;
    lon = … ;
    u-component_of_wind_height_above_ground = … ;
    v-component_of_wind_height_above_ground = … ;
}
```

### 5.2 Mise à plat des données

Pour `u-component_…`, on concatène les tranches temporelles **dans l'ordre croissant de `time`**, chacune conservant l'ordre spatial `(lat nord→sud, lon ouest→est)` :

```
u_flat = [u(t0, y0, x0), u(t0, y0, x1), …, u(t0, y_{ny-1}, x_{nx-1}),
          u(t1, y0, x0), …, u(t_{nt-1}, y_{ny-1}, x_{nx-1})]
```

C'est le layout `row-major` standard : la dernière dimension (`lon`) varie le plus vite, puis `lat`, puis `height_above_ground2`, puis `time`.

### 5.3 Formatage des nombres

Chaque valeur est formatée avec `{:.6}` (6 décimales). Pour des vitesses en m/s, la troncature est négligeable (précision relative ~1e-6). Pour d'autres grandeurs, à reconsidérer.

---

## 6. `ncgen` → NetCDF-3 final

### 6.1 Ce que fait `ncgen`

Convertit le CDL texte en fichier **NetCDF-3 classique** (CDF-1), sans dépendance HDF5. Le fichier produit s'appelle `gfs_wind_YYYY-MM-DD_XXz.nc`.

### 6.2 Structure binaire résultante

| Élément | Type binaire |
| :--- | :--- |
| Dimensions | entiers 32 bits |
| Variables coordonnées | `double` (Float64) |
| Variables de données | `double` (Float64) |
| Attributs | chaînes ASCII |
| Valeurs | Float64 row-major, ordre `time` puis `height` puis `lat` puis `lon` |

### 6.3 Taille attendue

`n_time × n_lat × n_lon × 8 octets` par variable, plus les coordonnées et l'en-tête.

- Cas actuel (`1 × 5`, 14 temps) : ~10 Ko, d'où la nécessité de corriger la bbox.
- Cas Andalousie (`11 × 24`, 14 temps) : ~30 Ko par variable, soit ~70 Ko au total.

### 6.4 Validation

```bash
ncdump -h gfs_wind_2026-12-20_06z.nc   # dimensions, variables, attributs
ncdump -v time  gfs_wind_2026-12-20_06z.nc  # timestamps
ncdump -v u-component_of_wind_height_above_ground …  # valeurs
```

Points à vérifier : `time = 14`, `lat`, `lon` non triviaux (`>1`), variables nommées exactement `u-component_of_wind_height_above_ground` et `v-component_of_wind_height_above_ground`.

---

## 7. Upload Mapbox → tileset `raster-array` (à venir)

### 7.1 Appels API

1. **Upload source** — `POST /tilesets/v1/sources/{account}/{source_name}`, multipart avec le `.nc`.
2. **Créer le tileset** — `POST /tilesets/v1/{tileset_id}` avec le JSON de recette.
3. **Publier** — `POST /tilesets/v1/{tileset_id}/publish`.

### 7.2 Recette appliquée par MTS

```json
{
  "version": 1,
  "type": "rasterarray",
  "sources": [{ "uri": "mapbox://tileset-source/{ACCOUNT}/{SOURCE_NAME}" }],
  "minzoom": 0,
  "maxzoom": 6,
  "layers": {
    "10winds": {
      "tilesize": 256,
      "resampling": "bilinear",
      "buffer": 1,
      "source_rules": {
        "filter": [
          ["all",
            ["==", ["get", "NETCDF_VARNAME"], "u-component_of_wind_height_above_ground"],
            ["==", ["get", "NETCDF_DIM_height_above_ground2"], "10"]],
          ["all",
            ["==", ["get", "NETCDF_VARNAME"], "v-component_of_wind_height_above_ground"],
            ["==", ["get", "NETCDF_DIM_height_above_ground2"], "10"]]
        ],
        "name": ["to-number", ["get", "NETCDF_DIM_time"]],
        "sort_key": ["to-number", ["get", "NETCDF_DIM_time"]],
        "order": "asc"
      }
    }
  }
}
```

**Correspondances implicites :**

| Terme de la recette | Dérivé de |
| :--- | :--- |
| `NETCDF_VARNAME` | nom de la variable NetCDF |
| `NETCDF_DIM_time` | dimension `time` du NetCDF (valeur par bande) |
| `NETCDF_DIM_height_above_ground2` | dimension `height_above_ground2` |

### 7.3 Ce que produit MTS

Un tileset `raster-array` : chaque tuile est une image raster multi-bandes (une bande par valeur de `time`). Le TileJSON expose :

```json
"raster_layers": [{
  "id": "10winds",
  "fields": { "bands": ["1797746400", "1797750000", "…"] }
}]
```

Les bandes sont triées par `NETCDF_DIM_time` croissant. Chaque bande encode, par pixel, les valeurs u et v superposées — l'interprétation champ vectoriel est faite côté client.

### 7.4 Reprojection

MTS reprojette de la grille lat/lon sphérique GFS vers Web Mercator (EPSG:3857) au moment de la génération des tuiles. L'utilisateur de `raster-array` n'a pas à s'en soucier.

---

## 8. Affichage `raster-particle` (Mapbox GL JS, à venir)

### 8.1 Source + couche

```javascript
map.addSource('wind-source', {
  type: 'raster-array',
  url: 'mapbox://{account}.{tileset_id}',
  tileSize: 512
});

map.addLayer({
  id: 'wind-layer',
  type: 'raster-particle',
  source: 'wind-source',
  'source-layer': '10winds',
  paint: {
    'raster-particle-color': [
      'interpolate', ['linear'], ['raster-particle-speed'],
      1.5, 'rgba(134,163,171,1)',
      5,   'rgba(110,143,208,1)',
      10,  'rgba(15,147,167,1)',
      20,  'rgba(255,100,0,1)'
    ],
    'raster-particle-array-band': '1797746400'
  }
});
```

### 8.2 Interprétation des deux composantes

Pour chaque pixel de la bande active, la couche lit **deux valeurs** : u (est-ouest) et v (nord-sud). Le shader GPU en dérive :

- **Direction** : `atan2(v, u)`
- **Force** (vitesse) : `sqrt(u² + v²)`

Les particules sont ensuite advectées à chaque frame dans cette direction, à une vitesse proportionnelle à la magnitude. La couleur est interpolée sur `raster-particle-speed`.

### 8.3 Navigation temporelle

Chaque valeur de la propriété `raster-particle-array-band` sélectionne une bande = un timestamp. Un slider HTML connecté à un `map.setPaintProperty('wind-layer', 'raster-particle-array-band', band)` permet de parcourir heure par heure les 14 échéances.

---

## 9. Récapitulatif des types de données

| Étape | Format | Type des valeurs | Unité | Taille (Andalousie, 14 temps) |
| :--- | :--- | :--- | :--- | :--- |
| Paramètres UI | Structures Rust | `NaiveDate`, `u8`, `f64` | — | — |
| URL NOMADS | Chaîne | ASCII | — | ~200 octets |
| GRIB2 (NOMADS) | Binaire WMO | float32 packé | m/s | ~1 Mo × 14 |
| NetCDF raster (`terrio convert`) | NetCDF | Float64 | m/s | ~15 Ko × 14 |
| Structures Rust | Mémoire | `Vec<f64>` | m/s, degrés, s | ~50 Ko total |
| CDL | Texte ASCII | `{:.6}` | — | ~15 Ko |
| NetCDF-3 final (`ncgen`) | CDF-1 | double (Float64) | m/s, degrés, s | ~70 Ko |
| Tuile MTS | PNG/WebP raster-array | float32 par bande | m/s | variable |
| Shader Mapbox | GPU | float32 | m/s | — |

### 9.1 Chaîne des types

```
GRIB2 (float32 packé)
   ── terrio ──► NetCDF (Float64)
   ── netcdf crate ──► Vec<f64>
   ── formatage {:.6} ──► texte CDL
   ── ncgen ──► NetCDF-3 (double / Float64)
   ── MTS ──► tuiles raster-array (float32)
   ── Mapbox GL JS (shader) ──► vecteurs (u, v) advectés
```

La précision reste Float64 jusqu'à la fin du pipeline local, puis passe en float32 au moment de la tuile (convention GPU). La perte de précision à ce stade est sans effet visible sur une animation de particules.

---

## 10. Points de vigilance

### 10.1 Ordre des bandes dans le GRIB

L'hypothèse `band 1 = UGRD`, `band 2 = VGRD` n'est pas vérifiée par le code. Elle repose sur l'ordre émis par NOMADS. À contrôler (via `terrio info` sur un échantillon) avant tout changement de fournisseur ou de niveau.

### 10.2 Décalage horaire local/UTC

Actuellement `UTC+1` en dur. En été (CEST), il faut `UTC+2`. Utiliser `chrono-tz` avec `Europe/Madrid` pour la conversion correcte. Le choix du cycle est en UTC ; ne pas confondre.

### 10.3 Cycle 18z et date

Pour `cycle = 18z`, `local_hour_to_forecast_hour` ajoute 24 aux échéances négatives, ce qui correspond en réalité au **lendemain** 07h locale. Le dossier `cycle_18z/` de la date `D` contiendrait alors des échéances valides à `D+1`. À corriger en associant chaque échéance à sa date UTC réelle (déjà implicite dans les timestamps calculés).

### 10.4 Sens de `lat`

Le `GeoTransform` de `terrio convert` indique `dy = -0.25`, donc `lat[0]` est la latitude la plus au nord. C'est la convention attendue par Mapbox (nord en haut). À confirmer après correction de la bbox, en inspectant `ncdump -v lat`.

### 10.5 Bbox trop petite

La grille actuelle (`lat = 1`) interdit l'interpolation bilinéaire dans l'axe nord-sud. **Bloquant avant l'upload Mapbox.** Corriger la bbox et régénérer.

### 10.6 Reprojection

La sphère GFS (`radius = 6 371 229 m`) n'est pas exactement WGS84. L'écart est de quelques centaines de mètres au niveau de la mer — sans effet sur une animation visuelle, mais à noter si les positions doivent être exactes.

### 10.7 Pas de contrôle sur les valeurs

Aucune validation (`NaN`, `_FillValue = 9.969e36`, valeurs aberrantes) n'est faite automatiquement. Recommandation : `ncdump -v u-component_… | head` après chaque génération pour un contrôle visuel.

### 10.8 Dépendance aux binaires externes

L'application suppose `terrio` et `ncgen` dans le `PATH`. Un déploiement sur une nouvelle machine doit les installer au préalable. Les messages d'erreur le signalent mais l'IHM ne les distingue pas encore d'une erreur réseau.