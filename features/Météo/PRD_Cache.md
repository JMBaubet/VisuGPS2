# PRD — Cache des données météo spatiales Open-Meteo (`om://` / `.om`)

**Version :** 1.0
**Statut :** spécification technique prête pour implémentation
**Application cible :** GPX Météo — Tauri (Rust) + Vue 3 + Vuetify + Mapbox GL JS (`@openmeteo/weather-map-layer`)

---

## 1. Contexte et objectifs

Les couches météo cartographiques de GPX Météo s’appuient sur le protocole `om://` d’Open-Meteo, qui résout des manifestes (`latest.json`) et des fichiers binaires `.om` hébergés sur `data-spatial.open-meteo.com`. L’observation réseau montre que le chargement des tuiles/données prend plusieurs centaines de millisecondes, ce qui dégrade la réactivité perçue au chargement et lors des déplacements de carte ou des changements de couches.

L’inspection HTTP d’un fichier `.om` daté montre :
- absence d’en-tête `Cache-Control` ;
- présence de `ETag` et `Last-Modified`, autorisant uniquement une revalidation conditionnelle (`304 Not Modified`), donc un aller-retour réseau résiduel ;
- `Access-Control-Max-Age: 600` limité au préflight CORS, sans effet sur le cache des données ;
- `Content-Type: application/octet-stream` et taille importante (ex. ~112 Mo pour un fichier observé) ;
- en-têtes de quota (`x-ratelimit-limit: 600.0`) incitant à limiter les appels redondants ;
- URL datée et versionnée (`.../{modele}/{YYYY}/{MM}/{DD}/{runZ}/{timestamp}.om`), donc contenu **immuable** pour un run et une échéance donnés, à l’inverse de `latest.json` qui évolue à chaque nouveau run.

Objectifs :
1. Réduire le temps d’affichage des couches météo `om://` en servant les données depuis un cache local.
2. Diminuer le nombre de requêtes réseau et la consommation de quota Open-Meteo.
3. Garantir la fraîcheur des données lorsque le modèle ou l’échéance évolue (`latest.json`).
4. Permettre un fonctionnement dégradé (données en cache) en cas de réseau lent ou indisponible.
5. Rester strictement limité aux données `om://` / `data-spatial.open-meteo.com` (les tuiles de fond Mapbox, le GPX et les assets applicatifs ne sont pas concernés).

---

## 2. Périmètre

### 2.1 Dans le périmètre
- Manifestes `latest.json` Open-Meteo utilisés par `om://`.
- Fichiers binaires `.om` datés (immuables) et requêtes partielles éventuelles (`Range` / `206`).
- Interception/proxyfiage côté Rust Tauri des requêtes émises par le WebView/Mapbox GL JS vers `data-spatial.open-meteo.com`.
- Cache mémoire et cache disque persistant.
- Politique de fraîcheur, invalidation, éviction LRU, quota disque.
- Indicateurs d’état et réglages utilisateur (taille, vider, désactiver).
- Fallback hors-ligne / stale.

### 2.2 Hors périmètre
- Cache des tuiles de fond Mapbox (`api.mapbox.com`, styles, fonts, sprites).
- Cache du fichier GPX importé ou des résultats d’analyse `forecast` JSON (traités par ailleurs).
- Cache partagé entre utilisateurs ou serveur central.
- Pré-téléchargement massif de runs futurs (hors V1, cf. §11).
- Compression/réécriture des fichiers `.om`.

---

## 3. Contraintes et comportement de la source

| Élément | Constat / contrainte |
|---|---|
| En-têtes HTTP | Pas de `Cache-Control` ; `ETag`, `Last-Modified` présents ; `Access-Control-Max-Age` ne concerne que CORS. |
| Immuabilité | Une URL `.om` datée (`.../0600Z/2026-12-17T1200.om`) est immuable une fois publiée. |
| Volatilité | `latest.json` change lorsqu’un nouveau run est publié ; TTL court et/ou revalidation conditionnelle requis. |
| Taille | Fichiers `.om` potentiellement très volumineux (ex. ~112 Mo observé) ; le client peut émettre des requêtes `HEAD`, `GET` et éventuellement `Range`. |
| Quota | `x-ratelimit-limit` côté serveur (ex. 600) ; le cache doit réduire les appels. |
| Cross-origin | `Origin` et CORS à préserver ; un proxy local Rust doit renvoyer des en-têtes CORS compatibles avec le WebView. |
| Protocole | `om://` est intercepté par `@openmeteo/weather-map-layer` ; le WebView ne garantit pas un cache fiable pour ce flux. |

