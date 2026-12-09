# Spécification — HTTPS et Wake Lock pour la télécommande VisuGPS2

> Document opérationnel et technique.
> Objectif : servir la télécommande en **HTTPS** avec un certificat délivré par
> Tailscale, afin que l'iPhone et l'Android considèrent la page comme un
> **contexte sécurisé** et que `navigator.wakeLock.request('screen')` garde
> l'écran allumé.
>
> **État : implémenté.** Le backend émet/renouvelle le certificat via
> `tailscale cert`, sert en TLS (`axum-server`/rustls), expose l'état HTTPS et
> le bouton « Renouveler » ; la page télécommande active le Wake Lock dès que
> le contexte est sécurisé. Les étapes ci-dessous restent la référence pour
> l'administration Tailscale et la recette.
>
> Valeurs propres à votre installation, constatées sur le poste :
>
> - Tailnet : `tailf82257.ts.net`
> - Machine : `mac-mini-de-jean-marc`
> - Nom MagicDNS complet : `mac-mini-de-jean-marc.tailf82257.ts.net`
> - Port actuel du serveur télécommande : `17890`
> - Version Tailscale : `1.106.4`
> - CLI macOS : `/Applications/Tailscale.app/Contents/MacOS/Tailscale`
> - Identifiant Tauri : `com.jean-marc.baubet.visugps2`

---

## 0. Résumé en une page

### Aujourd'hui
- Le poste sert la page en **HTTP** sur `0.0.0.0:17890`.
- Le QR code encode `http://100.x.y.z:17890/`.
- Le code Wake Lock est déjà présent dans la page, mais il **ne peut pas
  fonctionner** : les navigateurs n'exposent `navigator.wakeLock` que dans un
  **contexte sécurisé** (HTTPS ou `localhost`).
- Safari iOS affiche « Non sécurisé » et le Wake Lock est indisponible.

### Cible
- Le poste sert la **même page** en **HTTPS** sur le port `17890`, avec un
  certificat Let's Encrypt émis par Tailscale pour
  `mac-mini-de-jean-marc.tailf82257.ts.net`.
- Le QR code encode `https://mac-mini-de-jean-marc.tailf82257.ts.net:17890/`.
- Le téléphone résout ce nom via MagicDNS (VPN Tailscale actif) et fait
  confiance au certificat.
- La page devient un contexte sécurisé : Wake Lock actif, plus d'avertissement.

### Répartition des actions

| Qui | Quoi |
|---|---|
| **Vous, dans la console Tailscale** | Activer MagicDNS et HTTPS Certificates, accepter l'avertissement CT. Vérifier les ACL. |
| **Vous, sur macOS et Windows** | Rien de manuel en régime normal : l'application émet et renouvelle le certificat. Autoriser le port au pare-feu. |
| **Vous, sur iPhone et Android** | Installer/ouvrir Tailscale, se connecter au même tailnet, laisser MagicDNS actif, ouvrir l'URL HTTPS. Aucun réglage de certificat. |
| **L'application VisuGPS2** | Émettre/renouveler le certificat, servir en TLS, utiliser le nom DNS dans le QR, conserver la liste blanche par IP. |
| **La page télécommande** | Déjà prête : le Wake Lock s'active automatiquement dès que le contexte est sécurisé. |

### Choix d'architecture recommandé
**Option B — `tailscale cert` + TLS dans le serveur Axum.**
Elle conserve le modèle de sécurité actuel (liste blanche sur l'IP Tailscale
du téléphone), le port personnalisé et l'autonomie de l'application.
L'option A (`tailscale serve`) est décrite plus loin comme alternative sans
code TLS.

---

## 1. Pourquoi HTTPS est indispensable

Le **contexte sécurisé** est une notion des navigateurs : une page servie en
HTTPS (ou sur `localhost`) peut utiliser les API puissantes. En HTTP simple :

- `navigator.wakeLock` est **absent** ou refuse la demande ;
- l'API presse-papiers peut être limitée ;
- Safari iOS affiche « Non sécurisé » ;
- un futur service worker ou une PWA installable serait refusé.

