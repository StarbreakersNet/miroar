# Miroar

Regarder l'écran d'un **hôte** depuis un **client**, en réseau local, à faible latence et en haute fidélité : texte net (HEVC 4:4:4), 10 bits, jusqu'à 4K à 165 images par seconde.

L'hôte est aujourd'hui un ordinateur Windows avec une carte NVIDIA (d'autres systèmes seront étudiés plus tard). Le client est multiplateforme à terme : macOS pour le MVP, puis Windows et Linux, peut-être iOS et Android.

Miroar sert à **voir**, pas à piloter : ni clavier, ni souris, ni manette ne passent du client à l'hôte. Le cas d'usage de départ : un PC de jeu (l'hôte) qui diffuse un bureau ultra-large de 3840 × 1080, affiché sur la moitié basse d'un Samsung Odyssey Ark 2 (4K, 165 Hz) branché à un Mac mini M4 (le client).

## Sommaire

- [Architecture](#architecture)
- [Format du flux](#format-du-flux)
- [Mises à jour](#mises-à-jour)
- [Plan](#plan)
- [Développement](#développement)
- [Conventions](#conventions)

## Architecture

```
Hôte Windows (miroar-server)                        Client macOS (app Miroar)
┌──────────────────────────────────┐               ┌──────────────────────────────────────────┐
│ Capture DXGI  ──► NVENC HEVC     │   UDP + FEC   │ Réception ──► Réassemblage ──► Décodage  │
│ (texture GPU)     4:4:4 10 bits  │ ────────────► │ (chiffrée)    + FEC            VideoToolbox│
│                                  │               │                                   │      │
│ Audio WASAPI (loopback) ─────────┼──────────────►│ Audio CoreAudio        Rendu Metal ◄┘      │
│                                  │   TCP         │                        fenêtre native      │
│ Canal de contrôle (appairage,    │ ◄───────────► │ Cœur du client  ◄──► App Tauri + Vue 3     │
│ format, image clé, statistiques) │               │ (miroar-client-core)   (hôtes, stats)      │
└──────────────────────────────────┘               └──────────────────────────────────────────┘
```

Un seul dépôt, un seul workspace Cargo :

| Dossier | Crate | Rôle |
|---|---|---|
| `protocol/` | `miroar-protocol` | Ce que le serveur et le client partagent : format vidéo et négociation, en-tête des paquets, découpage des images, FEC, chiffrement, messages de contrôle. Aucune dépendance à un système. |
| `logging/` | `miroar-logging` | Les journaux, communs au serveur et au client : lignes lisibles (heure locale, niveau, module), un fichier par jour, relecture de l'historique pour la page Journaux. |
| `update/` | `miroar-update` | Les mises à jour, communes au serveur et au client : Releases GitHub, empreintes SHA-256, remplacement du programme. |
| `server/` | `miroar-server` | Le serveur, sur l'hôte Windows : capture de l'écran, encodage NVENC, audio, envoi UDP, canal de contrôle. |
| `client-core/` | `miroar-client-core` | Le cœur du client : connexion, réception, décodage VideoToolbox, rendu Metal dans une fenêtre native, audio, statistiques. Il ne connaît pas Tauri : une interface native (SwiftUI) pourra le reprendre. |
| `app/` | `miroar` (dans `app/src-tauri/`) | L'app du client : Tauri 2, Vue 3, TypeScript, Naive UI. Liste des hôtes, réglages du flux, statistiques, journaux du client et de l'hôte. |
| `locales/` | | Textes de l'interface, en français et en anglais. |

Choix qui comptent :

- **La vidéo ne passe jamais par la WebView.** Du socket à l'écran, tout reste en Rust natif : la WebView n'affiche que l'interface. Le flux s'affiche dans une fenêtre native à part, avec un `CAMetalLayer`.
- **Sans copie quand le système le permet** : la texture capturée par DXGI va telle quelle à NVENC ; l'image décodée par VideoToolbox (une `IOSurface`) va telle quelle à Metal.
- **UDP avec correction d'erreurs (FEC)** plutôt que des renvois : une perte se répare sans attendre un aller-retour. Si elle ne se répare pas, le client demande une image clé.
- **Fenêtre du flux** en trois modes : fenêtre classique, fenêtre sans barre de titre (seule l'image de l'hôte est visible, pour poser un flux 3840 × 1080 sur une moitié d'écran) et plein écran.
- **Le réseau local d'abord.** L'accès à distance passera par un VPN (WireGuard, Tailscale…) : Miroar ne traverse pas les NAT lui-même, mais le protocole ne suppose pas un réseau local (chiffrement, pas de diffusion obligatoire).
- **Contenu protégé (DRM)** : il apparaît noir à la capture, comme dans Sunshine ou OBS. Miroar ne le contourne pas.

## Format du flux

| Réglage | Cible | Repli |
|---|---|---|
| Codec | HEVC (H.265) | |
| Couleur | 4:4:4 (texte net) | 4:2:0 |
| Profondeur | 10 bits | 8 bits |
| Définition | jusqu'à 3840 × 2160 ; 3840 × 1080 par défaut | réduite en gardant les proportions |
| Cadence | jusqu'à 165 i/s | réduite selon le décodeur |
| Débit | 300 à 800 Mbit/s (quasi sans perte) | réglable de 20 à 1000 Mbit/s |
| HDR | après le MVP | SDR |

La cible maximale est 4K à 165 i/s en 4:4:4 10 bits ; un client moins puissant reçoit un flux qu'il peut décoder. Le client annonce les capacités de son décodeur, et le serveur ramène le format demandé dans ces limites (`protocol/src/capabilities.rs`).

## Mises à jour

Comme Baskul : le serveur et le client cherchent une nouvelle version parmi les [Releases](https://github.com/StarbreakersNet/miroar/releases) du dépôt 30 secondes après leur démarrage, puis toutes les six heures. L'archive de leur système (`Miroar-Server-Windows.zip`, `Miroar-macOS.zip`) est téléchargée en arrière-plan par `curl` et vérifiée : taille, puis empreinte SHA-256 du fichier `SHA256SUMS` publié par `release`. L'API GitHub est appelée sans compte : le dépôt doit rester public.

- **Client** : la version prête s'installe avec "Redémarrer pour installer" (Réglages, ou le bouton sous le menu), sinon à la fermeture de Miroar. Sous macOS, `Miroar.app` est remplacée au même endroit.
- **Serveur** : la version prête s'installe dès qu'aucun client ne regarde ; le serveur se relance alors avec les mêmes arguments. Un client qui arrive pendant l'installation est refusé comme si l'hôte était occupé. Seul `miroar-server.exe` est remplacé, `miroar-server.toml` est gardé. `auto_update = false` dans ce fichier coupe les mises à jour.
- **Builds de développement** (`cargo run`, `yarn tauri dev`) : jamais de mise à jour.
- **Publier une version** : monter `version` dans `Cargo.toml` (`[workspace.package]`), puis lancer `release` (onglet Actions) ou pousser un tag du même numéro.

## Plan

1. **Fondations** : dépôt, workspace, app Tauri + Vue 3 + Naive UI, CI.
2. **Image** : capture DXGI + NVENC HEVC 4:4:4 → UDP avec FEC → décodage VideoToolbox, rendu Metal, fenêtre avec ou sans barre de titre, plein écran.
3. **Son et sécurité** : audio WASAPI → CoreAudio, appairage par code PIN et chiffrement, surcouche de statistiques.
4. **Ensuite** : HDR, écran virtuel aux dimensions du client, découverte mDNS, débit adaptatif, Opus pour l'accès à distance.

Pistes notées pour plus tard :
- **Pertes en Wi-Fi ou en VPN** : quand une image est perdue, invalider ses références dans NVENC (`nvEncInvalidateRefFrames`) plutôt que de demander une image clé complète. Sans perte en filaire, ce n'est pas encore utile.
- **Intra-refresh** (rafraîchir l'image par bandes au lieu d'images clés) : écarté pour l'instant. VideoToolbox le supporte mal en 4:4:4, et il n'apporte rien tant que le réseau ne perd rien.

## Développement

### Prérequis

- [Rust](https://rustup.rs) stable (édition 2024).
- [Node.js](https://nodejs.org) LTS (26) et Corepack, qui fournit la version de Yarn fixée dans `app/package.json` : `npm install --global corepack` puis `corepack enable` (Node 25 et suivants ne le livrent plus).
- **Client macOS** : Xcode Command Line Tools.
- **Hôte Windows** (serveur) : une carte NVIDIA avec NVENC et un pilote récent.
- **Linux** (développement seul) : WebKitGTK pour compiler l'app Tauri (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev`).

### Client (macOS)

```bash
cd app
yarn install
yarn tauri dev          # app complète, rechargée à chaque modification
yarn dev:mock           # le front seul dans un navigateur, avec un faux cœur Rust
yarn tauri build --bundles app
```

### Serveur (Windows)

```bash
cargo run --release -p miroar-server
```

### Vérifications

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/xcheck.sh     # code Windows et macOS vérifié depuis Linux

cd app
yarn format && yarn lint && yarn type-check && yarn test
```

### CI

Le dépôt est public : les minutes d'Actions sont gratuites. Les builds Windows et macOS restent lancés à la main et groupés (un build par lot de changements, pas un par correctif).

| Workflow | Quand | Quoi |
|---|---|---|
| `checks` | PR prête à relire (jamais en brouillon ni sur un push), ou à la main | Sous Linux seulement : format, clippy, tests, vérification croisée du code Windows et macOS, front, messages des commits. Le Rust et le front ne tournent que si leurs fichiers ont changé. |
| `build` | À la main | Serveur Windows et client macOS, avec les tests natifs (dont VideoToolbox), dans les artifacts de l'exécution. |
| `release` | Tag poussé, ou à la main | `checks`, `build` avec les optimisations complètes, puis une Release GitHub. |

## Conventions

Les conventions de code sont celles des autres projets des Starbreakers, reprises de Baskul : [`AGENTS.md`](AGENTS.md) et [`docs/conventions/`](docs/conventions/README.md). Identité visuelle : [`docs/identite.md`](docs/identite.md).