---

## 4. Architecture cible

### 4.1 Vue d’ensemble

```
Mapbox GL JS + @openmeteo/weather-map-layer (Vue 3)
        │  requêtes om:// → réécrites vers proxy local
        ▼
Proxy HTTP local Rust (Tauri) — 127.0.0.1:<port>
        │  1. Lookup cache (mémoire → disque → index)
        │  2. Si miss : requête conditionnelle / Range vers data-spatial.open-meteo.com
        │  3. Stockage + réponse au WebView
        ▼
Cache disque (app_cache_dir/om_cache) + index SQLite
```

### 4.2 Mode d’interception recommandé : proxy HTTP local Rust

- Un serveur HTTP local léger (ex. `axum` / `hyper` / `tiny_http`) écoute sur `127.0.0.1` avec un port aléatoire au démarrage, exposé à Vue via une commande Tauri.
- Les URL `om://https://data-spatial.open-meteo.com/...` sont réécrites vers `http://127.0.0.1:<port>/om?url=https%3A%2F%2Fdata-spatial.open-meteo.com%2F...` (ou via un préfixe de chemin dédié).
- Le proxy relaie `HEAD`, `GET`, `Range`, `If-None-Match`, `If-Modified-Since` et renvoie `200`, `206`, `304`, avec les en-têtes `Content-Type`, `Content-Length`, `Content-Range`, `ETag`, `Last-Modified`, `Access-Control-Allow-Origin` adaptés.
- Avantages : transparence vis-à-vis du worker WASM de `weather-map-layer`, gestion naturelle des `Range` et du CORS, découplage propre entre le front et le cache.
- Alternative acceptable : protocole personnalisé Tauri (`om-cache://`) ou plugin proxy, à condition de supporter `Range` et `HEAD`.

### 4.3 Deux niveaux de cache

1. **Cache mémoire (process Rust)** :
   - Pour les manifestes `latest.json` et les petites réponses / métadonnées.
   - TTL court (ex. 5–15 min), éviction immédiate ou LRU en mémoire.
2. **Cache disque persistant** :
   - Pour les fichiers `.om` et éventuellement les plages `Range`.
   - Survit au redémarrage de l’application.
   - Localisation : `app_cache_dir()/om_cache/` (répertoire système de cache de l’application Tauri).

---

## 5. Clés, fraîcheur et politique de TTL

### 5.1 Clé de cache
- **Manifeste** : URL normalisée de `latest.json` (incluant modèle et éventuels paramètres de variable).
- **Fichier `.om` daté** : URL complète normalisée (le run et l’échéance font partie de l’URL).
- **Requête `Range`** (si utilisée) : clé = URL + plage demandée, ou stockage dans un fichier sparse/chunked associé à l’URL complète (cf. §6).

### 5.2 Règles de fraîcheur

| Ressource | TTL / règle | Revalidation |
|---|---|---|
| `.om` daté (immuable) | Longue durée (ex. 7 jours, ou éviction LRU avant expiration) | Aucune requête réseau tant que présent et valide ; revalidation optionnelle si l’utilisateur force le rafraîchissement. |
| `latest.json` | Court (ex. 5–15 min, configurable) | Requête conditionnelle `If-None-Match` / `If-Modified-Since` à expiration ; accepter `304`. |
| Réponse `Range` / `206` | Aligné sur le `.om` parent | Idem parent ; stockage par plages. |

### 5.3 Mode stale-while-revalidate
- Pour `latest.json` expiré : servir immédiatement la version en cache (stale), déclencher une revalidation en arrière-plan, mettre à jour le cache et notifier si le manifeste a changé.
- Si le réseau est indisponible : servir la dernière version connue et journaliser l’état « hors-ligne / cache ».

---

## 6. Gestion des fichiers `.om`, tailles et `Range`