Un certificat **auto-signé** ne suffit pas : l'iPhone affiche un avertissement
et ne considère pas la page comme sûre. Il faut un certificat émis par une
autorité de confiance. Tailscale fournit exactement cela : un certificat
**Let's Encrypt** pour le nom `*.ts.net` de votre tailnet, sans nom de domaine
public ni ouverture de port sur Internet.

---

## 2. État actuel constaté

- Serveur Axum : écoute sur `0.0.0.0:17890`, sans TLS.
- QR code : construit avec la première IPv4 Tailscale du poste
  (`100.x.y.z`) et le schéma `http`.
- Liste blanche : comparaison de l'adresse TCP de la connexion avec les IP
  autorisées (maximum 5). En release, seule cette liste est acceptée ; en
  debug, le loopback est toléré pour les tests.
- Wake Lock : le code existe déjà dans `src-tauri/remote/app.js`
  (`navigator.wakeLock.request('screen')`, réessai au retour de visibilité et
  au premier appui). Il ne s'active pas tant que la page est en HTTP.
- CLI Tailscale macOS : binaire dans le bundle de l'application, absent du
  `PATH`, utilisable avec `TAILSCALE_BE_CLI=1`.
- `tailscale serve status` : « No serve config » (aucun proxy actif).
- HTTPS Certificates : à vérifier/activer dans la console (voir §4).

---

## 3. Architecture cible (option B, recommandée)

```
iPhone / Android                         Mac mini / PC Windows
┌──────────────────┐   HTTPS (TLS)       ┌──────────────────────────────┐
│ Safari / Chrome   │ ──────────────────▶ │ Axum + rustls                 │
│ Wake Lock actif   │                     │ 0.0.0.0:17890                 │
│ MagicDNS actif    │ ◀── SSE ─────────── │ certificat Let's Encrypt      │
└──────────────────┘                     │ émis par `tailscale cert`     │
        │                                │ liste blanche IP inchangée    │
        │ VPN Tailscale                  │ QR = https://<dns>:17890/     │
        ▼                                └──────────────────────────────┘
   Résolution de
   mac-mini-de-jean-marc.tailf82257.ts.net
   vers 100.x.y.z
```

Séquence au lancement de l'application :

1. Lire la configuration (`remote.json`), le port et l'option HTTPS.
2. Vérifier que Tailscale est connecté (`tailscale status --json`).
3. Lire `Self.DNSName` (nom MagicDNS complet, sans le point final).
4. Vérifier la fraîcheur du certificat local ; s'il manque ou s'il a plus de
   60 jours, exécuter `tailscale cert`.
5. Démarrer le serveur Axum en **TLS** sur `0.0.0.0:<port>` avec le certificat
   et la clé.
6. Le QR code est généré avec `https://<dns>:<port>/`.
7. Le téléphone se connecte : la connexion TCP vient de son IP `100.x`, la
   liste blanche fonctionne **exactement comme aujourd'hui**.
8. La page est un contexte sécurisé : le Wake Lock est accordé.

---

## 4. Ce que VOUS faites dans l'administration Tailscale (une fois)

### 4.1 Activer HTTPS

1. Ouvrir <https://login.tailscale.com/admin/dns>.
2. Vérifier que **MagicDNS** est activé.
3. Dans **HTTPS Certificates**, cliquer **Enable HTTPS**.
4. Accepter l'avertissement : le nom de machine et le nom du tailnet seront
   publiés dans les journaux publics **Certificate Transparency**.
5. Vérifier que le domaine affiché est bien `tailf82257.ts.net`.

> MagicDNS et HTTPS sont activés par défaut sur les tailnets récents ; ce
> n'est pas toujours le cas sur les tailnets plus anciens. Le CLI ne peut pas
> activer ce réglage à votre place : il est **de niveau compte**.

### 4.2 Vérifier le nom complet

Le nom utilisé par le certificat et le QR est :

```
mac-mini-de-jean-marc.tailf82257.ts.net
```

Il est formé du **nom de machine** et du **nom du tailnet**.
Si vous renommez la machine, l'ancien certificat et l'ancienne URL cessent
d'être valides : il faudra réémettre le certificat (l'application le fera au
prochain démarrage ou via le bouton « Renouveler »).

