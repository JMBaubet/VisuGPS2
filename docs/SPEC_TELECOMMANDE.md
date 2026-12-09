# Spécification — Télécommande Tailscale

> Pilotage de la vue **Édition caméra** depuis un téléphone connecté au tailnet.
> Source de vérité du code : `src-tauri/src/remote/`, `src-tauri/remote/` (page
> device), `src/stores/remote.ts`, `src/components/Remote/`.

## 1. Objectif

Le poste VisuGPS2 héberge un petit serveur HTTP (Axum) joignable sur son adresse
Tailscale (`100.x.y.z`). Un navigateur mobile ouvre une page servie par ce
serveur, reçoit l'état de la vue d'édition en temps réel (SSE) et renvoie des
commandes (POST). Le desktop reste la **source de vérité** : le serveur ne fait
que relayer les messages au frontend Vue, qui applique les commandes au store
`edition` et republie un instantané.

```
Téléphone (navigateur)                Desktop Tauri
┌──────────────────┐  HTTPS (TLS)      ┌──────────────────────────────┐
│ page HTML/JS      │ ──POST message──▶│ Axum /api/message             │
│ EventSource SSE   │◀─SSE app_state───│ broadcast + état miroir       │
│ heartbeat 2 s     │ ──POST beat─────▶│ horodatage device             │
└──────────────────┘                   │  └─ emit tailremote:message   │
                                       │ Vue store remote → edition.ts │
                                       │ snapshot → remote_push_event  │
                                       └──────────────────────────────┘
```

## 2. Cycle de vie

1. Au lancement (`lib.rs`, `setup`), `remote::init` lit `remote.json` et
   `start_auto` démarre le serveur si `auto_start = true`. Un échec de bind
   (port occupé) est journalisé et n'empêche pas l'application de démarrer.
2. `App.vue` (fenêtre `main` uniquement) appelle `remoteStore.install()` :
   polling `remote_status` toutes les 2 s, listeners
   `tailremote:message_received` / `tailremote:devices_changed`, publication de
   l'instantané `{ view, edition }` (throttle 180 ms).
3. Le device ouvre `http://{ip}:{port}/`, récupère `/api/state`, ouvre le flux
   SSE et envoie un heartbeat toutes les 2 s.
4. À la connexion SSE, le serveur émet `tailremote:devices_changed` : le
   desktop publie immédiatement un instantané frais.
5. « Déconnexion » sur la page device : `POST /api/disconnect`, le serveur
   retire la session et diffuse `{"key":"disconnect","value":ip}` ; la page
   ferme son `EventSource` et affiche l'écran « Déconnecté ». L'icône de la
   toolbar repasse au bleu.

## 3. Configuration (`remote.json`)

Fichier propre au mode actif, à côté de `config.toml` :

```json
{ "port": 17890, "authorized_ips": ["100.64.1.2"], "auto_start": true }
```

- Port 1024–65535 ; en cas de port occupé, l'ancien service est remis en route.
- Cinq adresses maximum, canonisées (IPv4-mapped IPv6 déplié, doublons
  supprimés).
- Voir `docs/DATA_STORAGE.md` § `remote.json`.

## 4. API HTTP

Toutes les routes `/api/*` vérifient l'adresse de la connexion TCP contre la
liste blanche (**403** sinon). En mode debug uniquement, le loopback est
toujours accepté pour tester la page sur le poste.

| Méthode | Route | Rôle |
|---|---|---|
| GET | `/` (+ `/styles.css`, `/app.js`) | Page device embarquée (`rust-embed`, `no-store`). |
| GET | `/api/health` | `ok` (sonde, non authentifiée). |
| GET | `/api/state` | `{ ip, heartbeatIntervalMs, state }` — `state.app_state` contient le dernier instantané. |
| GET | `/api/events` | SSE. Événements `data: {"key":"app_state","value":…}` ; keepalive 5 s. |
| POST | `/api/message` | `{ type, key, value }` — heartbeat interne ou événement Tauri. |
| POST | `/api/disconnect` | Retire le device appelant et lui demande de couper le flux. |

**Surveillance** : le device envoie `{"type":"heartbeat","key":"heartbeat"}`
toutes les 2 s. Le serveur horodate chaque session (nombre de flux SSE ouverts
+ dernier heartbeat). Un device connecté mais silencieux depuis plus de
3 × 2 s est « muet » ; un device déconnecté depuis plus de 60 s est oublié.

## 5. Messages montants (device → desktop)

Le serveur émet le message brut dans `tailremote:message_received` ; le store
`remote` l'applique au store `edition`.