### 6.1 Deux stratégies possibles (à supporter)

- **Mode A — Fichier complet** : télécharger et stocker le `.om` entier lors de la première demande (utile si le lecteur consomme tout le fichier).
- **Mode B — Cache par plages / chunked** : le client émet des `Range` ; le proxy stocke les plages demandées dans un fichier sparse ou une base de chunks et répond aux recouvrements sans retélécharger. Recommandé si l’observation réseau confirme des requêtes `206`.

### 6.2 Règles
- Détecter la présence de `Range` dans la requête entrante ; si le client demande une plage non couverte, requêter le serveur avec la même plage (ou la compléter) puis stocker.
- Ne jamais télécharger un fichier de >100 Mo en entier si seule une plage de quelques Ko est demandée par le lecteur.
- En mode A, vérifier `Content-Length` avant téléchargement et appliquer un plafond configurable (ex. 150 Mo par fichier) avec message d’erreur explicite si dépassement.
- Si le serveur répond `206`, préserver `Content-Range` et le code `206` vers le WebView.

---

## 7. Stockage et index

### 7.1 Arborescence disque
```
app_cache_dir/
  om_cache/
    index.db                # SQLite (ou équivalent)
    blobs/
      <sha256_ou_hash_url>.om
    ranges/
      <hash_url>.ranges     # métadonnées / fichier sparse si mode B
```

### 7.2 Index (SQLite)
Table `cache_entries` :
- `url` (TEXT, PK)
- `kind` (`manifest` | `om_file`)
- `etag` (TEXT)
- `last_modified` (TEXT)
- `content_length` (INTEGER)
- `content_type` (TEXT)
- `file_path` (TEXT)
- `cached_at` (INTEGER epoch ms)
- `expires_at` (INTEGER epoch ms, nullable)
- `last_accessed` (INTEGER epoch ms)
- `hit_count` (INTEGER)
- `status` (`fresh` | `stale` | `partial` | `error`)

Table `range_chunks` (si mode B) :
- `url` (TEXT)
- `range_start` (INTEGER)
- `range_end` (INTEGER)
- `file_offset` (INTEGER)
- `length` (INTEGER)

### 7.3 Concurrence (single-flight)
- Verrou par clé (mutex/OnceCell dans un `DashMap`) pour éviter que plusieurs workers Mapbox ne déclenchent en parallèle le même téléchargement.
- Les demandes concurrentes sur une clé en cours de téléchargement attendent le résultat ou reçoivent un statut « en chargement ».

### 7.4 Éviction et quota
- Quota disque configurable (ex. 1 Go par défaut, max 5 Go) et quota mémoire (ex. 64 Mo).
- Éviction LRU basée sur `last_accessed`, en priorité :
  1. entrées expirées non utilisées ;
  2. fichiers `.om` de runs anciens ;
  3. plages partielles les moins récentes.
- Ne jamais évincer un fichier en cours de lecture (refcount/lease).
- Nettoyage au démarrage si dépassement de quota ; journalisation des tailles.

---

## 8. Sécurité, CORS et fiabilité

- Le proxy local écoute uniquement sur `127.0.0.1` et exige un jeton de session généré par Rust, vérifié à chaque requête (empêche toute page externe d’utiliser le proxy).
- En-têtes CORS renvoyés : `Access-Control-Allow-Origin` limité à l’origine du WebView Tauri (ou `*` uniquement si nécessaire), `Access-Control-Allow-Headers: range, if-none-match, if-modified-since`, `Access-Control-Expose-Headers: content-range, content-length, etag, last-modified, accept-ranges`.
- Timeouts réseau raisonnables et propagation d’erreurs claires au WebView (`502`/`504` avec corps JSON) sans casser la carte.
- En cas d’échec réseau et de cache vide : réponse d’erreur ; la couche concernée est masquée côté UI et un message apparaît dans le panneau de statut.
- Validation basique de l’URL autorisée : uniquement les hôtes Open-Meteo nécessaires (`data-spatial.open-meteo.com`, `map-tiles.open-meteo.com` le cas échéant), pas de proxy ouvert vers Internet.

---

## 9. Observabilité et interface utilisateur