### 4.3 ACL (si vous en utilisez)

- Par défaut, un tailnet autorise tout entre ses membres : rien à faire.
- Si vous avez des ACL restrictives, autorisez le port TCP du serveur
  télécommande (`17890` par défaut) vers la machine qui héberge VisuGPS2.
- En option A (`tailscale serve`), c'est le port **443** qu'il faut autoriser.

### 4.4 Ne pas utiliser Funnel

`tailscale funnel` exposerait la télécommande sur Internet public. Ce n'est pas
le besoin : `serve` ou une connexion directe restent **privés au tailnet**.

### 4.5 Appareils

- Si l'approbation des appareils est activée, approuvez l'iPhone et l'Android
  dans la console.
- Vérifiez que la clé du poste et celles des téléphones ne sont pas expirées.

---

## 5. Ce que VOUS faites sur le poste macOS

### 5.1 Rien de manuel en régime normal

L'application VisuGPS2 embarque déjà la résolution du CLI Tailscale
(`/Applications/Tailscale.app/Contents/MacOS/Tailscale`, avec
`TAILSCALE_BE_CLI=1`) et l'utilisera pour émettre le certificat. En régime
normal, vous n'avez aucune commande à taper.

### 5.2 Vérifier que Tailscale est connecté

L'application le vérifie au démarrage (comportement existant). Si Tailscale
n'est pas connecté, le certificat ne peut pas être émis : l'application reste
en HTTP et le signale dans la fenêtre Télécommande.

### 5.3 Pare-feu macOS

Au premier démarrage du serveur, macOS peut demander l'autorisation
d'accepter les connexions entrantes. Acceptez pour que le port `17890` soit
joignable depuis le tailnet.

### 5.4 Commande manuelle (diagnostic uniquement)

Si vous voulez vérifier ou forcer l'émission à la main :

```bash
TAILSCALE_BE_CLI=1 "/Applications/Tailscale.app/Contents/MacOS/Tailscale" \
  cert \
  --cert-file "$HOME/Library/Application Support/com.jean-marc.baubet.visugps2/<MODE>/remote-tls/remote.crt" \
  --key-file  "$HOME/Library/Application Support/com.jean-marc.baubet.visugps2/<MODE>/remote-tls/remote.key" \
  mac-mini-de-jean-marc.tailf82257.ts.net
```

- `<MODE>` est le dossier du mode d'exécution actif (ex. `OPE`, `EVAL_xxx`).
- Les options `--cert-file` et `--key-file` sont bien supportées par votre
  version 1.106.4.
- Le certificat est valable **90 jours** ; l'application le renouvellera.

### 5.5 Emplacement des fichiers

```
<app_data_dir>/<MODE>/remote-tls/remote.crt
<app_data_dir>/<MODE>/remote-tls/remote.key
```

Sur macOS, `<app_data_dir>` vaut
`~/Library/Application Support/com.jean-marc.baubet.visugps2`.
La clé privée doit être lisible uniquement par votre utilisateur (droits
`0600`). Elle ne quitte jamais le poste.

---

## 6. Ce que VOUS faites sur le poste Windows

### 6.1 Rien de manuel en régime normal

L'application localise le CLI à
`C:\Program Files\Tailscale\tailscale.exe` (ou
`C:\Program Files (x86)\Tailscale\tailscale.exe`) et l'utilise pour émettre
le certificat. Aucun `TAILSCALE_BE_CLI` n'est nécessaire sous Windows.

### 6.2 Pare-feu Windows

- Au premier lancement, Windows Defender peut demander l'autorisation.
- Autorisez l'application sur les réseaux **privés** (et le profil utilisé par
  l'interface Tailscale).
- Vérifiez que le port `17890` n'est pas bloqué par une règle sortante/entrante.

### 6.3 Commande manuelle (diagnostic uniquement)

Dans PowerShell :

