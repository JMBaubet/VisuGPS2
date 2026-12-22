# Particules de vent dans l'application Mapbox

Spécification du nouveau développement : transformation des champs météo U/V en couches **Raster Array** compatibles avec le moteur d'animation de particules de Mapbox GL JS (couche `raster-particle` alimentée par une source `raster-array`).

Le moteur de calcul météo des groupes (position, heure de passage, altitude) n'est pas concerné : il consommera simplement la grille U/V produite par ce pipeline.

---

## 1. Sources de données U/V

| Source | Résolution | Horizon | Niveaux | Accès | Verdict |
|---|---|---|---|---|---|
| **AROME France 1.3 km** (Météo-France) | 1,3 km ✓ | 42–51 h, pas horaire (4 runs/j) | 10 m + niveaux pression | Portail API Météo-France (GRIB, licence ouverte, clé gratuite) | **Recommandée J+1** |
| **ICON-EU** (DWD Open Data) | ~7 km | 120 h, pas 3 h | 10 m + pression | GRIB public, sans clé | Repli / J+2–J+3 |
| **ICON Global / ARPEGE** | 11–25 km | 7,5 j | 10 m + pression | DWD Open Data / Météo-France | **Recommandée J+7 planification** |
| Open-Meteo | n/a | n/a | — | API **ponctuelle** : ne fournit pas de grilles | Exclu pour le raster (ok pour vérifications ponctuelles) |