### 9.1 Panneau Réglages « Cache météo »
- État : activé/désactivé (défaut activé).
- Taille utilisée / quota disque, nombre d’entrées, taux de hit/miss de la session.
- Actions : **Vider le cache**, **Recharger les manifestes**, **Voir les derniers appels** (optionnel).
- Réglage TTL `latest.json` (5, 10, 15 min) — défaut 10 min.
- Réglage quota disque.

### 9.2 Indicateurs discrets
- Dans le panneau de statut / logs : badge `cache: hit` / `miss` / `revalidated` / `offline` lors du chargement des couches.
- Info-bulle ou mention optionnelle sur la légende des couches météo : « données en cache · HH:MM » ou « données live ».

### 9.3 Logs Rust
- Événements structurés : clé, source (`memory`/`disk`/`network`), code HTTP, durée, taille, décision (`fresh`, `stale`, `304`, `206`).
- Niveau debug activable sans reconstruire l’application.

---

## 10. Critères d’acceptation

1. **Réactivité** : au second chargement d’une même couche/run/échéance dans une session, le temps de disponibilité des données `om://` est réduit significativement (cible : < 100 ms pour les manifestes en mémoire, service local immédiat pour les `.om` en cache).
2. **Réduction réseau** : aucune requête réseau vers `data-spatial.open-meteo.com` pour un `.om` daté déjà présent et valide.
3. **Fraîcheur** : `latest.json` est revalidé selon le TTL configuré ; en cas de `304`, le cache est conservé ; en cas de nouveau manifeste, les nouvelles URLs `.om` sont résolues et chargées.
4. **Range** : si le client émet des requêtes `Range`, elles sont honorées en `206` sans téléchargement complet inutile.
5. **Persistance** : après redémarrage complet de l’application Tauri, les `.om` en cache disque restent disponibles sans réseau.
6. **Hors-ligne / erreur réseau** : avec réseau coupé, les données en cache s’affichent ; les données absentes échouent proprement (message UI, pas de crash).
7. **CORS / WebView** : Mapbox GL JS et `@openmeteo/weather-map-layer` fonctionnent sans erreur CORS via le proxy local ; `HEAD`, `GET`, `Range`, `304` sont correctement relayés.
8. **Quota / éviction** : dépassement du quota déclenche l’éviction LRU ; la taille disque revient sous le seuil ; aucun fichier en cours d’utilisation n’est supprimé.
9. **Sécurité** : requête sans jeton de session rejetée ; hôte non autorisé rejeté.
10. **Périmètre** : le cache ne stocke que les URL Open-Meteo concernées ; aucune ressource Mapbox/GPX n’est mise en cache par ce mécanisme.

---

## 11. Points d’interrogation / évolutions possibles

- **Préchargement par run** : télécharger à l’avance les `.om` du run actif pour une trace GPX donnée (bounding box) afin de rendre le scrub du curseur instantané.
- **Cache partagé par bounding box de trace** : ne conserver que les données utiles au parcours, plutôt que des fichiers entiers.
- **Politique par modèle** : quota distinct pour `icon_eu`, `arome`, `ecmwf_ifs` selon la fréquence d’usage.
- **Compression/déduplication** des chunks si le mode B génère beaucoup de plages.
- **Télémétrie locale agrégée** (temps gagné, octets économisés) affichée dans le panneau Cache.
- **Bouton « forcer le live »** pour ignorer le cache une fois (utile en préparation de sortie).
- **Purge automatique des runs obsolètes** au-delà de N jours.

---

## 12. Plan d’implémentation indicatif

1. **Phase 1 — MVP** : proxy local Rust + cache disque des `.om` complets + cache mémoire/TTL pour `latest.json` + réécriture URL côté JS + réglages simples (activer/vider).
2. **Phase 2 — Range & quota** : support `Range`/`206` avec cache par plages ou fichier sparse, quota et éviction LRU, single-flight.
3. **Phase 3 — Observabilité & hors-ligne** : indicateurs UI, logs structurés, stale-while-revalidate, persistance validée après redémarrage.
4. **Phase 4 — Optimisations** : préchargement ciblé par trace, purge automatique des runs anciens.

---

*Fin du document.*