```powershell
& "C:\Program Files\Tailscale\tailscale.exe" cert `
  --cert-file "$env:APPDATA\com.jean-marc.baubet.visugps2\<MODE>\remote-tls\remote.crt" `
  --key-file  "$env:APPDATA\com.jean-marc.baubet.visugps2\<MODE>\remote-tls\remote.key" `
  mac-mini-de-jean-marc.tailf82257.ts.net
```

Mêmes remarques : certificat de 90 jours, renouvellement par l'application,
clé privée protégée par les ACL du dossier.

---

## 7. Ce que VOUS faites sur l'iPhone

### 7.1 Tailscale

1. Installer ou mettre à jour **Tailscale** depuis l'App Store.
2. Se connecter au **même tailnet** (`tailf82257.ts.net`).
3. Laisser le VPN Tailscale **connecté** (icône VPN dans la barre d'état).
4. Ne pas désactiver MagicDNS : c'est lui qui résout
   `mac-mini-de-jean-marc.tailf82257.ts.net` vers l'IP `100.x`.

Aucun profil de certificat à installer : le certificat est un Let's Encrypt
public, déjà reconnu par iOS.

### 7.2 Ouvrir la télécommande

1. Depuis l'application VisuGPS2, ouvrir la fenêtre **Télécommande** et scanner
   le QR avec l'appareil photo.
2. L'URL doit être `https://mac-mini-de-jean-marc.tailf82257.ts.net:17890/`
   et afficher un **cadenas** valide, sans « Non sécurisé ».
3. Se connecter, puis vérifier que l'écran ne se verrouille plus pendant
   l'utilisation.

### 7.3 Wake Lock sur iOS

- Nécessite **iOS 16.4 ou ultérieur** (Safari) pour l'API Wake Lock.
- L'API ne fonctionne que si la page est **au premier plan**. Si vous changez
  d'application ou verrouillez le téléphone, iOS libère le verrou ; la page le
  redemande au retour.
- Le **mode économie d'énergie** peut limiter le comportement ; testez sans.
- Ajouter la page à l'écran d'accueil (Partager → Sur l'écran d'accueil) donne
  un affichage plein écran, sans barre d'adresse.

### 7.4 Si l'écran se verrouille encore

- Vérifier que l'URL est bien `https://…ts.net` et non `http://100.x…`.
- Vérifier que la page affiche le cadenas.
- Vérifier iOS ≥ 16.4.
- Taper une fois sur la page après l'ouverture : le code redemande le verrou
  au premier appui.

---

## 8. Ce que VOUS faites sur Android

### 8.1 Tailscale

1. Installer ou mettre à jour **Tailscale** depuis le Play Store.
2. Se connecter au même tailnet.
3. Activer le VPN Tailscale (notification persistante).
4. Laisser MagicDNS actif : le VPN fournit le DNS qui résout le nom `*.ts.net`.

Aucun certificat à installer : Let's Encrypt est reconnu par Android.

### 8.2 Navigateur

- Utiliser **Chrome** à jour (le Wake Lock est supporté).
- Ouvrir `https://mac-mini-de-jean-marc.tailf82257.ts.net:17890/`.
- Vérifier le cadenas et l'absence d'avertissement.

### 8.3 Batterie et veille

- Android peut « optimiser » l'application Tailscale et couper le VPN en
  arrière-plan : réglez Tailscale sur **Sans restriction** dans les paramètres
  de batterie si la liaison se coupe.
- Le Wake Lock empêche l'écran de s'éteindre tant que la page est visible.

### 8.4 Si le nom ne résout pas

- Vérifier que le VPN Tailscale est connecté.
- Vérifier que MagicDNS est activé côté console.
- Désactiver un éventuel DNS privé qui contournerait le VPN, ou vérifier que
  le VPN Tailscale est bien le DNS actif.

---

## 9. Ce que l'APPLICATION VisuGPS2 doit faire (spécification de développement)

Cette section décrit les changements implémentés (référence du code :
`src-tauri/src/remote/tls.rs`, `server.rs`, `mod.rs`, `commands.rs`).

### 9.1 Dépendances Rust

- `axum-server` avec la fonctionnalité `tls-rustls` (compatible Axum 0.8).
  Il gère TLS et `RustlsConfig`.