**Recommandation** : AROME 1.3 km pour la visualisation J+1 (couvre l'objectif 2–3 km avec marge), ICON global/ARPEGE pour la planification 7 jours. Récupération en GRIB via le portail Météo-France (abonnement gratuit, quotas largement suffisants pour 1–2 téléchargements/jour).

⚠️ À valider dès le sprint 1 : disponibilité des variables vent aux niveaux pression (850/700 hPa) dans les livrables AROME GRIB du portail, et exactitude des codes variables.

---

## 2. Niveaux d'altitude

Choix validé : **10 m**, **850 hPa (~1 450 m)**, **700 hPa (~3 000 m)**.

- Cols > 2 000 m : le vent à 10 m du modèle représente le fond de vallée ; le niveau 850 hPa est représentatif des crêtes, 700 hPa du flux d'altitude. L'UI proposera un sélecteur de niveau.
- **Raster unique adapté au profil du circuit (usage 1.1)** : produire une 4ᵉ grille « vent au niveau du parcours » en interpolant verticalement entre les 3 niveaux, pondérée par l'altitude terrain du MNT déjà présent dans l'application (logarithmique près du sol, linéaire en altitude). Un seul tileset « route-wind » est alors affiché sous les particules, quelle que soit l'altitude locale.
- Priorité d'implémentation : d'abord les 3 niveaux bruts, l'interpolation par profil vient ensuite (le calcul est côté serveur, sans impact sur le rendu).

---

## 3. Pipeline de production (côté serveur)

```
GRIB AROME (u10/v10, u850/v850, u700/v700, pas horaire)
  → extraction bbox du circuit + reprojection EPSG:3857 (rasterio/GDAL)
  → interpolation sur grille régulière ~1,3 km
  → encodage raster :
      Route A : GeoTIFF multiband → Mapbox Tiling Service (Raster MTS)
      Route B : tuiles PNG XYZ (R = u, G = v, B = validité) servies en statique
  → publication / upload (planifié 2×/jour après les runs 00 et 12 UTC)
```

Encodage des valeurs : `u` et `v` en m/s, bornes fixes [-40, +40] m/s → 8 bits (`pixel = round((v + 40) / 80 × 255)`), ou 16 bits (R = poids fort, G = poids faible) si la précision 8 bits (~0,31 m/s) s'avère insuffisante. Cellules hors domaine : bande de validité à 0.

### Route A — Raster MTS + `raster-particle` (natif Mapbox)

1. Création d'une source de données par upload des GeoTIFF (Tilesets API).
2. Recette Raster MTS : les bandes `u` et `v` forment le vecteur vent, `maxzoom` volontairement limité à **7** (les particules s'affinent peu au-delà, et chaque niveau de zoom multiplie les unités de calcul facturées).
3. La tuile est consommée côté client comme source `raster-array`, rendue par une couche `raster-particle` (propriétés `raster-particle-count`, `raster-particle-speed-factor`, `raster-particle-color`, `raster-particle-max-speed`).
4. Sélection de l'heure : soit une bande par pas de temps basculée via la propriété de bande du layer, soit un tileset par heure et permutation de `source` (à trancher au sprint 1 après test des deux).

**Avantages** : rendu natif, intégré au style, zéro code WebGL. **Inconvénients** : coût en unités de calcul MTS, dépendance au pipeline d'upload Mapbox, latence de publication.

### Route B — Tuiles PNG + couche custom (recommandée pour démarrer)

1. Génération de tuiles XYZ PNG encodées (script Python/GDAL, exécution < 1 min pour une bbox de circuit), servies depuis le stockage statique existant (S3/CDN).
2. Couche particules custom (`CustomLayerInterface`, ~15 kB) lisant R = u, G = v : solutions open source éprouvées `mapbox-exif-layer` (ParticleMotion) ou `mapbox-gl-particle-layer` (FBO ping-pong GPU), compatibles aussi MapLibre.
3. Changement d'heure / de niveau = changement d'URL de tuile, instantané, sans publication.

**Avantages** : coût nul côté Mapbox, déploiement simple, contrôle total, fonctionne en 2D comme en vue inclinée. **Inconvénients** : code custom à maintenir, pas de stylisation dans Mapbox Studio.

**Recommandation** : prototype en Route B (démo fournie), migration vers Route A seulement si l'intégration au style Mapbox Studio devient nécessaire.

---

## 4. Usage 1.1 — Sortie à J+1 (priorité)

- Source : AROME 1.3 km, 24 h minimum (48 h si dispo), pas horaire.
- Rendu : `raster-particle` ou custom layer par-dessus le fond satellite, relief activé (les particules suivent la projection de la carte, l'altitude du relief n'influe pas sur le vent affiché sauf si l'on active la grille « niveau du parcours » § 2).
- UI : sélecteur d'heure (slider 0–24 h), sélecteur de niveau (10 m / 850 / 700 / niveau du parcours), couleur des particules par vitesse.
- Un seul raster « adapté au profil » : voir interpolation § 2.

## 5. Usage 1.2 — Planification J+1 / J+7

- Source : ICON global / ARPEGE, pas 3 h, résolution 11–25 km (suffisante).
- Carte 2D sans relief pour la lisibilité ; mêmes couches particules à faible densité.
- Précipitations : raster simple (couche `raster` classique, pas de particules) avec rampes de couleur et animation par pas de temps, horizon 7 jours.
- Vents de face / arrière / latéraux : le moteur météo existant échantillonne la grille U/V aux points de passage (mêmes heures de passage et altitudes qu'aujourd'hui) ; l'angle vent/cap donne la composante. Aucun nouveau calcul côté rendu.

## 6. Plan d'intégration

1. **Sprint 1** — Accès portail Météo-France, test GRIB AROME (variables + niveaux pression), script d'extraction/encodage, prototype particules (démo jointe) sur fond satellite + relief.
2. **Sprint 2** — Génération automatique des tuiles par run (00/12 UTC), servage statique, sélecteur heure/niveau, calage visuel des couleurs et de la densité.
3. **Sprint 3** — Grille « vent au niveau du parcours » (interpolation verticale sur le MNT), intégration dans l'app existante, échantillonnage U/V branché sur le moteur météo des groupes.
4. **Sprint 4** — Vue planification 7 jours (ICON/ARPEGE, précipitations, comparaison multi-circuits).

Coûts Mapbox : Route B = 0 unité de calcul (tuiles statiques) ; Route A = à chiffrer, limitée par `maxzoom ≤ 7`.