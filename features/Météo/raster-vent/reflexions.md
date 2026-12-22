# Créer votre propre service raster-array pour l'Europe
**Oui, c'est tout à fait possible !** Les knowledge sources confirment explicitement que vous pouvez créer vos propres tilesets raster-array via Raster MTS. 

Raster MTS ->https://docs.mapbox.com/mapbox-tiling-service/raster/?utm_source=kapa

----

## Le pipeline complet
`Données GFS/ECMWF (NetCDF/GRIB) → Raster MTS → raster-array tileset → raster-particle layer`

----

## Étape 1 : Source de données météo européennes
Les formats acceptés par Raster MTS sont : 

supported formats

| Format  | Usage                         |
| ------- | ----------------------------- |
| NetCDF  | GFS NOAA, ECMWF, Météo-France |
| GRIB    | Format standard météo mondial |
| GeoTIFF | Données raster génériques     |

Les données GFS de la NOAA sont mondiales (Europe incluse) et disponibles gratuitement avec des prévisions à 16 jours — donc vos 8 jours sont couverts.

## Étape 2 : Créer le tileset source
 
```shell
 # Upload du fichier NetCDF/GRIB européen`
`curl \`
  `-X POST "${ENDPOINT}/sources/${ACCOUNT}/${SOURCE_NAME}?access_token=${TOKEN}" \`
  `-F file=@gfs-europe-wind.nc \`
  `--header "Content-Type: multipart/form-data"`
```


create tileset source ->https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-basic-recipe/?utm_source=kapa#create-a-tileset-source

`
⚠️ Limites à respecter :

Fichier individuel max : 20 GB
Total max : 50 GB
Max 10 fichiers par tileset source MTS limits
`


## Étape 3 : Créer la recette pour le vent européen
```json
{
  "version": 1,
  "type": "rasterarray",
  "sources": [
    {
      "uri": "mapbox://tileset-source/{ACCOUNT}/gfs-europe-wind"
    }
  ],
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
            ["==", ["get", "NETCDF_DIM_height_above_ground2"], "10"]
          ],
          ["all",
            ["==", ["get", "NETCDF_VARNAME"], "v-component_of_wind_height_above_ground"],
            ["==", ["get", "NETCDF_DIM_height_above_ground2"], "10"]
          ]
        ],
        "name": ["to-number", ["get", "NETCDF_DIM_time"]],
        "sort_key": ["to-number", ["get", "NETCDF_DIM_time"]],
        "order": "asc"
      }
    }
  }
}
```

create a recipe ->https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-wind/?utm_source=kapa#create-a-recipe

Chaque bande = 1 timestamp = 1 heure de prévision. Avec 8 jours à 1h d'intervalle → 192 bandes.

## Étape 4 : Publier et naviguer dans le temps
```shell
# Publier le tileset
curl -X POST "${ENDPOINT}/${TILESET_ID}/publish?access_token=${TOKEN}"
```

publish tileset ->https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-basic-recipe/?utm_source=kapa#publish-a-tileset

Puis dans votre application, récupérez les bandes disponibles et naviguez heure par heure :
```js
// Récupérer les bandes disponibles via TileJSON
const response = await fetch(
  `https://api.mapbox.com/tilesets/v1/${TILESET_ID}.json?access_token=${TOKEN}`
);
const tilejson = await response.json();
const bands = tilejson.raster_layers[0].fields.bands;
// ["0", "3600", "7200", ...] → timestamps Unix

// Naviguer dans le temps
document.getElementById('time-slider').addEventListener('input', (e) => {
  const band = bands[e.target.value];
  map.setPaintProperty('wind-layer', 'raster-particle-array-band', band);

  // Afficher la date lisible
  const date = new Date(parseInt(band) * 1000);
  document.getElementById('time-display').textContent =
    date.toLocaleString('fr-FR');
});
```

review TileJSON -> https://docs.mapbox.com/mapbox-tiling-service/examples/raster-mts-basic-recipe/?utm_source=kapa#review-tileset-tilejson

Résumé de la solution
|Étape	|Action	|Outil|
|-------|-------|-----|
|1|	Télécharger données GFS Europe (GRIB/NetCDF)|	NOAA / ECMWF
|2|	Uploader sur Mapbox	|Raster MTS API
|3|	Créer recette avec bandes temporelles|	Recipe JSON
|4|	Publier le tileset|	Tilesets CLI / API
|5|	Naviguer heure par heure|	raster-particle-array-band

>
>⚠️ Point important : les données GFS sont mises à jour 4 fois par jour. Pour avoir des prévisions toujours à jour, il faudra automatiser le pipeline (upload + republication) à chaque nouvelle émission GFS. Cela dépasse le cadre de la documentation Mapbox disponible.
>