- Aucun crate X.509 n'est indispensable : la fraîcheur est vérifiée par la
  date de modification des fichiers. Un crate comme `x509-parser` peut être
  ajouté plus tard pour lire précisément la date d'expiration.

### 9.2 Module certificat

Nouveau module `src-tauri/src/remote/tls.rs` :

- Chemins :
  `<mode_dir>/remote-tls/remote.crt` et `remote.key`.
- Fonction `ensure_certificate(cli, dns_name) -> Result<CertInfo, String>` :
  1. Si le certificat et la clé existent et que le certificat a moins de
     **60 jours**, ne rien faire.
  2. Sinon exécuter le CLI Tailscale :
     `cert --cert-file <crt> --key-file <key> <dns_name>`.
  3. Vérifier que les deux fichiers existent et ne sont pas vides.
  4. Poser les droits `0600` sur la clé (Unix) et restreindre les ACL
     (Windows).
  5. Retourner `CertInfo { dns_name, not_before_approx, not_after_approx }`
     (les dates peuvent être approchées par la mtime si on n'ajoute pas de
     parseur X.509).
- Politique de renouvellement :
  - au démarrage, si le certificat a plus de 60 jours ;
  - via une commande dédiée (bouton « Renouveler ») ;
  - pas plus d'une tentative toutes les 6 heures en cas d'échec, pour éviter
    les limites de Let's Encrypt (jusqu'à 34 h de blocage).
- Codes d'erreur :
  - `REMOTE_TLS_DISABLED` : HTTPS Certificates non activé dans la console ;
  - `REMOTE_TLS_ISSUE` : émission impossible (réseau, droits, CLI) ;
  - `REMOTE_NO_TAILSCALE_DNS` : nom MagicDNS indisponible.

### 9.3 Nom DNS

Le nom doit venir de `tailscale status --json` :

- champ `Self.DNSName`, par exemple
  `mac-mini-de-jean-marc.tailf82257.ts.net.` ;
- **retirer le point final** avant de construire l'URL.

Étendre `tailscale/peers.rs` et le payload `tailscale_peers` avec
`selfDnsName` (et éventuellement `httpsCertificateEnabled` si disponible).

### 9.4 Serveur TLS

Modifier `remote/server.rs` :

- En mode HTTPS, remplacer `axum::serve(listener, …)` par :

```rust
let config = axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key).await?;
axum_server::bind_rustls(("0.0.0.0", port).into(), config)
    .serve(router.into_make_service_with_connect_info::<SocketAddr>())
    .await?;
```

- `into_make_service_with_connect_info::<SocketAddr>()` est supporté par
  `axum-server` : `ConnectInfo` continue de fournir l'IP du téléphone, donc la
  liste blanche reste inchangée.
- Le flux SSE, les routes et les handlers ne changent pas.
- Après un renouvellement, recharger le certificat
  (`RustlsConfig::reload_from_pem_file`) ou redémarrer le serveur avec la
  logique de redémarrage existante.
- En mode HTTP (repli), conserver le code actuel `axum::serve`.

### 9.5 Configuration

`remote.json` gagne une option :

```json
{
  "port": 17890,
  "authorized_ips": ["100.x.y.z"],
  "auto_start": true,
  "https": true
}
```

- `https = true` (défaut) : tenter TLS, avec repli HTTP si le certificat ne
  peut pas être obtenu.
- `https = false` : conserver le comportement HTTP actuel (utile pour un
  diagnostic ou un environnement sans Tailscale).

### 9.6 Commandes et état

- `RemoteStatus` gagne : `https`, `url`, `certExpiresAt` (approché),
  `certError`.
- `remote_get_qr` construit :
  - HTTPS actif : `https://<dns>:<port>/` (omettre `:443` si le port vaut 443) ;
  - HTTPS indisponible : repli `http://<ip>:<port>/`, avec un avertissement
    explicite dans la fenêtre.
- Nouvelle commande `remote_refresh_certificate` (ou `remote_ensure_https`) :
  réémet le certificat, recharge/redémarre le serveur, met à jour le QR.
