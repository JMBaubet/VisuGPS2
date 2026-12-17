# PRD — Colorisation de la trace GPX par la contrainte aérodynamique du vent

**Version :** 1.0
**Statut :** spécification technique prête pour implémentation
**Application cible :** GPX Météo — Tauri (Rust) + Vue 3 + Vuetify + Mapbox GL JS

---

## 1. Contexte et objectifs

GPX Météo affiche déjà la vitesse et la direction du vent issues de l’API Open-Meteo (`wind_speed_10m`, `wind_direction_10m`). L’objectif de cette fonctionnalité est d’aller plus loin : **coloriser la trace GPX elle-même** en fonction de la composante de vent de face rencontrée par le cycliste à chaque point, afin de visualiser d’un coup d’œil les portions du parcours où l’effort aérodynamique est le plus pénalisant.

Le principe est le suivant :
- Pour chaque point de la trace (ou segment), on dispose du **cap du cycliste** (`heading`, déduit de la géométrie de la trace) et de la **direction d’où vient le vent** (`wind_direction_10m`).
- On calcule l’**angle relatif** entre les deux.
- On en déduit la **composante de vent de face** (celle qui augmente la résistance aérodynamique).
- Cette composante est encodée par une **couleur** appliquée à la trace via `line-gradient` de Mapbox GL JS.

Cette fonctionnalité s’inscrit dans la « règle d’or » du PRD principal (§7.1) : **une variable = un canal**. Ici, la couleur de la trace porte la **contrainte aérodynamique** (composante de face), tandis que la vitesse brute du vent reste disponible dans le HUD et les courbes.

---

## 2. Périmètre

### 2.1 Dans le périmètre
- Calcul de l’angle relatif vent / cap pour chaque point de trace.
- Calcul de la composante de vent de face (headwind component).
- Encodage de cette composante par une couleur appliquée à la trace GPX.
- Mise à jour de la colorisation lors du déplacement du curseur (si synchronisation demandée) ou statique à l’analyse.
- Légende associée.

### 2.2 Hors périmètre
- Colorisation de la trace en fonction de la vitesse absolue du vent (déjà portée par la couche raster `om://`).
- Calcul de la puissance développée par le cycliste (modèle physique complet).
- Prise en compte du vent latéral (crosswind) dans la couleur (optionnel, cf. §9).

---

## 3. Source des données vent : API JSON vs tuiles `om://`

### 3.1 Recommandation : API JSON `forecast`

Pour le calcul de l’angle et de la composante de face, **l’API JSON `forecast` reste la source la plus fiable**, pour trois raisons :

1. **Synchronisation temporelle** : l’API renvoie `wind_direction_10m` et `wind_speed_10m` pour l’**heure de passage** de chaque point (fenêtre `[départ, départ + 48 h]`), tandis que les tuiles `latest.json` reflètent la météo « courante » du modèle.
2. **Granularité** : l’API fournit une valeur par point échantillonné (5 km + sommets), ce qui correspond exactement à la granularité de la trace GPX.
3. **Simplicité** : les données sont déjà récupérées et stockées dans `lastData` (cf. PRD principal §6.1). Aucun appel supplémentaire n’est nécessaire.

**Note sur les tuiles `om://`** : le protocole `om://` expose bien `wind_direction_10m` via une **source vectorielle** dédiée (flèches directionnelles), et non via la tuile raster de vitesse[reference:0]. Cette source vectorielle est adaptée à l’**affichage des flèches sur la carte**, mais pas à l’extraction d’une valeur de direction par point de trace. L’API JSON reste donc le point d’entrée pour le calcul.

### 3.2 Variables requises

| Variable | Unité | Rôle |
|---|---|---|
| `wind_direction_10m` | degrés (0° = Nord, provenance) | Direction d’où vient le vent |
| `wind_speed_10m` | km/h (ou m/s, à convertir) | Vitesse du vent |
| `heading` (calculé) | degrés | Cap du cycliste au point considéré |

---

## 4. Calcul de l’angle relatif

### 4.1 Formule

L’angle relatif signé entre la direction du vent et le cap du cycliste est :