| `type` | `key` | `value` | Effet |
|---|---|---|---|
| `action` | `play_pause` | `true` | Bascule lecture/pause (si keyframes). |
| `action` | `prev_rdv` / `next_rdv` | `true` | RdV précédent/suivant (pause + seek + sélection). |
| `action` | `go_start` / `go_end` | `true` | Début / fin de trace. |
| `action` | `toggle_accelerated` | `true` | Lecture accélérée (facteur paramétré). |
| `action` | `toggle_validation_mode` | `true` | Mode validation ↔ lecture. |
| `action` | `validate_segment` | `true` | Verrouille le segment courant (persisté). |
| `action` | `invalidate_segment` | `true` | Déverrouille + marque le segment courant (persisté). |
| `action` | `add_keyframe` | `true` | Insère un keyframe à la distance courante. |
| `action` | `delete_keyframe` | `true` | Supprime le keyframe courant (garde km 0 / verrous). |
| `action` | `set_aspect` | `"16:9"` / `"4:3"` | Change le ratio (recharge le jeu keyframes). |
| `action` | `reset_pitch` / `reset_zoom` | `true` | Remet la valeur par défaut du paramètre. |
| `action` | `target_move` | `{dx, dy}` | Déplace la cible (centre caméra) en pixels écran. |
| `set_value` | `pitch` | nombre | Pitch absolu borné 0–85°. |
| `set_value` | `zoom` | nombre | Zoom absolu borné 0–22. |
| `set_value` | `bearing` | nombre | Cap absolu normalisé [0, 360). |
| `heartbeat` | `heartbeat` | horodatage | Preuve de vie (non relayée au frontend). |

Les éditions caméra venues du device **mettent la lecture en pause** et sont
persistées 500 ms après la dernière modification. Les commandes sont ignorées
hors d'un keyframe ou si la caméra du keyframe est figée (segment validé ou
keyframe hérité).

## 6. Instantané descendant

Publié par `remote_push_event('app_state', …)` à chaque changement significatif
et à la connexion d'un device :

```ts
{
  view: 'accueil' | 'editionCamera' | 'other',
  edition?: {
    ready, isPlaying, accelerated, speed, validationMode,
    aspect: '16:9' | '4:3',
    distanceM, totalDistanceM,
    onKeyframe,
    keyframe: {           // null hors keyframe
      distanceM, pitch, zoom, bearing,
      locked, inherited, isStart, canDelete
    } | null,
    segment: { fromM: number | null, locked, inherited },
    canPrevRdv, canNextRdv, canGoStart, canGoEnd,
    defaultPitch, defaultZoom
  }
}
```

`view` vaut `other` pour les vues hors Accueil/Édition ; la page device les
traite comme l'accueil.

## 7. Interface device

Aucun en-tête permanent : la page est entièrement dédiée aux commandes. Un
bandeau fin « Reconnexion… » n'apparaît que pendant une coupure SSE. En
**format portrait**, l'IHM est masquée et remplacée par une invitation à
passer l'appareil en paysage ; les dispositions ci-dessous s'appliquent en
format horizontal.

### Écrans

| Écran | Déclencheur | Contenu |
|---|---|---|
| Connexion | avant le premier instantané | spinner, « Serveur injoignable » + retry si nécessaire |
| Accès refusé | 403 | explication de la liste blanche |
| **Accueil** | `view ≠ editionCamera` | titre « Accueil » + bouton **Déconnexion** de taille normale |
| **Édition** | `view = editionCamera` et `ready` | dispositions ci-dessous |
| Déconnecté | déconnexion locale ou `disconnect` | bouton **Reconnecter** (rechargement) |

### Édition hors keyframe

Grille **6 colonnes × 3 rangées de hauteur égale** :

- rangée 1 : 16/9 (1/6), bouton unique **Valider/Invalider** (3/6), Mode (2/6) ;
- rangée 2 : RdV précédent (1/6), `+ Keyframe` avec icône de cadre verte (3/6),
  RdV suivant (1/6), `Km` (1/6) ;
- rangée 3 : début (1/6), Lecture/Pause (3/6), accéléré (1/6), fin (1/6).

Les cinq boutons de navigation (16/9, RdV précédent, début, RdV suivant, fin)
font exactement 1/6 de largeur. Les RdV précédent/suivant sont des chevrons
verts. Le bouton unique porte l'**action disponible** : « valider » en blanc
quand le segment n'est pas validé, « invalider » en rouge quand il l'est.

### Édition sur keyframe

Grille **1/6 + 4/6 + 1/6** :

- colonne gauche (1/6) : **pad Pitch** — même trame hachurée que la Cible,
  libellé « Pitch » à l'intérieur, **aucun curseur ni barre de niveau** ;
  valeur et réinitialisation dans le bouton inférieur ;
- colonne centrale (4/6) : en-tête **CAP** avec la valeur **centrée**,
  bandeau de boussole gradué **tous les 15°** (nom cardinal sur les multiples
  de 45°, valeur en degrés sous chaque graduation), puis un bloc de boutons
  (chevrons verts RdV précédent/suivant, Lecture/Pause, suppression
  `mdi-delete` rouge) et, à sa droite, le **touchpad Cible** occupant
  **50 % de la largeur du compas** (la moitié du centre) et toute la hauteur
  du bloc de boutons ;