- `remote_status`/la fenêtre affichent le schéma réellement utilisé et la date
  d'expiration.

### 9.7 Fenêtre Télécommande (Vue)

- Afficher un cadenas et le schéma (`HTTPS` / `HTTP`) à côté de l'état.
- Afficher l'URL réelle et la date d'expiration du certificat.
- Bouton **Renouveler le certificat** (appelle
  `remote_refresh_certificate`).
- Avertissement clair si HTTPS est indisponible : « Wake Lock indisponible
  tant que la page n'est pas servie en HTTPS ».
- Le QR code utilise automatiquement l'URL renvoyée par le backend.

### 9.8 Repli et cas limites

- **Tailscale arrêté au lancement** : démarrer en HTTP, puis, dès que le
  store Tailscale signale `running`, appeler `remote_ensure_https` et
  redémarrer en TLS. Le téléphone devra recharger la nouvelle URL (le QR est
  mis à jour).
- **HTTPS activé mais émission impossible** : rester en HTTP, afficher
  `certError`, proposer « Réessayer ».
- **Machine renommée** : détecter le changement de `Self.DNSName` au démarrage
  ou à l'ouverture de la fenêtre, réémettre, mettre à jour le QR.
- **Certificat expiré** : réémettre avant expiration (60 jours) ; si l'émission
  échoue, conserver l'ancien certificat jusqu'à sa date réelle et avertir.
- **Changement de port** : l'URL inclut le port ; le redémarrage existant
  s'applique.
- **Windows** : mêmes chemins logiques, dans `%APPDATA%`.

### 9.9 Tests

- Unitaires :
  - construction d'URL (DNS + port, omission du 443, repli IP) ;
  - fraîcheur du certificat (mtime < 60 jours) ;
  - mapping des erreurs `tailscale cert`.
- Intégration :
  - démarrer le serveur TLS sur un port éphémère avec un certificat de test
    auto-signé (client qui ignore la vérification) ;
  - vérifier `/api/state` et la liste blanche via `ConnectInfo`.
- Manuel : macOS, Windows, iPhone, Android (voir §15).

### 9.10 Documentation projet

- `docs/COMMANDS.md` : nouvelle commande `remote_refresh_certificate` et
  champs ajoutés à `RemoteStatus`.
- `docs/DATA_STORAGE.md` : dossier `remote-tls/` (certificat et clé).
- `docs/ARCHITECTURE.md` : serveur TLS, `axum-server`, renouvellement.
- `docs/SPEC_TELECOMMANDE.md` : section HTTPS et Wake Lock.

---

## 10. Option A — `tailscale serve` (alternative sans code TLS)

À choisir si vous préférez ne pas gérer de certificat ni de TLS dans
l'application. Tailscale termine le TLS et renouvelle le certificat tout seul.

### 10.1 Console Tailscale

Identique au §4 : MagicDNS + HTTPS Certificates, avertissement CT accepté.

### 10.2 Commande sur le poste

macOS :

```bash
TAILSCALE_BE_CLI=1 "/Applications/Tailscale.app/Contents/MacOS/Tailscale" \
  serve --bg --https=443 localhost:17890
```

Windows (PowerShell) :

```powershell
& "C:\Program Files\Tailscale\tailscale.exe" serve --bg --https=443 localhost:17890
```

- `--bg` rend le proxy persistant (survit au redémarrage et à
  `tailscale down`/`up`).
- Vérifier : `tailscale serve status`.
- Arrêter : `tailscale serve reset`.
- L'URL devient `https://mac-mini-de-jean-marc.tailf82257.ts.net/` (port 443,
  **sans** `:17890`).

### 10.3 Ce que l'application doit changer

- Écouter **uniquement sur `127.0.0.1:17890`** (le proxy est local).
- QR code : `https://<dns>/` (443).
- Authentification : le proxy se connecte depuis `127.0.0.1` ; la liste
  blanche ne voit plus l'IP du téléphone. Il faut :
  - lire `X-Forwarded-For` (vérifier qu'il est bien transmis) ;
  - ne faire confiance à cet en-tête que depuis `127.0.0.1` ;
  - ou déplacer le filtrage dans les ACL Tailscale.
- Gérer `tailscale serve` (démarrage/arrêt) ou documenter la commande
  manuelle ; afficher l'URL 443 dans la fenêtre.
- Rien à faire pour le Wake Lock : la page est en HTTPS.

### 10.4 Comparaison

| Critère | Option B (`tailscale cert` + Axum TLS) | Option A (`tailscale serve`) |
|---|---|---|
| Code TLS dans l'app | Oui (rustls, chargement, renouvellement) | Non |
| Renouvellement | Géré par l'app (90 j) | Automatique |
| Liste blanche par IP | **Inchangée** | À adapter (`X-Forwarded-For`) |
| Port | 17890 conservé | 443 |
| Dépendance externe | CLI `tailscale cert` | Proxy `serve` persistant |
| URL | `https://dns:17890/` | `https://dns/` |
| Recommandation | **Oui** | Si vous voulez zéro code TLS |

---

## 11. Matrice des impacts

| Élément | Console Tailscale | App macOS | App Windows | iPhone | Android |
|---|---|---|---|---|---|
| MagicDNS | Activer | — | — | VPN actif | VPN actif |
| HTTPS Certificates | Activer + CT | — | — | — | — |
| Émission du certificat | Validation DNS-01 par Tailscale | `tailscale cert` (auto) | `tailscale.exe cert` (auto) | — | — |
| URL / QR | — | `https://dns:17890/` | idem | ouvrir le QR | ouvrir le QR |
| Liste blanche | ACL si restrictives | inchangée | inchangée | IP `100.x` | IP `100.x` |
| Wake Lock | — | — | — | iOS ≥ 16.4 | Chrome |
| Pare-feu | — | autoriser le port | autoriser le port | — | — |
| Renouvellement | — | auto (60 j) | auto (60 j) | — | — |
| Certificat à installer | — | — | — | **aucun** | **aucun** |

---

## 12. Sécurité et limites

- **Certificate Transparency** : en activant HTTPS, le nom de machine et le
  nom du tailnet sont publiés dans les journaux publics. Si le nom
  `mac-mini-de-jean-marc` est sensible, renommez la machine avant.
- **Clé privée** : reste sur le poste (`remote.key`), droits restreints. Elle
  n'est jamais transmise au téléphone ni à Tailscale.
- **Let's Encrypt** : certificats de 90 jours. Des demandes trop fréquentes
  peuvent entraîner un blocage pouvant aller jusqu'à 34 heures. D'où la
  politique « renouveler seulement après 60 jours » et le backoff en cas
  d'échec.
- **Portée réseau** : la télécommande reste privée au tailnet. Ne pas utiliser
  `tailscale funnel`.
- **Liste blanche** : inchangée en option B. En option A, elle doit être
  adaptée au proxy.
- **Wake Lock** : ne garde l'écran allumé que tant que la page est visible ;
  l'OS libère le verrou si l'application passe en arrière-plan ou si le
  téléphone est verrouillé. La page le redemande au retour.
- **Batterie** : le Wake Lock consomme de l'énergie ; c'est le comportement
  attendu pendant le pilotage.

---

## 13. Diagnostics

| Symptôme | Cause probable | Action |
|---|---|---|
| `navigator.wakeLock` undefined | Page en HTTP, ou iOS < 16.4 | Vérifier `https://` + cadenas ; mettre à jour iOS. |
| « Non sécurisé » dans Safari | URL en `http://100.x` | Utiliser l'URL `https://…ts.net`. |
| `tailscale cert` : « HTTPS is not enabled » | Réglage de compte désactivé | Console → DNS → Enable HTTPS. |
| Erreur de limite Let's Encrypt | Trop de demandes | Attendre (jusqu'à 34 h) ; ne pas boucler. |
| Le nom `ts.net` ne résout pas | VPN Tailscale coupé, MagicDNS off | Reconnecter Tailscale ; vérifier MagicDNS. |
| Connexion qui expire | Pare-feu macOS/Windows | Autoriser le port `17890` (ou 443). |
| Réponse 403 | IP du téléphone absente de la liste blanche | Ajouter l'IP dans la fenêtre Télécommande. |
| Certificat expiré | Renouvellement non effectué | Bouton « Renouveler » / redémarrer l'app. |
| URL obsolète après renommage | `Self.DNSName` a changé | Réémettre le certificat ; rescanner le QR. |
| Page HTTPS mais mauvais nom | Certificat pour un autre nom | Le QR doit utiliser le nom complet actuel. |