- colonne droite (1/6) : pad Zoom, même principe que le Pitch.

Le touchpad **Cible** bascule la carte du poste en **vue du dessus (pitch 0°)**
pendant le déplacement, puis restaure le pitch du keyframe au relâchement. Un
**double-tap** (deux appuis rapprochés) recentre la cible sur le point courant
de la trace. Pendant le déplacement, la **croix de visée** du poste est
affichée au centre de la carte (agrandie et contrastée). Un double-tap sur un
pad **Pitch** ou **Zoom** le remet à sa valeur par défaut (`pitchDefaut` /
`zoomDefaut`, 60° / 16,0). Le pas de déplacement et le recentrage sont
persistés avec le keyframe.

Les gestes utilisent les événements pointeur (`touch-action: none`) avec écho
local optimiste ; les valeurs sont réconciliées par l'instantané (fenêtre de
grâce de 400 ms pendant un drag). Les petits deltas s'accumulent en continu
(aucun arrondi intermédiaire) : un glissement lent reste fluide. Le Pitch suit
la sensibilité nominale du pad (pas de 1°) ; le Zoom applique un facteur
**0,1** et un pas de **0,1** pour un réglage fin. Le zoom de page par
double-tap (Safari iOS, qui ignore `user-scalable=no`) est désactivé par
`touch-action: manipulation` sur la racine et, en complément, par un garde
`touchend` qui annule le second appui à moins de 300 ms (`passive: false`).

## 8. Icône de la toolbar (`mdi-remote`)

Priorité de haut en bas :

| Couleur | Condition |
|---|---|
| **Gris** `#9E9E9E` | Tailscale non installé ou non démarré. |
| **Rouge** `#F44336` | Aucune adresse autorisée (liste blanche vide). |
| **Orange** `#FF9800` | Serveur arrêté, ou un device a dépassé **3 heartbeats** (≥ 6 s) sans réponse. |
| **Vert** `#4CAF50` | Au moins un device connecté (SSE) avec heartbeat frais. |
| **Bleu** `#2196F3` | Serveur prêt, liste blanche renseignée, aucun device connecté (état de repos). |

Clic : ouvre la fenêtre **Télécommande** (QR, URL copiable, liste blanche avec
les pairs Tailscale, port, devices connectés, légende des couleurs).

## 9. Sécurité et limites

- Transport : WireGuard de Tailscale, **HTTP ou HTTPS**. En HTTPS, le
  certificat Let's Encrypt est émis par `tailscale cert` pour le nom MagicDNS
  du poste (`remote-tls/`, renouvelé à 60 jours) ; repli HTTP avec
  avertissement si l'émission échoue. Détails :
  `docs/SPEC_HTTPS_TELECOMMANDE.md`.
- Filtrage par adresse de connexion ; aucune authentification par jeton.
- Le serveur s'arrête avec l'application : le device perd la liaison.
- Pas de flux vidéo du rendu Mapbox : la page device est un panneau de
  commandes, pas un moniteur.
- macOS/Windows peuvent demander l'autorisation du pare-feu à la première
  écoute du port.
- **Écran allumé** : la page demande `navigator.wakeLock.request('screen')` au
  chargement, à **chaque appui** tant que le verrou n'est pas tenu, et au
  retour de visibilité. Une **petite barre d'état en bas de page** (verte
  tenue, orange non tenue, rouge non supportée) et un bandeau d'aide placé
  juste au-dessus signalent l'état. L'API exige un **contexte sécurisé**
  (HTTPS) ; sur iOS, Safari n'accorde le verrou qu'après un **vrai toucher**,
  le **mode économie d'énergie** (Auto-Lock 30 s) peut le neutraliser, et
  l'**écran d'accueil** (PWA) ne le supporte qu'à partir d'iOS 18.4 — la page
  invite alors à ouvrir dans Safari. La fenêtre Télécommande du poste affiche
  l'état HTTPS, le certificat et le bouton **Renouveler**.

## 10. Recette

1. `cargo test` (dont le test HTTP du module `remote` et le catalogue de
   commandes) ; `npm run build`.
2. Lancer l'application, démarrer Tailscale, ouvrir la fenêtre Télécommande,
   scanner le QR avec le téléphone.
3. Vérifier : icône verte, page Édition sur le téléphone, pitch/zoom/cap/cible,
   RdV, lecture, validation, ajout/suppression, bascule de format.
4. Déconnexion depuis le téléphone → écran « Déconnecté », icône bleue.
5. Arrêter Tailscale → icône grise ; vider la liste blanche → icône rouge ;
   geler la page ~6 s → icône orange ; la relancer → icône verte.