---

## 14. Plan de mise en œuvre dans l'application

1. **Backend — certificat**
   - `remote/tls.rs` : chemins, `ensure_certificate`, fraîcheur, droits,
     erreurs, backoff.
   - `remote/mod.rs` : appeler l'émission avant le démarrage TLS ; exposer
     `remote_ensure_https`.
2. **Backend — nom DNS**
   - `tailscale/peers.rs` : `self_dns_name` (sans point final).
3. **Backend — serveur**
   - `remote/server.rs` : `axum_server::bind_rustls` + `ConnectInfo` ;
     rechargement/redémarrage après renouvellement.
   - `Cargo.toml` : `axum-server` (tls-rustls).
4. **Backend — commandes/état**
   - `RemoteStatus` : `https`, `url`, `certExpiresAt`, `certError`.
   - `remote_get_qr` : URL HTTPS ; repli HTTP.
   - `remote_refresh_certificate`.
5. **Frontend**
   - Fenêtre Télécommande : cadenas, URL, expiration, bouton Renouveler,
     avertissement si HTTP.
6. **Documentation**
   - COMMANDS, DATA_STORAGE, ARCHITECTURE, SPEC.
7. **Validation**
   - tests unitaires et d'intégration ;
   - recette macOS, Windows, iPhone, Android.

---

## 15. Checklist finale (recette)

### Administration Tailscale
- [ ] MagicDNS activé.
- [ ] HTTPS Certificates activé et avertissement CT accepté.
- [ ] Nom complet vérifié : `mac-mini-de-jean-marc.tailf82257.ts.net`.
- [ ] ACL autorisant le port `17890` (ou 443 en option A) si ACL restrictives.
- [ ] Aucun Funnel actif.

### macOS
- [ ] Tailscale connecté.
- [ ] Fenêtre Télécommande : certificat émis, URL HTTPS affichée.
- [ ] Pare-feu autorisé.
- [ ] QR code scannable, URL `https://…ts.net:17890/`.

### Windows
- [ ] Tailscale connecté.
- [ ] Certificat émis dans `%APPDATA%\…\remote-tls\`.
- [ ] Pare-feu autorisé.
- [ ] QR code/URL HTTPS identiques au macOS.

### iPhone
- [ ] Tailscale connecté, MagicDNS actif.
- [ ] URL HTTPS ouverte, cadenas valide, pas de « Non sécurisé ».
- [ ] Écran maintenu allumé pendant l'utilisation (iOS ≥ 16.4).
- [ ] Le verrou est bien libéré quand on quitte la page (comportement normal).

### Android
- [ ] Tailscale connecté, MagicDNS actif.
- [ ] Chrome à jour, URL HTTPS, cadenas valide.
- [ ] Écran maintenu allumé.
- [ ] Tailscale en « Sans restriction » si le VPN se coupe en veille.

### Exploitation
- [ ] Renouvellement testé (bouton ou date forcée).
- [ ] Après renommage de la machine : réémission + nouveau QR vérifiés.
- [ ] En cas d'échec d'émission : repli HTTP + avertissement visibles.

---

## 16. Ce qu'il ne faut pas faire

- Ne pas utiliser `tailscale funnel` : la télécommande serait publique.
- Ne pas installer un certificat auto-signé sur les téléphones : lourdeur et
  risque d'erreur, alors que Tailscale fournit un certificat de confiance.
- Ne pas renouveler le certificat en boucle en cas d'erreur : risque de
  blocage Let's Encrypt.
- Ne pas exposer la clé privée (`remote.key`) ni la copier sur le téléphone.
- Ne pas supprimer `/Applications/Tailscale.app` ou le service Windows
  Tailscale : l'émission du certificat en dépend.
